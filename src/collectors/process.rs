use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::time::Instant;

struct Record<'a> {
    name: &'a [u8],
    fields: &'a [u8],
}

fn number(field: &[u8]) -> Option<u64> {
    std::str::from_utf8(field).ok()?.parse().ok()
}

impl<'a> Record<'a> {
    fn parse(line: &'a [u8]) -> Option<Self> {
        // comm can contain spaces, newlines, non-UTF8 bytes and closing parens.
        let open = line.iter().position(|&b| b == b'(')?;
        let close = line.iter().rposition(|&b| b == b')')?;
        Some(Self {
            name: line.get(open + 1..close)?,
            fields: &line[close + 1..],
        })
    }

    fn fields(&self) -> impl Iterator<Item = &[u8]> {
        self.fields
            .split(|b| b.is_ascii_whitespace())
            .filter(|b| !b.is_empty())
    }

    fn cpu(&self) -> Option<(u64, u64)> {
        let mut fields = self.fields(); // field 3: state
        let user = number(fields.nth(11)?)?;
        let system = number(fields.next()?)?;
        Some((number(fields.nth(6)?)?, user.saturating_add(system)))
    }

    fn rss_pages(&self) -> Option<u64> {
        let field = self.fields().nth(21)?; // field 24
        Some(std::str::from_utf8(field).ok()?.parse::<i64>().ok()?.max(0) as u64)
    }
}

// Keep frequently sampled procfs handles while the drawer is open. A cached
// proc inode never refers to a new process that later receives the same PID.
#[derive(Default)]
struct StatFiles(HashMap<u32, (File, bool)>);

impl StatFiles {
    fn read(
        &mut self,
        pid: u32,
        name: &OsStr,
        path: &mut PathBuf,
        bytes: &mut [u8],
        limit: usize,
    ) -> Option<usize> {
        if let Some((file, seen)) = self.0.get_mut(&pid) {
            if let Ok(n @ 1..) = file.read_at(bytes, 0) {
                *seen = true;
                return Some(n);
            }
        }
        self.0.remove(&pid);
        path.push(name);
        path.push("stat");
        let file = File::open(&*path);
        path.pop();
        path.pop();
        let file = file.ok()?;
        let n = file.read_at(bytes, 0).ok()?;
        if n > 0 && self.0.len() < limit {
            self.0.insert(pid, (file, true));
        }
        Some(n)
    }
}

#[derive(Default)]
pub struct Processes {
    ticks: HashMap<(u32, u64), u64>,
    next_ticks: HashMap<(u32, u64), u64>,
    time: Option<Instant>,
    files: StatFiles,
}

impl Processes {
    pub fn sample(
        &mut self,
        cpu: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Vec<(String, f64)>> {
        if cancelled() {
            return None;
        }
        let now = Instant::now();
        let elapsed = self
            .time
            .map_or(0., |t| now.duration_since(t).as_secs_f64());
        let unit = unsafe {
            libc::sysconf(if cpu {
                libc::_SC_CLK_TCK
            } else {
                libc::_SC_PAGESIZE
            })
        };
        if unit <= 0 {
            return None;
        }
        self.next_ticks.clear();
        // Leave descriptors for the window, persistence and other libraries.
        let limit = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) }.max(0) as usize / 4;
        let limit = limit.min(512);
        // Only the short prefix through field 24 is needed.
        let mut bytes = [0u8; 4096];
        let mut path = PathBuf::from("/proc");
        let mut top = Vec::with_capacity(6);
        for entry in fs::read_dir("/proc").ok()?.flatten() {
            if cancelled() {
                return None;
            }
            let name = entry.file_name();
            let Some(pid) = number(name.as_bytes()).and_then(|v| u32::try_from(v).ok()) else {
                continue;
            };
            let Some(n) = self.files.read(pid, &name, &mut path, &mut bytes, limit) else {
                continue;
            };
            let Some(stat) = Record::parse(&bytes[..n]) else {
                continue;
            };
            let value = if cpu {
                let Some((start, ticks)) = stat.cpu() else {
                    continue;
                };
                let key = (pid, start);
                self.next_ticks.insert(key, ticks);
                let Some(old) = self.ticks.get(&key).filter(|_| elapsed > 0.) else {
                    continue;
                };
                ticks.saturating_sub(*old) as f64 * 100. / (unit as f64 * elapsed)
            } else {
                let Some(pages) = stat.rss_pages() else {
                    continue;
                };
                pages as f64 * unit as f64
            };
            if top.len() < 5 || top.last().is_some_and(|r: &(String, f64)| value > r.1) {
                let name = String::from_utf8_lossy(stat.name).replace(['\n', '\r', '\t'], " ");
                top.push((name, value));
                top.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                top.truncate(5);
            }
        }
        self.files.0.retain(|_, (_, seen)| std::mem::take(seen));
        std::mem::swap(&mut self.ticks, &mut self.next_ticks);
        self.time = Some(now);
        Some(top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_drawer_only_parses_its_own_stat_fields() {
        let cpu =
            Record::parse(b"12 (a) b) S 1 2 3 4 5 6 7 8 9 10 100 25 0 0 0 0 0 0 4532").unwrap();
        assert_eq!(cpu.name, b"a) b");
        assert_eq!(cpu.cpu(), Some((4532, 125)));
        assert_eq!(cpu.rss_pages(), None);
        let mem = Record::parse(b"12 (a) S 1 2 3 4 5 6 7 8 9 10 bad bad 0 0 0 0 0 0 bad 8192 19")
            .unwrap();
        assert_eq!(mem.rss_pages(), Some(19));
        assert_eq!(mem.cpu(), None);
    }
}
