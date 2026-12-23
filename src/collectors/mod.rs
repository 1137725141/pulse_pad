pub mod app_traffic;
mod capacity;
#[cfg(any(test, target_os = "macos"))]
mod darwin;
pub mod memory;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
pub mod native;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
pub mod native;
#[cfg(windows)]
#[path = "windows/mod.rs"]
pub mod native;
pub mod network;
use native::Processes;
#[cfg_attr(windows, path = "windows/storage.rs")]
pub mod storage;
pub mod summary;
pub mod traffic;
pub mod watch;

use std::path::PathBuf;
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
    pub query: String,
    pub directories: Vec<PathBuf>,
    pub watched: Vec<(watch::Target, watch::Usage)>,
    pub group_names: Vec<String>,
    pub detail: Detail,
    pub individual: Vec<(String, f64)>,
    pub identities: Vec<crate::desktop_state::ProcessIdentity>,
    pub rows: Option<Vec<(String, f64)>>,
}

#[derive(Default)]
struct Job {
    id: u64,
    detail: Option<Detail>,
    grouped: bool,
    query: String,
    directory: PathBuf,
    targets: Vec<watch::Target>,
}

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
                    for Job {
                        id,
                        detail,
                        grouped,
                        query,
                        directory,
                        targets,
                    } in jobs
                    {
                        let cancelled = || generation.load(Ordering::Acquire) != id;
                        if cancelled() {
                            continue;
                        }
                        if last_gen != Some(id) {
                            proc = Processes::default();
                            last_gen = Some(id);
                        }
                        let Some(detail) = detail else { continue };
                        let mut directories = Vec::new();
                        let rows = match detail {
                            Detail::Cpu | Detail::Memory => {
                                proc.query.clone_from(&query);
                                proc.watch.prepare(targets);
                                proc.sample(detail == Detail::Cpu, grouped, cancelled)
                            }
                            Detail::Storage => storage::desktop_children(&directory, cancelled)
                                .map(|entries| {
                                    entries
                                        .into_iter()
                                        .map(|(p, b)| {
                                            let name = if directory == storage::root() {
                                                p.as_os_str()
                                            } else {
                                                p.file_name().unwrap_or_default()
                                            };
                                            let label = name
                                                .to_string_lossy()
                                                .replace(char::is_control, " ");
                                            directories.push(p);
                                            (label, b as f64)
                                        })
                                        .collect()
                                }),
                        };
                        if !cancelled()
                            && send
                                .send(Reply {
                                    generation: id,
                                    watched: proc.watch.finish(),
                                    group_names: std::mem::take(&mut proc.group_names),
                                    directories,
                                    query,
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
        let _ = self.processes.send(Job {
            id,
            ..Default::default()
        });
    }
    pub fn current(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
    pub fn request(
        &self,
        detail: Detail,
        grouped: bool,
        query: &str,
        directory: PathBuf,
        targets: Vec<watch::Target>,
    ) -> bool {
        let tx = if detail == Detail::Storage {
            &self.disk
        } else {
            &self.processes
        };
        tx.send(Job {
            id: self.current(),
            detail: Some(detail),
            grouped,
            query: query.to_owned(),
            directory,
            targets,
        })
        .is_ok()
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

// Apply before ranking. Normal (empty-query) sampling does no additional
// name allocations, and editing a query never starts an extra process walk.
pub(super) fn name_matches(name: &[u8], query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if query.is_ascii() {
        name.windows(query.len())
            .any(|w| w.eq_ignore_ascii_case(query.as_bytes()))
    } else {
        String::from_utf8_lossy(name)
            .to_lowercase()
            .contains(&query.to_lowercase())
    }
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

// The group name is kept separately from its presentation suffix. A real
// application name may itself end with a number in parentheses.
fn rank_group(
    top: &mut Vec<(String, f64)>,
    names: &mut Vec<String>,
    value: f64,
    name: &str,
    count: usize,
) {
    if let Some(at) = rank(top, value, || group_label(name, count)) {
        names.insert(at, name.into());
        names.truncate(TOP_PROCESSES);
    }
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
