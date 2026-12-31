//! Desktop-only discrete adapters. Discovery runs once without opening NVML.
//! A lazy worker coalesces ticks and releases the driver when the card is hidden.
use crate::i18n::tr;
use crate::{collectors::memory::GIB, App, GpuProcess, GraphicsReading};
use slint::{ComponentHandle, Model, VecModel};
use std::sync::{mpsc, Arc, Mutex};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "linux", windows))]
mod nvml;
#[cfg(windows)]
mod windows;

struct Adapter {
    name: String,
    #[cfg(target_os = "linux")]
    pci: String,
    #[cfg(windows)]
    occurrence: usize,
}

impl From<&str> for crate::GraphicsAdapter {
    fn from(name: &str) -> Self {
        let (brand, model) = name
            .split_once(' ')
            .filter(|(brand, _)| matches!(*brand, "NVIDIA" | "AMD" | "Intel"))
            .unwrap_or(("", name));
        Self {
            brand: brand.into(),
            model: model.into(),
        }
    }
}

#[derive(Default)]
struct Sample {
    issue: &'static str,
    usage: Option<u32>,
    memory: Option<(u64, u64)>,
    temperature: Option<u32>,
    power: Option<u32>,
    clock: Option<u32>,
    processes: Option<Vec<Process>>,
    partial: bool,
}

struct Process {
    name: String,
    pid: u32,
    bytes: Option<u64>,
}

impl Sample {
    fn reading(&self) -> GraphicsReading {
        let watts = self.power.map(|mw| {
            if mw % 1000 == 0 {
                format!("{} W", mw / 1000)
            } else {
                format!("{:.1} W", mw as f64 / 1000.)
            }
        });
        GraphicsReading {
            issue: self.issue.into(),
            live: self.usage.is_some()
                || self.memory.is_some()
                || self.temperature.is_some()
                || self.power.is_some()
                || self.clock.is_some(),
            usage: self.usage.map_or(-1, |v| v as i32),
            memory: self
                .memory
                .map(|(used, total)| {
                    format!("{:.1} / {:.1} GiB", used as f64 / GIB, total as f64 / GIB)
                })
                .unwrap_or_else(|| "--".into())
                .into(),
            temperature: self
                .temperature
                .map(|v| format!("{v}°C"))
                .unwrap_or_else(|| "--".into())
                .into(),
            power: watts.unwrap_or_else(|| "--".into()).into(),
            clock: self
                .clock
                .map(|v| format!("{v} MHz"))
                .unwrap_or_else(|| "--".into())
                .into(),
        }
    }

    fn publish(&self, ui: &App, expanded: bool) {
        ui.set_gpu_reading(self.reading());
        if !expanded {
            return;
        }
        let rows = self.processes.as_deref().unwrap_or_default();
        let status = match (&self.processes, self.partial) {
            (None, _) => tr("gpu.no_processes"),
            (Some(_), true) if rows.is_empty() => tr("gpu.incomplete"),
            (Some(_), true) => tr("gpu.some"),
            (Some(_), false) if rows.is_empty() => tr("gpu.idle"),
            _ => "",
        };
        ui.set_gpu_status(status.into());
        if let Some(model) = ui
            .get_gpu_processes()
            .as_any()
            .downcast_ref::<VecModel<GpuProcess>>()
        {
            crate::update_rows_in_place(model, rows.iter().map(Process::row));
        }
    }
}

