//! Private rolling snapshots of tasks and notes only. Clipboard items and
//! global focus totals never travel back in time with a restored note.
use super::{invalid, Memo, NoteItem, Task};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SLOTS: u8 = 5;
const MAX_SIZE: u64 = 4 * 1024 * 1024;
const INTERVAL: Duration = Duration::from_secs(15 * 60);

#[derive(Serialize)]
struct Snapshot<'a> {
    tasks: &'a [Task],
    notes: &'a [NoteItem],
}

#[derive(Deserialize)]
struct Contents {
    tasks: Vec<Task>,
    notes: Vec<NoteItem>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Entry {
    slot: u8,
    inode: u64,
    modified: SystemTime,
}

fn path(dir: &Path, slot: u8) -> PathBuf {
    dir.join(format!("memo-history-{slot}.json"))
}

fn entry(file: &File, slot: u8) -> io::Result<Entry> {
    let m = file.metadata()?;
    if !m.is_file() || m.len() > MAX_SIZE {
        return Err(invalid("unsupported memo snapshot"));
    }
    Ok(Entry {
        slot,
        #[cfg(unix)]
        inode: m.ino(),
        #[cfg(windows)]
        inode: crate::platform::file_id(file)?,

        modified: m.modified()?,
    })
}

fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    #[cfg(windows)]
    options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    let file = options.read(true).open(path)?;
    #[cfg(windows)]
    if file.metadata()?.file_attributes()
        & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
        != 0
    {
        return Err(invalid("unexpected snapshot link"));
    }
    Ok(file)
}

fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for slot in 0..SLOTS {
        match open(&path(dir, slot)) {
            Ok(file) => entries.push(entry(&file, slot)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    entries.sort_by_key(|f| std::cmp::Reverse((f.modified, f.slot)));
    Ok(entries)
}

fn read(file: File) -> io::Result<Contents> {
    entry(&file, 0)?;
    let mut bytes = Vec::new();
    file.take(MAX_SIZE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SIZE {
        return Err(invalid("memo snapshot too large"));
    }
    serde_json::from_slice(&bytes).map_err(invalid)
}

#[derive(Default)]
pub struct History {
    last: Option<Instant>,
    choices: Vec<Entry>,
}
impl History {
    pub fn labels(&mut self, dir: &Path) -> io::Result<Vec<slint::SharedString>> {
        self.choices.clear();
        self.choices = list(dir)?;
        Ok(self.current_labels())
    }

    pub fn current_labels(&self) -> Vec<slint::SharedString> {
        self.choices
            .iter()
            .map(|f| {
                let ms = f
                    .modified
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                let label = super::local_date(ms).map_or_else(
                    || "—".into(),
                    |t| {
                        format!(
                            "{}  {:02}:{:02}:{:02}",
                            crate::i18n::short_date((t.tm_mon + 1) as u32, t.tm_mday as u32),
                            t.tm_hour,
                            t.tm_min,
                            t.tm_sec
                        )
                    },
                );
                label.into()
            })
            .collect()
    }

    pub fn checkpoint(&mut self, dir: &Path, force: bool) -> io::Result<()> {
        if !force && self.last.is_some_and(|t| t.elapsed() < INTERVAL) {
            return Ok(());
        }
        let file = match open(&dir.join("memos.json")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            other => other?,
        };
        let data = read(file)?;
        if data.tasks.is_empty() && data.notes.is_empty() {
            return Ok(());
        }
        self.store(dir, &data.tasks, &data.notes, None)?;
        self.last = Some(Instant::now());
        Ok(())
    }

    // Capture the live document, including edits still within the 400ms
    // debounce. Reading the last saved copy here would lose the final edit.
    pub fn before_removal(&mut self, dir: &Path, memo: &Memo) -> io::Result<()> {
        if !memo.tasks.is_empty() || !memo.notes.is_empty() {
            self.store(dir, &memo.tasks, &memo.notes, None)?;
            self.last = Some(Instant::now());
        }
        Ok(())
    }

    pub fn clear(&mut self, dir: &Path) -> io::Result<()> {
        // Recheck the exact five slots the user reviewed, including the
        // file identities. Never walk the directory or follow a symlink.
        if list(dir)? != self.choices {
            return Err(invalid("changed history"));
        }
        for file in &self.choices {
            std::fs::remove_file(path(dir, file.slot))?;
        }
        self.choices.clear();
        self.last = Some(Instant::now());
        Ok(())
    }

    fn store(
        &self,
        dir: &Path,
        tasks: &[Task],
        notes: &[NoteItem],
        protect: Option<Entry>,
    ) -> io::Result<()> {
        if tasks
            .iter()
            .map(|t| t.text.len())
            .chain(notes.iter().map(|n| n.content.len()))
            .sum::<usize>()
            > MAX_SIZE as usize
        {
            return Err(invalid("memo snapshot too large"));
        }
        let files = list(dir)?;
        let bytes = serde_json::to_vec(&Snapshot { tasks, notes }).map_err(invalid)?;
        if bytes.len() as u64 > MAX_SIZE {
            return Err(invalid("memo snapshot too large"));
        }
        if let Some(first) = files.first() {
            let mut prev = Vec::new();
            open(&path(dir, first.slot))?
                .take(MAX_SIZE + 1)
                .read_to_end(&mut prev)?;
            if prev == bytes {
                return Ok(());
            }
        }
        let slot = (0..SLOTS)
            .find(|i| files.iter().all(|e| e.slot != *i))
            .or_else(|| {
                files
                    .iter()
                    .rev()
                    .find(|e| Some(**e) != protect)
                    .map(|f| f.slot)
            })
            .ok_or_else(|| invalid("no available snapshot slot"))?;
        let dest = path(dir, slot);
        crate::config::atomic_write(&dest, &bytes)?;
        // Coarse filesystems can give multiple consecutive atomic writes
        // the very same mtime. Keep the carousel's order unambiguous.
        if let Some(last) = files.first() {
            let file = open(&dest)?;
            let time = entry(&file, slot)?.modified;
            if time <= last.modified {
                file.set_modified(
                    last.modified
                        .checked_add(Duration::from_millis(1))
                        .ok_or_else(|| invalid("timestamp overflow"))?,
                )?;
            }
        }
        Ok(())
    }

    pub fn restore(&mut self, dir: &Path, index: usize, memo: &mut Memo) -> io::Result<()> {
        let selected = *self
            .choices
            .get(index)
            .ok_or_else(|| invalid("unknown snapshot"))?;
        let file = open(&path(dir, selected.slot))?;
        if entry(&file, selected.slot)? != selected {
            return Err(invalid("stale snapshot"));
        }
        let data = read(file)?;
        let target = dir.join("memos.json");
        let current = read(open(&target)?)?;
        if current.notes != memo.notes || current.tasks != memo.tasks {
            return Err(invalid("changed memo file"));
        }
        self.store(dir, &current.tasks, &current.notes, Some(selected))?;
        let previous = Contents {
            tasks: std::mem::replace(&mut memo.tasks, data.tasks),
            notes: std::mem::replace(&mut memo.notes, data.notes),
        };
        if let Err(e) = memo.save(&target) {
            memo.tasks = previous.tasks;
            memo.notes = previous.notes;
            return Err(e);
        }
        self.last = Some(Instant::now());
        self.choices.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn coalesces_edits_retains_five_private_copies_and_can_reverse_a_restore() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let file = d.join("memos.json");
        let mut history = History::default();
        let mut m = Memo::default();
        m.saved_clips.push("not in history".into());
        for i in 0..8 {
            m.add(&format!("task-{i}"));
            m.save(&file).unwrap();
            history.checkpoint(d, true).unwrap();
        }
        m.new_note("content".into(), false, 1);
        m.save(&file).unwrap();
        history.checkpoint(d, false).unwrap();
        assert_eq!(history.labels(d).unwrap().len(), 5);
        for f in list(d).unwrap() {
            let p = path(d, f.slot);
            #[cfg(unix)]
            assert_eq!(fs::metadata(&p).unwrap().mode() & 0o777, 0o600);
            assert!(!fs::read_to_string(&p).unwrap().contains("not in history"));
        }
        history.restore(d, 0, &mut m).unwrap();
        assert!(m.notes.is_empty());
        assert_eq!(m.saved_clips, ["not in history"]);
        history.labels(d).unwrap();
        history.restore(d, 0, &mut m).unwrap();
        assert_eq!(m.notes[0].content, "content");
        assert_eq!(Memo::load(&file).unwrap(), m);
    }

    #[test]
    fn newest_pending_edit_survives_removal_and_clear_only_removes_reviewed_copies() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut h = History::default();
        let mut m = Memo::default();
        m.add("before");
        m.save(&d.join("memos.json")).unwrap();
        m.rename(0, "after");
        h.before_removal(d, &m).unwrap();
        assert_eq!(h.labels(d).unwrap().len(), 1);
        assert_eq!(
            read(open(&path(d, 0)).unwrap()).unwrap().tasks[0].text,
            "after"
        );
        m.add("new");
        h.before_removal(d, &m).unwrap();
        assert!(h.clear(d).is_err());
        assert_eq!(h.labels(d).unwrap().len(), 2);
        let unrelated = d.join("memo-history-extra.json");
        fs::write(&unrelated, b"keep").unwrap();
        h.clear(d).unwrap();
        assert!(list(d).unwrap().is_empty());
        assert!(unrelated.exists());
        assert_eq!(
            Memo::load(&d.join("memos.json")).unwrap().tasks[0].text,
            "before"
        );
    }

    #[test]
    fn malformed_swapped_and_symlinked_snapshots_are_never_applied() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut history = History::default();
        let mut m = Memo::default();
        m.add("keep");
        m.save(&d.join("memos.json")).unwrap();
        history.checkpoint(d, true).unwrap();
        history.labels(d).unwrap();
        crate::config::atomic_write(&path(d, 0), b"{}").unwrap();
        assert!(history.restore(d, 0, &mut m).is_err());
        history.labels(d).unwrap();
        assert!(history.restore(d, 0, &mut m).is_err());
        #[cfg(windows)]
        fs::create_dir(path(d, 1)).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("memos.json"), path(d, 1)).unwrap();
        assert!(history.labels(d).is_err());
        assert_eq!(m.tasks[0].text, "keep");
    }
}
