use super::super::{name_matches, rank_group, watch, TOP_PROCESSES};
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

#[derive(Default)]
struct CpuDelta {
    previous: Option<(u64, u64)>,
    unchanged_line: Vec<u8>,
    name: Vec<u8>,
}

impl CpuDelta {
    fn update<'a>(&'a mut self, line: &'a [u8], cache: bool) -> Option<(&'a [u8], u64, u64)> {
        // A sleeping process often returns byte-identical stat records. Its
        // contribution is zero, but its name and application count still matter.
        if cache && !self.unchanged_line.is_empty() && self.unchanged_line == line {
            return Some((&self.name, 0, self.previous?.0));
        }
        let stat = Record::parse(line)?;
        let (start, ticks) = stat.cpu()?;
        let old = self
            .previous
            .replace((start, ticks))
            .filter(|&(id, _)| id == start)
            .map_or(ticks, |(_, v)| v);
        self.unchanged_line.clear();
        if cache {
            self.unchanged_line.extend_from_slice(line);
            self.name.clear();
            self.name.extend_from_slice(stat.name);
        }
        Some((stat.name, ticks.saturating_sub(old), start))
    }
}

// Keep frequently sampled procfs handles while the drawer is open. A cached
// proc inode never refers to a new process that later receives the same PID.
#[derive(Default)]
struct CachedPid {
    inode: u64,
    cpu: CpuDelta,
    file: Option<File>,
    app: Option<(Rc<str>, Rc<Cell<Usage>>)>,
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

fn process_name(comm: &[u8]) -> String {
    String::from_utf8_lossy(comm).replace(char::is_control, " ")
}

#[derive(Default)]
pub struct Processes {
    pub(crate) query: String,
    time: Option<Instant>,
    files: HashMap<u32, CachedPid>,
    groups: BTreeMap<Rc<str>, Rc<Cell<Usage>>>,
    pub watch: watch::Watch,
    pub group_names: Vec<String>,
    round: u32,
    pub individual: Vec<(String, f64)>,
    pub identities: Vec<crate::desktop_state::ProcessIdentity>,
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
        // Reserve one slot for the uncached PID or complementary stat/statm
        // read in progress. Even during a scan the collector stays in budget.
        let limit = limit.min(512).saturating_sub(1);
        // Only the short prefix through field 24 is needed.
        let mut bytes = [0u8; 4096];
        let mut path = PathBuf::from(root);
        let mut top = Vec::with_capacity(TOP_PROCESSES);
        let memory_group = grouped && !cpu;
        let field = if memory_group { "statm" } else { "stat" };
        self.round = self.round.wrapping_add(1);
        self.individual.clear();
        self.identities.clear();
        self.group_names.clear();
        let watching = self.watch.enabled();
        let app_needed = self.watch.has_group();
        let (hz, page_size, uptime) = if watching {
            let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
            self.watch.start(now, 1. / hz as f64);
            (
                hz,
                unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64,
                super::super::summary::uptime(),
            )
        } else {
            (1, 1, None)
        };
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
                    let (_, group) = cached.app.get_or_insert_with(|| {
                        let name: Rc<str> = apps::identify(&path, comm).into();
                        let usage = self.groups.entry(name.clone()).or_default().clone();
                        (name, usage)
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
                } else if cpu {
                    // Limit retained stat snapshots to the bounded descriptor cache.
                    if let Some((name, delta, born)) =
                        cached.cpu.update(line, cached.file.is_some())
                    {
                        if elapsed > 0. {
                            accumulate(name, &|u| u.ticks += delta);
                            if name_matches(name, &self.query) {
                                super::super::rank_process(
                                    &mut self.individual,
                                    &mut self.identities,
                                    delta as f64,
                                    pid as i32,
                                    born,
                                    || process_name(name),
                                );
                            }
                        }
                    }
                } else if let Some(stat) = Record::parse(line) {
                    if let Some(pages) = stat
                        .rss_pages()
                        .filter(|_| name_matches(stat.name, &self.query))
                    {
                        super::super::rank_process(
                            &mut top,
                            &mut self.identities,
                            pages as f64 * unit as f64,
                            pid as i32,
                            stat.fields().nth(19).and_then(number).unwrap_or(0),
                            || process_name(stat.name),
                        );
                    }
                }
                if watching {
                    if app_needed && cached.app.is_none() {
                        let comm = if memory_group {
                            &[][..]
                        } else {
                            Record::parse(line).map_or(&[][..], |s| s.name)
                        };
                        let name: Rc<str> = apps::identify(&path, comm).into();
                        let usage = self.groups.entry(name.clone()).or_default().clone();
                        cached.app = Some((name, usage));
                    }
                    let app = cached.app.as_ref().map_or("", |(name, _)| name.as_ref());
                    self.watch.observe(pid as i32, app, |by_app| {
                        // The full walk is unchanged. Read the complementary
                        // procfs record only for processes under observation.
                        let extra;
                        let (stat, pages) = if memory_group {
                            extra = fs::read(path.join("stat")).ok()?;
                            (Record::parse(&extra)?, apps::statm(line))
                        } else {
                            let pages = if by_app {
                                fs::read(path.join("statm"))
                                    .ok()
                                    .and_then(|v| apps::statm(&v))
                            } else {
                                None
                            };
                            (Record::parse(line)?, pages)
                        };
                        let (born, ticks) = stat.cpu()?;
                        Some(watch::Reading {
                            born,
                            ticks,
                            age: uptime.map(|u| u.saturating_sub(born / hz)),
                            rss: stat.rss_pages().map(|n| n.saturating_mul(page_size)),
                            app_pages: pages.map(|(rss, shared)| {
                                (
                                    rss.saturating_mul(page_size),
                                    shared.saturating_mul(page_size),
                                )
                            }),
                        })
                    });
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
            if usage.count > 0 && name_matches(app.as_bytes(), &self.query) {
                let value = if cpu {
                    usage.ticks as f64 * cpu_scale
                } else {
                    usage.pages() as f64 * unit as f64
                };
                rank_group(&mut top, &mut self.group_names, value, app, usage.count);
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
    fn pid_cache_leaves_room_for_live_reads_and_ranks_uncached_processes() {
        let tmp = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let mut proc = Processes::default();
        for pid in 2..=521 {
            let dir = tmp.path().join(pid.to_string());
            fs::create_dir(&dir).unwrap();
            fs::write(
                dir.join("stat"),
                format!("{pid} (worker-{pid}) S 1 2 3 4 5 6 7 8 9 10 2 0 0 0 0 0 0 0 455 0 1"),
            )
            .unwrap();
        }
        let sample = |proc: &mut Processes| {
            proc.sample_at(tmp.path(), now, false, false, || false)
                .unwrap()
        };
        sample(&mut proc);
        assert!(proc.files.values().filter(|v| v.file.is_some()).count() < 512);
        let pid = *proc.files.iter().find(|(_, v)| v.file.is_none()).unwrap().0;
        fs::write(
            tmp.path().join(pid.to_string()).join("stat"),
            format!("{pid} (leader) S 1 2 3 4 5 6 7 8 9 10 2 0 0 0 0 0 0 0 455 0 999"),
        )
        .unwrap();
        assert_eq!(sample(&mut proc)[0].0, "leader");
        assert_eq!(proc.identities[0].pid, pid as i32);
    }

    #[test]
    fn search_filters_before_the_top_ten_and_preserves_process_identity() {
        let tmp = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let mut proc = Processes::default();
        for pid in 2..=22 {
            let dir = tmp.path().join(pid.to_string());
            fs::create_dir(&dir).unwrap();
            fs::write(
                dir.join("stat"),
                format!("{pid} (worker-{pid}) S 1 2 3 4 5 6 7 8 9 10 2 0 0 0 0 0 0 0 455 0 {pid}"),
            )
            .unwrap();
            fs::write(dir.join("statm"), format!("100 {pid} 0")).unwrap();
            fs::write(dir.join("cgroup"), format!("0::/app-task{pid}-1.scope")).unwrap();
        }
        proc.query = "wORKER-3".into();
        let rows = proc
            .sample_at(tmp.path(), now, false, false, || false)
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((proc.identities[0].pid, proc.identities[0].born), (3, 455));
        proc = Processes::default();
        proc.query = "TASK3".into();
        assert_eq!(
            proc.sample_at(tmp.path(), now, false, true, || false)
                .unwrap()[0]
                .0,
            "Task3"
        );
        proc = Processes::default();
        proc.sample_at(tmp.path(), now, true, true, || false)
            .unwrap();
        proc.query = "Worker-3".into();
        proc.sample_at(
            tmp.path(),
            now + std::time::Duration::from_secs(1),
            true,
            false,
            || false,
        )
        .unwrap();
        assert_eq!(proc.individual[0].0, "worker-3");
        assert_eq!(proc.identities[0].pid, 3);
    }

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
    fn fixed_watches_share_the_existing_walk_and_survive_a_filtered_ranking() {
        use crate::desktop_state::ProcessIdentity;
        let tree = tempfile::tempdir().unwrap();
        let t = Instant::now();
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as u64;
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
        let targets = vec![
            watch::Target {
                name: "Firefox".into(),
                process: None,
            },
            watch::Target {
                name: "worker".into(),
                process: Some(ProcessIdentity { pid: 12, born: 455 }),
            },
        ];
        for pid in [11, 12] {
            let dir = tree.path().join(pid.to_string());
            fs::create_dir(&dir).unwrap();
            std::os::unix::fs::symlink("/bin/firefox", dir.join("exe")).unwrap();
            fs::write(dir.join("statm"), "100 80 30").unwrap();
        }
        for (cpu, grouped) in [(true, true), (false, true), (false, false)] {
            let mut reader = Processes {
                query: "not in the ranking".into(),
                ..Default::default()
            };
            for second in 0..=1 {
                for pid in [11, 12] {
                    let ticks = hz * second;
                    fs::write(
                        tree.path().join(format!("{pid}/stat")),
                        format!(
                            "{pid} (worker) S 1 2 3 4 5 6 7 8 9 10 {ticks} 0 0 0 0 0 0 0 455 0 80"
                        ),
                    )
                    .unwrap();
                }
                reader.watch.prepare(targets.clone());
                let top = reader
                    .sample_at(
                        tree.path(),
                        t + std::time::Duration::from_secs(second),
                        cpu,
                        grouped,
                        || false,
                    )
                    .unwrap();
                assert!(top.is_empty());
                let result = reader.watch.finish();
                assert_eq!(result[0].1.bytes(), Some(130 * page));
                assert_eq!(result[1].1.bytes(), Some(80 * page));
                assert_eq!(result[0].1.count, 2);
                assert_eq!(result[1].1.count, 1);
                assert_eq!(result[0].1.cpu, (second == 1).then_some(200.));
                assert_eq!(result[1].1.cpu, (second == 1).then_some(100.));
            }
        }
    }

    #[test]
    fn top_ten_per_process_and_per_app_for_both_drawers() {
        let tmp = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as u64;
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as f64;
        let mut cpu = Processes::default();
        // 24 processes with distinct scores, two per application.
        for baseline in [true, false] {
            for score in 2..=25 {
                let group = score / 2;
                let pid = 100 + score;
                let dir = tmp.path().join(pid.to_string());
                if baseline {
                    fs::create_dir(&dir).unwrap();
                    fs::write(dir.join("cgroup"), format!("0::/app-tool{group}-1.scope")).unwrap();
                    fs::write(dir.join("statm"), format!("100 {score} {group}")).unwrap();
                }
                let ticks = if baseline { 0 } else { score * hz };
                fs::write(dir.join("stat"), format!(
                    "{pid} (worker-{score}) S 1 2 3 4 5 6 7 8 9 10 {ticks} 0 0 0 0 0 0 0 455 0 {score}"
                )).unwrap();
            }
            if baseline {
                assert!(cpu
                    .sample_at(tmp.path(), now, true, true, || false)
                    .unwrap()
                    .is_empty());
            }
        }
        let later = now + std::time::Duration::from_secs(1);
        let apps = cpu
            .sample_at(tmp.path(), later, true, true, || false)
            .unwrap();
        let expected_apps = |factor, unit| {
            (3..=12)
                .rev()
                .map(|g| (format!("Tool{g} (2)"), f64::from(factor * g + 1) * unit))
                .collect::<Vec<_>>()
        };
        let expected_processes = |unit| {
            (16..=25)
                .rev()
                .map(|v| (format!("worker-{v}"), f64::from(v) * unit))
                .collect::<Vec<_>>()
        };
        assert_eq!(apps, expected_apps(4, 100.));
        assert_eq!(cpu.individual, expected_processes(100.));
        for (grouped, expected) in [
            (true, expected_apps(3, page)),
            (false, expected_processes(page)),
        ] {
            assert_eq!(
                Processes::default()
                    .sample_at(tmp.path(), now, false, grouped, || false)
                    .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn cached_cpu_delta_preserves_idle_names_and_resets_on_pid_reuse() {
        let mut cpu = CpuDelta::default();
        let stat = |name, ticks, born| {
            format!("72 ({name}) S 1 2 3 4 5 6 7 8 9 10 {ticks} 0 0 0 0 0 0 0 {born}")
        };
        let first = stat("task (1)", 200, 80);
        for _ in 0..2 {
            assert_eq!(
                cpu.update(first.as_bytes(), true),
                Some((&b"task (1)"[..], 0, 80))
            );
        }
        assert_eq!(
            cpu.update(stat("task (2)", 205, 80).as_bytes(), true),
            Some((&b"task (2)"[..], 5, 80))
        );
        assert_eq!(
            cpu.update(stat("new", 600, 90).as_bytes(), true),
            Some((&b"new"[..], 0, 90))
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
