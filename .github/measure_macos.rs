use super::memory_metric::{Bytes, FOOTPRINT_LIMIT, GROWTH_LIMIT};
use super::*;
use std::mem::MaybeUninit;

fn cpu_seconds() -> f64 {
    let mut usage = MaybeUninit::uninit();
    assert_eq!(
        unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) },
        0
    );
    let u = unsafe { usage.assume_init() };
    let seconds = |v: libc::timeval| v.tv_sec as f64 + f64::from(v.tv_usec) / 1e6;
    seconds(u.ru_utime) + seconds(u.ru_stime)
}

// Read both fields in the same libproc snapshot of this GUI process.
fn memory() -> (u64, u64) {
    let u = collectors::native::usage(std::process::id() as i32)
        .unwrap_or_else(|| panic!("proc_pid_rusage(self): {}", io::Error::last_os_error()));
    assert!(
        u.ri_phys_footprint > 0 && u.ri_resident_size > 0,
        "missing process memory counters"
    );
    (u.ri_phys_footprint, u.ri_resident_size)
}

// Called on the Cocoa main thread before the application starts any workers.
pub(super) fn isolate() -> io::Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("config.toml"),
        "auto_check_updates = false\nrefresh_seconds = 1\n",
    )?;
    std::env::set_var("PULSE_PAD_CONFIG_DIR", dir.path());
    Ok(dir)
}

const CASES: [(&str, bool); 4] = [
    ("cpu", true),
    ("cpu", false),
    ("memory", true),
    ("memory", false),
];
const WARMUP: Duration = Duration::from_secs(10);
const WINDOW: Duration = Duration::from_secs(61);

struct Window {
    start: Instant,
    cpu_start: f64,
    footprint: Bytes,
    rss: Bytes,
    samples: u64,
    min_rows: usize,
}

pub(super) struct Measurement {
    _timer: Timer,
    passed: Rc<Cell<usize>>,
}

impl Measurement {
    pub(super) fn finish(self) -> io::Result<()> {
        if self.passed.get() == CASES.len() {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "macOS resource gate: {}/{} views passed",
                self.passed.get(),
                CASES.len()
            )))
        }
    }
}

pub(super) fn start(ui: &App) -> Measurement {
    let mut case = 0;
    let mut since = Instant::now();
    let mut window = None;
    let mut warmup_peak = 0;
    let passed = Rc::new(Cell::new(0));
    let count = Rc::clone(&passed);
    let ui = ui.as_weak();
    let timer = Timer::default();
    println!("AppKit bench PID={} units=bytes footprint_peak_limit_exclusive={FOOTPRINT_LIMIT} footprint_delta_limit={GROWTH_LIMIT} single_core_limit_exclusive=3%", std::process::id());
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(&(drawer, grouped)) = CASES.get(case) else { return };
        let ui = ui.unwrap();
        if ui.get_drawer_key() != drawer || ui.get_grouped() != grouped {
            ui.invoke_grouping(grouped);
            if ui.get_drawer_key() != drawer {
                ui.invoke_activate(drawer.into());
            }
            since = Instant::now();
            window = None;
            warmup_peak = 0;
            return;
        }
        let (footprint, rss) = memory();
        if since.elapsed() < WARMUP {
            warmup_peak = warmup_peak.max(footprint);
            return;
        }
        let rows = ui.get_detail_labels().row_count();
        let stats = window.get_or_insert_with(|| Window {
            start: Instant::now(),
            cpu_start: cpu_seconds(),
            footprint: Bytes::new(footprint),
            rss: Bytes::new(rss),
            samples: 0,
            min_rows: rows,
        });
        stats.footprint.observe(footprint);
        stats.rss.observe(rss);
        stats.samples += 1;
        stats.min_rows = stats.min_rows.min(rows);
        let elapsed = stats.start.elapsed();
        if elapsed < WINDOW || stats.samples < WINDOW.as_secs() + 1 {
            return;
        }
        let seconds = elapsed.as_secs_f64();
        let cpu = 100. * (cpu_seconds() - stats.cpu_start) / seconds;
        let ok = stats.min_rows > 0 && stats.footprint.footprint_ok(warmup_peak) && cpu < 3.;
        println!("{drawer} grouped={grouped} elapsed={seconds:.1}s samples={} min_rows={} phys_footprint[{}] rss[{}] warmup_footprint_peak={warmup_peak} CPU={cpu:.2}% passed={ok}",
            stats.samples, stats.min_rows, stats.footprint, stats.rss);
        count.set(count.get() + usize::from(ok));
        case += 1;
        if case == CASES.len() {
            ui.invoke_close_app();
        }
    });
    Measurement {
        _timer: timer,
        passed,
    }
}
