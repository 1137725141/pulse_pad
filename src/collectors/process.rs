use super::apps::{self, Usage};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirEntryExt, FileExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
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
struct CachedPid {
    inode: u64,
    cpu_ticks: Option<(u64, u64)>,
    file: Option<File>,
    app: Option<Rc<Cell<Usage>>>,
    seen: bool,
}

impl CachedPid {
    fn read(&mut self, dir: &Path, field: &str, bytes: &mut [u8], cache_fd: bool) -> Option<usize> {
        self.seen = true;
        if let Some(file) = &self.file {
            if let Ok(n @ 1..) = file.read_at(bytes, 0) {
                return Some(n);
            }
            self.app = None;
        }
        self.file = None;
        let file = File::open(dir.join(field)).ok()?;
        let n = file.read_at(bytes, 0).ok()?;
        if cache_fd {
            self.file = Some(file);
        }
        Some(n)
    }
}

fn rank(top: &mut Vec<(String, f64)>, value: f64, label: impl FnOnce() -> String) {
    if top.len() < 5 || value > top.last().unwrap().1 {
        top.push((label(), value));
        top.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        top.truncate(5);
    }
}

#[derive(Default)]
pub struct Processes {
    time: Option<Instant>,
    files: HashMap<u32, CachedPid>,
    groups: BTreeMap<String, Rc<Cell<Usage>>>,
    round: u32,
    pub individual: Vec<(String, f64)>,
}

impl Processes {
    pub fn sample(
        &mut self,
        cpu: bool,
        grouped: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Vec<(String, f64)>> {
        self.sample_at(Path::new("/proc"), Instant::now(), cpu, grouped, cancelled)
    }

    fn sample_at(
        &mut self,
        root: &Path,
        now: Instant,
        cpu: bool,
        grouped: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Vec<(String, f64)>> {
        if cancelled() {
            return None;
        }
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
        // Leave descriptors for the window, persistence and other libraries.
        let limit = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) }.max(0) as usize / 4;
        let limit = limit.min(512);
        // Only the short prefix through field 24 is needed.
        let mut bytes = [0u8; 4096];
        let mut path = PathBuf::from(root);
        let mut top = Vec::with_capacity(6);
        let memory_group = grouped && !cpu;
        let field = if memory_group { "statm" } else { "stat" };
        self.round = self.round.wrapping_add(1);
        self.individual.clear();
        let mut descriptors = self.files.values().filter(|p| p.file.is_some()).count();
        for entry in fs::read_dir(root).ok()?.flatten() {
            if cancelled() {
                return None;
            }
            let name = entry.file_name();
            let Some(pid) = number(name.as_bytes()).and_then(|v| u32::try_from(v).ok()) else {
                continue;
            };
            path.push(name);
            let cached = self.files.entry(pid).or_default();
            descriptors -= usize::from(cached.file.is_some());
            if cached.inode != entry.ino() {
                *cached = CachedPid {
                    inode: entry.ino(),
                    ..Default::default()
                };
            }
            let n = cached.read(&path, field, &mut bytes, descriptors < limit);
            descriptors += usize::from(cached.file.is_some());
            if let Some(n) = n {
                let line = &bytes[..n];
                // Resolve on first sight and after PID replacement. Stagger
                // refreshes to catch exec and cgroup moves of long-lived PIDs.
                if self.round % 60 == pid % 60 {
                    cached.app = None;
                }
                // Resolve the group once per identity, including its accumulator.
                // Idle browser children then need no per-tick string hashing.
                let mut accumulate = |comm: &[u8], add: &dyn Fn(&mut Usage)| {
                    let group = cached.app.get_or_insert_with(|| {
                        self.groups
                            .entry(apps::identify(&path, comm))
                            .or_default()
                            .clone()
                    });
                    let mut usage = group.get();
                    usage.count += 1;
                    add(&mut usage);
                    group.set(usage);
                };
                if memory_group {
                    if let Some((resident, shared)) = apps::statm(line) {
                        accumulate(b"", &|u| u.add_memory(resident, shared));
                    }
                } else if let Some(stat) = Record::parse(line) {
                    let label =
                        || String::from_utf8_lossy(stat.name).replace(char::is_control, " ");
                    if cpu {
                        if let Some((start, ticks)) = stat.cpu() {
                            let previous = cached.cpu_ticks.replace((start, ticks));
                            if elapsed > 0. {
                                let old = previous
                                    .filter(|&(id, _)| id == start)
                                    .map_or(ticks, |(_, v)| v);
                                let delta = ticks.saturating_sub(old);
                                accumulate(stat.name, &|u| u.ticks += delta);
                                rank(&mut self.individual, delta as f64, label);
                            }
                        }
                    } else if let Some(pages) = stat.rss_pages() {
                        rank(&mut top, pages as f64 * unit as f64, label);
                    }
                }
            }
            path.pop();
        }
        self.files
            .retain(|_, cached| std::mem::take(&mut cached.seen));
        let cpu_scale = if elapsed > 0. {
            100. / (unit as f64 * elapsed)
        } else {
            0.
        };
        for (_, ticks) in &mut self.individual {
            *ticks *= cpu_scale;
        }
        self.groups.retain(|app, group| {
            let usage = group.take();
            if usage.count > 0 {
                let value = if cpu {
                    usage.ticks as f64 * cpu_scale
                } else {
                    usage.pages() as f64 * unit as f64
                };
                rank(&mut top, value, || usage.label(app));
            }
            Rc::strong_count(group) > 1
        });
        self.time = Some(now);
        Some(top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_sum_cpu_deltas_and_memory_across_pids() {
        let tmp = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as u64;
        let write_stat = |pid, ticks| {
            fs::write(
                tmp.path().join(format!("{pid}/stat")),
                format!(
                    "{pid} (Isolated Web Co) S 1 2 3 4 5 6 7 8 9 10 {ticks} 0 0 0 0 0 0 0 455 0 80"
                ),
            )
            .unwrap();
        };
        for pid in [100, 101] {
            let dir = tmp.path().join(pid.to_string());
            fs::create_dir(&dir).unwrap();
            std::os::unix::fs::symlink("/bin/firefox", dir.join("exe")).unwrap();
            write_stat(pid, 0);
            fs::write(dir.join("statm"), "987 80 30").unwrap();
        }
        let mut cpu = Processes::default();
        assert!(cpu
            .sample_at(tmp.path(), now, true, true, || false)
            .unwrap()
            .is_empty());
        write_stat(100, hz);
        write_stat(101, hz * 2);
        assert_eq!(
            cpu.sample_at(
                tmp.path(),
                now + std::time::Duration::from_secs(2),
                true,
                true,
                || false
            )
            .unwrap(),
            [("Firefox (2)".into(), 150.)]
        );
        assert_eq!(cpu.individual[0], ("Isolated Web Co".into(), 100.));
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as f64;
        assert_eq!(
            Processes::default()
                .sample_at(tmp.path(), now, false, true, || false)
                .unwrap(),
            [("Firefox (2)".into(), 130. * page)]
        );
    }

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