impl Process {
    fn row(&self) -> GpuProcess {
        GpuProcess {
            name: if self.name.is_empty() {
                tr("process.unknown").into()
            } else {
                self.name.as_str().into()
            },
            pid: self.pid.to_string().into(),
            memory: match self.bytes {
                Some(b) if b as f64 >= GIB => format!("{:.2} GiB", b as f64 / GIB).into(),
                Some(b) => format!("{:.1} MiB", b as f64 / 1_048_576.).into(),
                None => "--".into(),
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    index: usize,
    expanded: bool,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Request {
    generation: u64,
    target: Option<Target>,
}

struct Worker {
    wake: mpsc::SyncSender<()>,
    request: Arc<Mutex<Request>>,
}

impl Worker {
    fn start(ui: &App, adapters: Arc<[Adapter]>) -> Option<Self> {
        let request = Arc::new(Mutex::new(Request::default()));
        let latest = request.clone();
        let weak = ui.as_weak();
        let (wake, jobs) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("pulse-gpu".into())
            .spawn(move || {
                let mut source = Source::default();
                let mut selected = None;
                for () in jobs {
                    let job = *latest.lock().unwrap();
                    // A failed lookup on one device must never delay a
                    // different one. Drop the driver on hide and on switch.
                    let index = job.target.map(|t| t.index);
                    if selected != index {
                        selected = index;
                        source = Source::default();
                    }
                    let Some(target) = job.target else {
                        continue;
                    };
                    let current = || *latest.lock().unwrap() == job;
                    let sample = source.read(adapters.get(target.index), target.expanded, &current);
                    if !current() {
                        continue;
                    }
                    let guard = latest.clone();
                    let _ = weak.upgrade_in_event_loop(move |ui| {
                        if *guard.lock().unwrap() != job || ui.get_masked() {
                            return;
                        }
                        sample.publish(&ui, target.expanded);
                    });
                }
            })
            .ok()?;
        Some(Self { wake, request })
    }

    fn update(&self, target: Option<Target>, tick: bool) {
        let mut request = self.request.lock().unwrap();
        let changed = request.target != target;
        if changed {
            request.generation = request.generation.wrapping_add(1);
            request.target = target;
        }
        if changed || (target.is_some() && tick) {
            // One queued wakeup is enough. The worker always takes the most
            // recent request, even when the driver falls behind the UI.
            let _ = self.wake.try_send(());
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.update(None, false);
    }
}

#[derive(Default)]
struct Source {
    #[cfg(any(target_os = "linux", windows))]
    driver: Option<nvml::Driver>,
    #[cfg(any(target_os = "linux", windows))]
    retry: Option<(std::time::Instant, &'static str)>,
}

impl Source {
    #[cfg(any(target_os = "linux", windows))]
    fn read(
        &mut self,
        adapter: Option<&Adapter>,
        expanded: bool,
        current: &impl Fn() -> bool,
    ) -> Sample {
        use std::time::{Duration, Instant};
        let Some(adapter) = adapter.filter(|a| a.name.starts_with("NVIDIA ")) else {
            *self = Self::default();
            return Sample::default();
        };
        if !current() {
            return Sample::default();
        }
        if let Some((at, issue)) = self.retry {
            if at > Instant::now() {
                return Sample {
                    issue,
                    ..Sample::default()
                };
            }
            self.retry = None;
        }
        let driver = self.driver.take().map_or_else(nvml::Driver::open, Ok);
        let result = driver.and_then(|driver| {
            let sample = driver.read(adapter, expanded, current)?;
            self.driver = Some(driver);
            Ok(sample)
        });
        match result {
            Ok(sample) => sample,
            Err(error) => {
                let issue = error.message();
                if current() {
                    self.retry = Some((Instant::now() + Duration::from_secs(10), issue));
                }
                Sample {
                    issue,
                    ..Sample::default()
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn read(&mut self, _: Option<&Adapter>, _: bool, _: &impl Fn() -> bool) -> Sample {
        Sample::default()
    }
}

#[derive(Default)]
pub struct Monitor {
    #[cfg(any(target_os = "linux", windows))]
    discovery: Option<mpsc::Receiver<Vec<Adapter>>>,
    adapters: Arc<[Adapter]>,
    worker: Option<Worker>,
    target: Option<Target>,
}

impl Monitor {
    // Only the regular desktop entry point starts discovery. Apple Silicon
    // has integrated graphics, so it needs neither a probe nor a sampler.
    #[cfg(any(target_os = "linux", windows))]
    pub fn discover(&mut self, ui: &App) {
        #[cfg(windows)]
        use self::windows::discrete;
        #[cfg(target_os = "linux")]
        use linux::discrete;

        let (tx, rx) = mpsc::channel();
        let weak = ui.as_weak();
        if std::thread::Builder::new()
            .name("pulse-gpu-probe".into())
            .spawn(move || {
                if tx.send(discrete()).is_ok() {
                    let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_worker_ready());
                }
            })
            .is_ok()
        {
            self.discovery = Some(rx);
        }
    }

    #[cfg(any(target_os = "linux", windows))]
    pub fn finish_discovery(&mut self, ui: &App) -> bool {
        let Some(Ok(adapters)) = self.discovery.as_ref().map(|rx| rx.try_recv()) else {
            return false;
        };
        self.discovery = None;
        if adapters.is_empty() {
            return false;
        }
        ui.set_gpu_models(crate::model(
            adapters.iter().map(|a| a.name.as_str().into()).collect(),
        ));
        self.adapters = adapters.into();
        true
    }

    #[cfg(test)]
    pub fn started(&self) -> bool {
        self.worker.is_some()
    }

    pub fn refresh(&mut self, ui: &App, visible: bool, tick: bool) {
        let target = visible.then(|| Target {
            index: ui.get_gpu_index() as usize,
            expanded: ui.get_drawer_key() == "gpu",
        });
        let changed = target != self.target;
        if changed {
            if target.map(|t| t.index) != self.target.map(|t| t.index) {
                ui.set_gpu_reading(Default::default());
            }
            self.target = target;
            ui.set_gpu_processes(crate::model(Vec::new()));
            ui.set_gpu_status(if target.is_some_and(|t| t.expanded) {
                tr("monitor.sampling").into()
            } else {
                "".into()
            });
        }
        let active = target.filter(|t| {
            self.adapters
                .get(t.index)
                .is_some_and(|a| a.name.starts_with("NVIDIA "))
        });
        if active.is_some() && self.worker.is_none() {
            self.worker = Worker::start(ui, self.adapters.clone());
        }
        if let Some(t) = target {
            if changed && !self.adapters.is_empty() && (active.is_none() || self.worker.is_none()) {
                Sample::default().publish(ui, t.expanded);
            }
        }
        if let Some(worker) = &self.worker {
            worker.update(active, tick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sensor_units_and_preserves_idle_and_missing_readings() {
        let mut sample = Sample::default();
        let empty = sample.reading();
        assert!(!empty.live);
        assert_eq!(empty.usage, -1);
        assert_eq!(empty.memory, "--");
        sample.usage = Some(0);
        sample.memory = Some((2_470_000_000, 8 << 30));
        sample.power = Some(28_000);
        let partial = sample.reading();
        assert!(partial.live);
        assert_eq!(partial.usage, 0);
        assert_eq!(partial.memory, "2.3 / 8.0 GiB");
        assert_eq!(partial.power, "28 W");
        assert_eq!(partial.clock, "--");
        assert_eq!(partial.temperature, "--");
        sample.temperature = Some(56);
        sample.clock = Some(1800);
        sample.power = Some(28_350);
        let full = sample.reading();
        assert_eq!(full.temperature, "56°C");
        assert_eq!(full.clock, "1800 MHz");
        assert_eq!(full.power, "28.4 W");
        let mut process = Process {
            name: String::new(),
            pid: 77,
            bytes: None,
        };
        assert_eq!(process.row().pid, "77");
        assert_eq!(process.row().memory, "--");
        process.bytes = Some(0);
        assert_eq!(process.row().memory, "0.0 MiB");
        process.bytes = Some(3 << 29);
        assert_eq!(process.row().memory, "1.50 GiB");
    }

    #[test]
    fn delayed_gpu_jobs_are_invalidated_on_reopen_and_wakeups_coalesce() {
        let (wake, jobs) = mpsc::sync_channel(1);
        let worker = Worker {
            wake,
            request: Default::default(),
        };
        let drawer = Some(Target {
            index: 0,
            expanded: true,
        });
        worker.update(drawer, false);
        let first = *worker.request.lock().unwrap();
        for _ in 0..20 {
            worker.update(drawer, true);
        }
        assert_eq!(first.generation, worker.request.lock().unwrap().generation);
        assert_eq!(jobs.try_iter().count(), 1);
        worker.update(drawer, false);
        assert!(jobs.try_recv().is_err());
        worker.update(None, false);
        worker.update(drawer, false);
        assert!(*worker.request.lock().unwrap() != first);
        assert_eq!(jobs.try_iter().count(), 1);
    }
}
