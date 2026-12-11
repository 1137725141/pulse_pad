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

#[allow(deprecated)]
fn resident_bytes() -> u64 {
    let mut task = MaybeUninit::<libc::mach_task_basic_info>::uninit();
    let mut count = libc::MACH_TASK_BASIC_INFO_COUNT;
    assert_eq!(
        unsafe {
            libc::task_info(
                libc::mach_task_self(),
                libc::MACH_TASK_BASIC_INFO,
                task.as_mut_ptr().cast(),
                &mut count,
            )
        },
        0
    );
    assert_eq!(count, libc::MACH_TASK_BASIC_INFO_COUNT);
    unsafe { task.assume_init() }.resident_size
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

pub(super) fn start(ui: &App) -> Timer {
    let cases = [
        ("cpu", true),
        ("cpu", false),
        ("memory", true),
        ("memory", false),
    ];
    let mut case = 0;
    let mut since = Instant::now();
    let mut baseline = None;
    let mut peak = 0;
    let ui = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let ui = ui.unwrap();
        let (drawer, grouped) = cases[case];
        if ui.get_drawer_key() != drawer || ui.get_grouped() != grouped {
            ui.invoke_grouping(grouped);
            if ui.get_drawer_key() != drawer {
                ui.invoke_activate(drawer.into());
            }
            since = Instant::now();
            baseline = None;
            peak = 0;
            return;
        }
        peak = peak.max(resident_bytes());
        if baseline.is_none() && since.elapsed() >= Duration::from_secs(5) {
            assert!(ui.get_detail_labels().row_count() > 0, "drawer has no samples");
            baseline = Some((Instant::now(), cpu_seconds()));
        }
        if let Some((start, ticks)) = baseline {
            let elapsed = start.elapsed().as_secs_f64();
            if elapsed >= 60. {
                let percent = 100. * (cpu_seconds() - ticks) / elapsed;
                println!("{drawer} grouped={grouped} RSS={peak} bytes CPU={percent:.2}% elapsed={elapsed:.1}s");
                assert!(peak < 50_000_000 && percent < 3.);
                case += 1;
                if case == cases.len() {
                    ui.invoke_close_app();
                }
            }
        }
    });
    timer
}
