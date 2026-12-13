#[cfg(any(test, target_os = "macos"))]
mod darwin;
pub mod memory;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
pub mod native;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
pub mod native;
pub mod network;
use native::Processes;
pub mod storage;
pub mod summary;

use std::path::Path;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::{self, Receiver, Sender},
    Arc,
};
use std::thread;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Cpu,
    Memory,
    Storage,
}

pub struct Reply {
    pub generation: u64,
    pub detail: Detail,
    pub individual: Vec<(String, f64)>,
    pub identities: Vec<crate::desktop_state::ProcessIdentity>,
    pub rows: Option<Vec<(String, f64)>>,
}

type Job = (u64, Option<Detail>, bool);

pub struct Workers {
    generation: Arc<AtomicU64>,
    processes: Sender<Job>,
    disk: Sender<Job>,
    pub replies: Receiver<Reply>,
}

impl Workers {
    pub fn new(notify: impl Fn() + Clone + Send + 'static) -> std::io::Result<Self> {
        let generation = Arc::new(AtomicU64::new(0));
        let (send, replies) = mpsc::channel();
        let (processes, process_jobs) = mpsc::channel::<Job>();
        let (disk, disk_jobs) = mpsc::channel::<Job>();
        for (name, jobs) in [("process", process_jobs), ("storage", disk_jobs)] {
            let generation = generation.clone();
            let send = send.clone();
            let notify = notify.clone();
            thread::Builder::new()
                .name(format!("pulse-{name}"))
                .stack_size(384 * 1024)
                .spawn(move || {
                    let mut last_gen = None;
                    let mut proc = Processes::default();
                    for (id, detail, grouped) in jobs {
                        let cancelled = || generation.load(Ordering::Acquire) != id;
                        if cancelled() {
                            continue;
                        }
                        if last_gen != Some(id) {
                            proc = Processes::default();
                            last_gen = Some(id);
                        }
                        let Some(detail) = detail else { continue };
                        let rows = match detail {
                            Detail::Cpu | Detail::Memory => {
                                proc.sample(detail == Detail::Cpu, grouped, cancelled)
                            }
                            Detail::Storage => {
                                storage::largest(Path::new("/"), cancelled).map(|entries| {
                                    entries.into_iter().map(|(p, b)| (p, b as f64)).collect()
                                })
                            }
                        };
                        if !cancelled()
                            && send
                                .send(Reply {
                                    generation: id,
                                    detail,
                                    rows,
                                    identities: std::mem::take(&mut proc.identities),
                                    individual: std::mem::take(&mut proc.individual),
                                })
                                .is_ok()
                        {
                            notify();
                        }
                    }
                })?;
        }
        Ok(Self {
            generation,
            processes,
            disk,
            replies,
        })
    }

    pub fn cancel(&self) {
        let id = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        // Drop the process drawer’s descriptors even when no new scan follows.
        let _ = self.processes.send((id, None, false));
    }
    pub fn current(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
    pub fn request(&self, detail: Detail, grouped: bool) -> bool {
        let tx = if detail == Detail::Storage {
            &self.disk
        } else {
            &self.processes
        };
        tx.send((self.current(), Some(detail), grouped)).is_ok()
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(target_os = "linux")]
pub(super) fn display(raw: &str) -> String {
    let name = raw
        .trim()
        .trim_end_matches(" (deleted)")
        .trim_end_matches(".desktop");
    if let Some(label) = known_app(name) {
        return label.into();
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => {
            format!("{}{}", first.to_uppercase(), chars.as_str()).replace(char::is_control, " ")
        }
        None => "?".into(),
    }
}

pub(super) fn known_app(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "chrome"
        | "google chrome"
        | "google-chrome"
        | "google-chrome-stable"
        | "com.google.chrome" => "Chrome",
        "firefox" | "firefox-esr" | "org.mozilla.firefox" | "firefox_firefox" => "Firefox",
        "feishu" | "bytedance-feishu" | "com.bytedance.feishu" => "Feishu",
        "code" | "visual studio code" | "visual-studio-code" | "com.visualstudio.code" => "VS Code",
        "cursor" | "cursor-cursor" => "Cursor",
        _ => return None,
    })
}

pub(super) const TOP_PROCESSES: usize = 10;

pub(super) fn rank(
    top: &mut Vec<(String, f64)>,
    value: f64,
    label: impl FnOnce() -> String,
) -> Option<usize> {
    if top.len() == TOP_PROCESSES {
        if value <= top[TOP_PROCESSES - 1].1 {
            return None;
        }
        top.pop();
    }
    let label = label();
    let index =
        top.partition_point(|(name, score)| *score > value || (*score == value && name <= &label));
    top.insert(index, (label, value));
    Some(index)
}

fn group_label(name: &str, count: usize) -> String {
    if count > 1 {
        format!("{name} ({count})")
    } else {
        name.into()
    }
}

pub(super) fn rank_process(
    top: &mut Vec<(String, f64)>,
    ids: &mut Vec<crate::desktop_state::ProcessIdentity>,
    value: f64,
    pid: i32,
    born: u64,
    label: impl FnOnce() -> String,
) {
    if let Some(index) = rank(top, value, label) {
        ids.insert(index, crate::desktop_state::ProcessIdentity { pid, born });
        ids.truncate(TOP_PROCESSES);
    }
}
