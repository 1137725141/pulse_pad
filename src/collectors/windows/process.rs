use super::super::{known_app, name_matches, rank_group, rank_process, watch};
use std::{collections::HashMap, mem::size_of, time::Instant};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::*, ProcessStatus::*, SystemInformation::GetSystemTimeAsFileTime,
        Threading::*,
    },
};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}
fn times(pid: i32) -> Option<(Handle, u64, u64)> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid.try_into().ok()?) };
    if raw.is_null() {
        return None;
    }
    let h = Handle(raw);
    let mut start = FILETIME::default();
    let (mut end, mut kernel, mut user) = (start, start, start);
    if unsafe { GetProcessTimes(raw, &mut start, &mut end, &mut kernel, &mut user) } == 0 {
        return None;
    }
    Some((h, ticks(start), ticks(kernel) + ticks(user)))
}
pub fn birth(pid: i32) -> Option<u64> {
    Some(times(pid)?.1)
}
fn working_set(h: &Handle) -> Option<u64> {
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    let ok = unsafe {
        K32GetProcessMemoryInfo(h.0, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32)
    };
    (ok != 0).then_some(m.WorkingSetSize as u64)
}
#[derive(Default)]
pub struct Processes {
    pub query: String,
    pub watch: watch::Watch,
    pub group_names: Vec<String>,
    pub individual: Vec<(String, f64)>,
    pub identities: Vec<crate::desktop_state::ProcessIdentity>,
    last: Option<Instant>,
    previous: HashMap<i32, (u64, u64, bool)>,
    groups: HashMap<String, (f64, usize)>,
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
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return None;
        }
        let snapshot = Handle(raw);
        let mut info = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut valid = unsafe { Process32FirstW(snapshot.0, &mut info) };
        if valid == 0 {
            return None;
        }
        let now = Instant::now();
        let elapsed = self
            .last
            .replace(now)
            .map(|t| now.duration_since(t).as_secs_f64())
            .filter(|s| *s > 0.);
        let mut clock = FILETIME::default();
        unsafe {
            GetSystemTimeAsFileTime(&mut clock);
        }
        if self.watch.enabled() {
            self.watch.start(now, 1e-7);
        }
        self.individual.clear();
        self.identities.clear();
        self.group_names.clear();
        self.groups.clear();
        let mut top = Vec::new();
        while valid != 0 {
            if cancelled() {
                return None;
            }
            let pid = info.th32ProcessID as i32;
            let name = super::label(&info.szExeFile);
            valid = unsafe { Process32NextW(snapshot.0, &mut info) };
            let Some((handle, born, time)) = times(pid) else {
                continue;
            };
            let before = self.previous.insert(pid, (born, time, true));
            let base = std::path::Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&name);
            let group = known_app(base).unwrap_or(base);
            let rss = (!cpu || self.watch.enabled())
                .then(|| working_set(&handle))
                .flatten();
            if self.watch.enabled() {
                self.watch.observe(pid, group, |_| {
                    Some(watch::Reading {
                        born,
                        ticks: time,
                        age: Some(ticks(clock).saturating_sub(born) / 10_000_000),
                        rss,
                        app_pages: rss.map(|n| (n, 0)),
                    })
                });
            }
            let value = if cpu {
                let Some(seconds) = elapsed else {
                    continue;
                };
                let old = before
                    .filter(|(id, _, _)| *id == born)
                    .map_or(time, |(_, n, _)| n);
                time.saturating_sub(old) as f64 / (100_000. * seconds)
            } else {
                let Some(n) = rss else {
                    continue;
                };
                n as f64
            };
            if cpu || grouped {
                let g = self.groups.entry(group.to_owned()).or_default();
                g.0 += value;
                g.1 += 1;
            }
            if (cpu || !grouped) && name_matches(name.as_bytes(), &self.query) {
                rank_process(
                    if cpu { &mut self.individual } else { &mut top },
                    &mut self.identities,
                    value,
                    pid,
                    born,
                    || name,
                );
            }
        }
        self.previous.retain(|_, (_, _, seen)| std::mem::take(seen));
        for (name, (value, count)) in self.groups.drain() {
            if name_matches(name.as_bytes(), &self.query) {
                rank_group(&mut top, &mut self.group_names, value, &name, count);
            }
        }
        Some(top)
    }
}
