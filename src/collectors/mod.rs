mod apps;
pub mod cpu;
pub mod memory;
pub mod network;
mod process;
pub mod storage;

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
                    let mut proc = process::Processes::default();
                    for (id, detail, grouped) in jobs {
                        let cancelled = || generation.load(Ordering::Acquire) != id;
                        if cancelled() {
                            continue;
                        }
                        if last_gen != Some(id) {
                            proc = process::Processes::default();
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
