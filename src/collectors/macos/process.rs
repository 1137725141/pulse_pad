use super::super::{
    darwin::{app_name, process_name},
    name_matches, rank_group, watch,
};
use std::{
    collections::HashMap,
    ffi::OsStr,
    mem::{size_of_val, MaybeUninit},
    os::unix::ffi::OsStrExt,
    path::Path,
    rc::Rc,
    sync::OnceLock,
    time::Instant,
};

#[link(name = "proc")]
extern "C" {}

struct Sample {
    start: u64,
    ticks: u64,
    name: String,
    group: Rc<str>,
    seen: bool,
}

#[derive(Default)]
pub struct Processes {
    pub(crate) query: String,
    pub watch: watch::Watch,
    pub group_names: Vec<String>,
    pids: Vec<i32>,
    previous: HashMap<i32, Sample>,
    sampled_at: Option<Instant>,
    round: u32,
    groups: HashMap<Rc<str>, (u64, usize)>,
    pub individual: Vec<(String, f64)>,
    pub identities: Vec<crate::desktop_state::ProcessIdentity>,
}

#[allow(deprecated)]
fn nanos_per_tick() -> Option<f64> {
    static SCALE: OnceLock<Option<f64>> = OnceLock::new();
    *SCALE.get_or_init(|| {
        let mut info = MaybeUninit::uninit();
        if unsafe { libc::mach_timebase_info(info.as_mut_ptr()) } != 0 {
            return None;
        }
        let info = unsafe { info.assume_init() };
        (info.denom != 0).then(|| f64::from(info.numer) / f64::from(info.denom))
    })
}

pub(crate) fn usage(pid: i32) -> Option<libc::rusage_info_v4> {
    let mut usage = MaybeUninit::<libc::rusage_info_v4>::uninit();
    // libproc fills the v4 record only on success; a PID may disappear mid-scan.
    let rc = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) };
    (rc == 0).then(|| unsafe { usage.assume_init() })
}

pub(in crate::collectors) fn executable(pid: i32, bytes: &mut [u8]) -> Option<&Path> {
    let n = unsafe { libc::proc_pidpath(pid, bytes.as_mut_ptr().cast(), bytes.len() as u32) };
    if n <= 0 {
        return None;
    }
    let len = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    Some(Path::new(OsStr::from_bytes(&bytes[..len])))
}

fn names(pid: i32) -> (String, Rc<str>) {
    let mut bytes = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let Some(path) = executable(pid, &mut bytes) else {
        let name = format!("PID {pid}");
        let group = Rc::from(name.as_str());
        return (name, group);
    };
    (
        process_name(&path.file_name().unwrap_or_default().to_string_lossy()),
        app_name(path).into(),
    )
}

impl Processes {
    pub fn sample(
        &mut self,
        cpu: bool,
        grouped: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Vec<(String, f64)>> {
        if cancelled() {
            return None;
        }
        // Reuse the pid buffer and allow headroom for processes born during enumeration.
        if self.pids.is_empty() {
            let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
            if count <= 0 {
                return None;
            }
            self.pids.resize(count as usize + 64, 0);
        }
        let n = loop {
            let n = unsafe {
                libc::proc_listallpids(
                    self.pids.as_mut_ptr().cast(),
                    size_of_val(self.pids.as_slice()).try_into().ok()?,
                )
            };
            if n <= 0 {
                return None;
            }
            if (n as usize) < self.pids.len() {
                break n as usize;
            }
            self.pids.resize(self.pids.len().checked_mul(2)?, 0);
        };
        let now = Instant::now();
        let scale = if cpu {
            let ns = self
                .sampled_at
                .replace(now)
                .map_or(0., |t| now.duration_since(t).as_secs_f64() * 1e9);
            if ns > 0. {
                Some(100. * nanos_per_tick()? / ns)
            } else {
                None
            }
        } else {
            Some(1.)
        };
        self.individual.clear();
        self.identities.clear();
        let mut top = Vec::new();
        // Reuse the group table. Its keys share the cached process names so
        // each successful read can be ranked immediately.
        self.groups.clear();
        self.group_names.clear();
        let watching = if self.watch.enabled() {
            let seconds = nanos_per_tick()? / 1e9;
            self.watch.start(now, seconds);
            #[allow(deprecated)]
            let clock = unsafe { libc::mach_absolute_time() };
            Some((clock, seconds))
        } else {
            None
        };
        self.round = self.round.wrapping_add(1);
        for &pid in &self.pids[..n] {
            if cancelled() {
                return None;
            }
            let Some(u) = usage(pid) else { continue };
            let ticks = u.ri_user_time.saturating_add(u.ri_system_time);
            let fresh = || {
                let (name, group) = names(pid);
                Sample {
                    start: u.ri_proc_start_abstime,
                    ticks,
                    name,
                    group,
                    seen: true,
                }
            };
            let s = self.previous.entry(pid).or_insert_with(fresh);
            if s.start != u.ri_proc_start_abstime {
                *s = fresh();
            }
            // A process can exec a different image without changing PID or birth time.
            if self.round % 60 == pid as u32 % 60 {
                (s.name, s.group) = names(pid);
            }
            if let Some((clock, seconds)) = watching {
                self.watch.observe(pid, &s.group, |_| {
                    Some(watch::Reading {
                        born: s.start,
                        ticks,
                        age: Some((clock.saturating_sub(s.start) as f64 * seconds) as u64),
                        rss: Some(u.ri_phys_footprint),
                        app_pages: Some((u.ri_phys_footprint, 0)),
                    })
                });
            }
            let value = if cpu {
                ticks.saturating_sub(s.ticks)
            } else {
                u.ri_phys_footprint
            };
            s.seen = true;
            s.ticks = ticks;
            if let Some(scale) = scale {
                if cpu && name_matches(s.name.as_bytes(), &self.query) {
                    super::super::rank_process(
                        &mut self.individual,
                        &mut self.identities,
                        value as f64 * scale,
                        pid,
                        s.start,
                        || s.name.clone(),
                    );
                }
                if cpu || grouped {
                    let g = self.groups.entry(Rc::clone(&s.group)).or_default();
                    g.0 = g.0.saturating_add(value);
                    g.1 += 1;
                } else if name_matches(s.name.as_bytes(), &self.query) {
                    super::super::rank_process(
                        &mut top,
                        &mut self.identities,
                        value as f64,
                        pid,
                        s.start,
                        || s.name.clone(),
                    );
                }
            }
        }
        self.previous.retain(|_, s| std::mem::take(&mut s.seen));
        if let Some(scale) = scale {
            for (name, (value, count)) in self.groups.drain() {
                if !name_matches(name.as_bytes(), &self.query) {
                    continue;
                }
                rank_group(
                    &mut top,
                    &mut self.group_names,
                    value as f64 * scale,
                    &name,
                    count,
                );
            }
        }
        Some(top)
    }
}
