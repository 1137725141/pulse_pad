use crate::i18n::tr;
pub mod backups;
pub mod preview;
pub mod reminder;
use crate::config::{atomic_write, invalid, read};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{io, mem::MaybeUninit};

#[derive(Default, Debug, PartialEq, Serialize)]
pub struct Memo {
    pub tasks: Vec<Task>,
    pub notes: Vec<NoteItem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub saved_clips: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub today_focus: Option<(u32, u32)>,
    pub rounds: u32,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub focus_days: std::collections::BTreeMap<u32, (u32, u32)>,
}

#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub text: String,
    pub done: bool,
    pub starred: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remind_at: Option<u64>,
    pub recurrence: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snooze_at: Option<u64>,
    // A running timer belongs to this exact row, independent of sorting,
    // duplicate titles, renames or removals before it. Never resume on boot.
    #[serde(skip)]
    pub linked: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub focused_minutes: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: u64,
    pub content: String,
    pub pinned: bool,
    // Unix milliseconds, formatted in the local timezone only for display.
    pub created_at: u64,
    pub updated_at: u64,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(unix)]
pub(crate) use libc::mktime;
#[cfg(windows)]
extern "C" {
    #[link_name = "_mktime64"]
    pub(crate) fn mktime(time: *mut libc::tm) -> libc::time_t;
}
pub(crate) fn local_date(ms: u64) -> Option<libc::tm> {
    let seconds = libc::time_t::try_from(ms / 1000).ok()?;
    let mut tm = MaybeUninit::uninit();
    // localtime_r initializes tm on success and uses caller-owned storage.
    #[cfg(windows)]
    unsafe {
        (libc::localtime_s(tm.as_mut_ptr(), &seconds) == 0).then(|| tm.assume_init())
    }
    #[cfg(unix)]
    unsafe {
        (!libc::localtime_r(&seconds, tm.as_mut_ptr()).is_null()).then(|| tm.assume_init())
    }
}

pub fn timestamp(ms: u64, list: bool) -> String {
    let Some(t) = local_date(ms) else {
        return String::new();
    };
    if list
        && local_date(now())
            .is_some_and(|today| (today.tm_year, today.tm_yday) != (t.tm_year, t.tm_yday))
    {
        crate::i18n::short_date((t.tm_mon + 1) as u32, t.tm_mday as u32)
    } else {
        format!("{:02}:{:02}", t.tm_hour, t.tm_min)
    }
}

impl NoteItem {
    pub fn summary(&self) -> (&str, &str) {
        let mut lines = self
            .content
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        (
            lines.next().unwrap_or(tr("notes.untitled")),
            lines.next().unwrap_or(""),
        )
    }
}

