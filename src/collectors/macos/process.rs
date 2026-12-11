use super::super::{darwin::app_name, group_label, rank};
use std::{
    collections::HashMap,
    ffi::OsStr,
    mem::{size_of_val, MaybeUninit},
    os::unix::ffi::OsStrExt,
    path::Path,
    sync::OnceLock,
    time::Instant,
};

#[link(name = "proc")]
extern "C" {}

struct Sample {
    start: u64,
    ticks: u64,
    name: String,
    group: String,
    seen: bool,
}

#[derive(Default)]
pub struct Processes {
    pids: Vec<i32>,
    previous: HashMap<i32, Sample>,
    sampled_at: Option<Instant>,
    round: u32,
    values: Vec<(i32, u64)>,
    pub individual: Vec<(String, f64)>,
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

fn names(pid: i32) -> (String, String) {
    let mut bytes = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let n = unsafe { libc::proc_pidpath(pid, bytes.as_mut_ptr().cast(), bytes.len() as u32) };
    if n <= 0 {
        let name = format!("PID {pid}");
        return (name.clone(), name);
    }
    let len = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let path = Path::new(OsStr::from_bytes(&bytes[..len]));
    (
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        app_name(path),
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
        let mut top = Vec::new();
        let mut groups = HashMap::<&str, (u64, usize)>::new();
        // Freeze identity strings only after refreshing the cache, to keep the
        // aggregation pass allocation-free for already-known PIDs.
        self.values.clear();
        self.values.reserve(n);
        self.round = self.round.wrapping_add(1);
        for &pid in &self.pids[..n] {
            if cancelled() {
                return None;
            }
            let mut usage = MaybeUninit::<libc::rusage_info_v4>::uninit();
            if unsafe {
                libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast())
            } != 0
            {
                continue;
            }
            let u = unsafe { usage.assume_init() };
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
            let value = if cpu {
                ticks.saturating_sub(s.ticks)
            } else {
                u.ri_phys_footprint
            };
            s.seen = true;
            s.ticks = ticks;
            self.values.push((pid, value));
        }
        self.previous.retain(|_, s| std::mem::take(&mut s.seen));
        if let Some(scale) = scale {
            for &(pid, value) in &self.values {
                let s = &self.previous[&pid];
                if cpu {
                    rank(&mut self.individual, value as f64 * scale, || {
                        s.name.clone()
                    });
                }
                if cpu || grouped {
                    let g = groups.entry(&s.group).or_default();
                    g.0 = g.0.saturating_add(value);
                    g.1 += 1;
                } else {
                    rank(&mut top, value as f64, || s.name.clone());
                }
            }
            for (name, (value, count)) in groups {
                rank(&mut top, value as f64 * scale, || group_label(name, count));
            }
        }
        Some(top)
    }
}