impl Memo {
    pub fn load(path: &Path) -> io::Result<Self> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct File {
            tasks: Vec<Task>,
            notes: Option<Vec<NoteItem>>,
            saved_clips: Vec<String>,
            today_focus: Option<(u32, u32)>,
            rounds: u32,
            focus_days: std::collections::BTreeMap<u32, (u32, u32)>,
            scratch: Option<String>,
            scratchpad: Option<String>,
        }
        read(path, |json| {
            let file: File = serde_json::from_str(json).map_err(invalid)?;
            if file.saved_clips.len() > 25
                || file
                    .saved_clips
                    .iter()
                    .any(|s| s.len() > 8192 || s.trim().is_empty())
            {
                return Err(invalid("invalid saved clipboard items"));
            }
            let migrate =
                file.notes.is_none() && (file.scratch.is_some() || file.scratchpad.is_some());
            let mut memo = Self {
                tasks: file.tasks,
                notes: file.notes.unwrap_or_default(),
                saved_clips: file.saved_clips,
                today_focus: file.today_focus,
                rounds: file.rounds,
                focus_days: file.focus_days,
            };
            if migrate {
                for body in [file.scratchpad, file.scratch].into_iter().flatten() {
                    if !body.is_empty() && !memo.notes.iter().any(|n| n.content == body) {
                        memo.new_note(body, false, now());
                    }
                }
                memo.save(path)?;
            }
            Ok(memo)
        })
    }

    pub fn add(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.tasks.push(Task {
            text: text.into(),
            ..Task::default()
        });
        true
    }

    pub fn rename(&mut self, index: usize, text: &str) -> bool {
        let Some(task) = self.tasks.get_mut(index) else {
            return false;
        };
        let text = text.trim();
        if task.done || text.is_empty() || text == task.text {
            return false;
        }
        task.text = text.into();
        true
    }

    pub fn move_task(&mut self, source: usize, destination: usize) -> bool {
        let (Some(a), Some(b)) = (self.tasks.get(source), self.tasks.get(destination)) else {
            return false;
        };
        if a.done || b.done || a.starred != b.starred || source == destination {
            return false;
        }
        // Move whole rows, including link identity, schedule and focus time.
        // Other sections retain both their order and their underlying slots.
        let order: Vec<_> = self
            .tasks
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                !t.done
                    && t.starred == a.starred
                    && (source.min(destination)..=source.max(destination)).contains(i)
            })
            .map(|(i, _)| i)
            .collect();
        if source < destination {
            for pair in order.windows(2) {
                self.tasks.swap(pair[0], pair[1]);
            }
        } else {
            for pair in order.windows(2).rev() {
                self.tasks.swap(pair[0], pair[1]);
            }
        }
        true
    }

    pub fn display_order(&self) -> Vec<usize> {
        let mut ids: Vec<_> = (0..self.tasks.len()).collect();
        ids.sort_by_key(|&i| (self.tasks[i].done, !self.tasks[i].starred));
        ids
    }

    pub fn new_note(&mut self, content: String, pinned: bool, time: u64) -> usize {
        let mut id = time;
        while self.notes.iter().any(|n| n.id == id) {
            id = id.wrapping_add(1);
        }
        let index = self.notes.len();
        self.notes.push(NoteItem {
            id,
            content,
            pinned,
            created_at: time,
            updated_at: time,
        });
        index
    }

    pub fn note_order(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.notes.len()).collect();
        order.sort_by_key(|&i| {
            let n = &self.notes[i];
            (!n.pinned, Reverse(n.updated_at), Reverse(n.id))
        });
        order
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        atomic_write(path, &serde_json::to_vec_pretty(self).map_err(invalid)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_migration_preserves_tasks_and_verbatim_text_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("memos.json");
        for field in ["scratchpad", "scratch"] {
            let body = "  桥梁温度\n\ncd ~/项目\n";
            let json = serde_json::json!({"tasks":[{"text":"检查","done":true,"starred":true}],field:body});
            std::fs::write(&path, json.to_string()).unwrap();
            let m = Memo::load(&path).unwrap();
            assert_eq!(m.notes.len(), 1);
            assert_eq!(m.notes[0].content, body);
            assert_eq!(m.tasks[0].text, "检查");
            assert!(m.tasks[0].done && m.tasks[0].starred);
            assert_eq!(Memo::load(&path).unwrap(), m);
            assert!(!std::fs::read_to_string(&path).unwrap().contains(field));
        }
        std::fs::write(&path, r#"{"notes":[],"scratchpad":"stale"}"#).unwrap();
        assert!(Memo::load(&path).unwrap().notes.is_empty());
        let broken = r#"{"notes":[{"id":1}],"scratch":"preserve me"}"#;
        std::fs::write(&path, broken).unwrap();
        assert!(Memo::load(&path).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), broken);
    }

    #[test]
    fn task_reorder_stays_in_section_and_carries_active_identity() {
        let mut m = Memo::default();
        for name in ["a", "b", "a", "c", "done"] {
            m.add(name);
        }
        m.tasks[0].linked = true;
        m.tasks[0].focused_minutes = 45;
        m.tasks[0].remind_at = Some(100);
        m.tasks[1].starred = true;
        m.tasks[4].done = true;
        assert!(!m.move_task(0, 1) && !m.move_task(0, 4) && !m.move_task(0, 999));
        assert!(m.move_task(0, 3));
        assert!(m.tasks[3].linked && m.tasks[1].starred);
        assert_eq!(m.tasks[3].remind_at, Some(100));
        assert!(m.move_task(3, 0));
        assert_eq!(m.tasks[0].focused_minutes, 45);
    }
    #[test]
    fn note_order_summary_and_atomic_round_trip() {
        let mut m = Memo::default();
        m.new_note(" \n 标题 \n\n 正文 \n更多".into(), false, 100);
        m.new_note("较新".into(), false, 200);
        m.new_note("  ".into(), true, 100);
        assert_ne!(m.notes[0].id, m.notes[2].id);
        assert_eq!(m.notes[0].summary(), ("标题", "正文"));
        assert_eq!(m.notes[2].summary(), ("Untitled note", ""));
        assert_eq!(m.note_order(), [2, 1, 0]);
        m.notes[0].updated_at = 300;
        assert_eq!(m.note_order(), [2, 0, 1]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("memos.json");
        m.save(&path).unwrap();
        m.notes.remove(1);
        m.save(&path).unwrap();
        assert_eq!(Memo::load(&path).unwrap(), m);
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
