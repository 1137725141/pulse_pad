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
fn memory() -> (u64, u64, u64) {
    let u = collectors::native::usage(std::process::id() as i32)
        .unwrap_or_else(|| panic!("proc_pid_rusage(self): {}", io::Error::last_os_error()));
    assert!(
        u.ri_phys_footprint > 0 && u.ri_resident_size > 0,
        "missing process memory counters"
    );
    (
        u.ri_phys_footprint,
        u.ri_resident_size,
        u.ri_lifetime_max_phys_footprint,
    )
}

fn checkpoint(stage: &str) {
    let (footprint, rss, lifetime_peak) = memory();
    println!("AppKit {stage} phys_footprint={footprint} rss={rss} lifetime_peak={lifetime_peak}");
    assert!(
        footprint.max(lifetime_peak) < FOOTPRINT_LIMIT,
        "footprint cap at {stage}"
    );
}

// Called on the Cocoa main thread before the application starts any workers.
pub(super) fn isolate() -> io::Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("config.toml"),
        "auto_check_updates = false\nrefresh_seconds = 1\n",
    )?;
    // Render two full application lists even on an idle, isolated runner.
    let now = memo::now() / 1000;
    let (day, month) = collectors::traffic::periods(now).unwrap();
    let mut entries = serde_json::Map::new();
    for i in 1..=6 {
        let bytes = serde_json::json!({"up": i * 1_000_000, "down": (7 - i) * 2_000_000});
        entries.insert(
            format!("Test {i}"),
            serde_json::json!({"today": bytes, "month": bytes}),
        );
    }
    let zero = serde_json::json!({"up": 0, "down": 0});
    let ledger = serde_json::json!({
        "boot": 0, "day": day, "month": month, "today": zero, "monthly": zero, "last": {},
        "apps": {"started": now, "by_name": entries},
    });
    std::fs::write(dir.path().join("traffic.json"), ledger.to_string())?;
    std::env::set_var("PULSE_PAD_CONFIG_DIR", dir.path());
    Ok(dir)
}

const CASES: [(&str, bool); 6] = [
    ("cpu", true),
    ("cpu", false),
    ("memory", true),
    ("memory", false),
    ("monthly", true),
    ("live", true),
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
    expected: usize,
}

impl Measurement {
    pub(super) fn finish(self) -> io::Result<()> {
        if self.passed.get() == self.expected {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "macOS resource gate: {}/{} views passed",
                self.passed.get(),
                self.expected
            )))
        }
    }
}

// Check the actual Cocoa window after the asynchronous resize has settled.
fn glass_geometry(ui: &App, percent: i32, alpha: f64) {
    let scale = ui.window().scale_factor();
    let pixels = window_geometry::frame_pixels(310., scale);
    assert_eq!(ui.get_ui_scale_percent(), percent);
    assert_eq!(ui.window().size(), pixels);
    ui.window().with_winit_window(|native| platform::with_view(native, |view| {
        let window = view.window().expect("mapped NSWindow");
        let layer = unsafe { view.layer() }.expect("software surface layer");
        let backing = window.backingScaleFactor();
        let bounds = view.bounds().size;
        assert!(window.hasShadow() && layer.masksToBounds() && !layer.isOpaque());
        // Check the presented child, too. A correctly resized but empty or
        // stale backing layer would otherwise still pass the window tests.
        let children = unsafe { layer.sublayers() }.expect("software content layer");
        assert!(children.to_vec().iter().any(|child| {
            !child.isOpaque() && child.frame() == layer.bounds()
                && child.contentsScale() == layer.contentsScale()
                && unsafe { child.contents() }.is_some()
        }), "software layer did not follow the AppKit view");
        assert!(unsafe { !window.isOpaque() && window.backgroundColor().alphaComponent() < 1e-6 });
        assert!((unsafe { window.alphaValue() } - 1.).abs() < 1e-5);
        assert!(ui.get_supports_alpha());
        let [corner, glass, card, ink] = softbuffer::metrics::glass();
        println!("AppKit BGRA corner={corner} panel={glass} card={card} ink={ink}");
        assert_eq!(corner, 0);
        assert!(glass.abs_diff((alpha * 255.).round() as u8) <= 2);
        assert!(ink >= 250, "CPU text lost opacity");
        if alpha == 0.5 {
            // White card at 60% over 50% glass. Verify that AppKit
            // opacity is not being simulated by fading the entire window.
            assert!(card.abs_diff(204) <= 3, "day card did not transmit the desktop");
        }
        assert!((layer.cornerRadius() * backing - 14. * f64::from(scale)).abs() < 0.01);
        // Native backing pixels may differ from the renderer scale on a CI
        // display with an explicit 2x override. A point must be converted once.
        assert!((bounds.width * backing - f64::from(pixels.width)).abs() <= 1.);
        assert!((bounds.height * backing - f64::from(pixels.height)).abs() <= 1.);
        println!("AppKit {percent}% alpha={alpha} backing={backing} bounds={bounds:?} pixels={pixels:?}");
    })).flatten().expect("AppKit window handle");
}

// A separate GUI process repeats the original scale -> open sequence. The
// kernel lifetime peak also catches frames allocated between our checkpoints.
fn appearance(ui: &App) -> Measurement {
    softbuffer::metrics::observe_glass();
    let ui = ui.as_weak();
    let timer = Timer::default();
    let passed = Rc::new(Cell::new(0));
    let count = passed.clone();
    let mut step = 0;
    let mut standard_scale = 1.;
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let ui = ui.unwrap();
        match step {
            0 => {
                glass_geometry(&ui, 100, 0.90);
                standard_scale = ui.window().scale_factor();
                checkpoint("standard mapped");
                ui.invoke_opacity_change(0.72);
                ui.invoke_change_scale(85);
                checkpoint("compact requested");
            }
            1 => {
                assert!((ui.window().scale_factor() - standard_scale * 0.85).abs() < 1e-5);
                glass_geometry(&ui, 85, 0.72);
                checkpoint("compact presented");
                ui.invoke_change_scale(100);
                ui.invoke_opacity_change(0.90);
                checkpoint("standard requested");
            }
            2 => {
                assert_eq!(ui.window().scale_factor(), standard_scale);
                glass_geometry(&ui, 100, 0.90);
                checkpoint("standard restored");
                ui.invoke_activate("cpu".into());
                checkpoint("first drawer requested after restore");
            }
            3..=19 => {
                checkpoint("post-scale CPU drawer");
                if ui.get_detail_labels().row_count() > 0 && step >= 6 {
                    ui.invoke_activate("cpu".into());
                    ui.invoke_change_theme(ThemeMode::Light);
                    step = 20;
                    return;
                }
                assert!(step < 19, "CPU drawer never received process rows");
            }
            20 => {
                glass_geometry(&ui, 100, 0.96);
                checkpoint("light appearance");
                ui.invoke_opacity_change(0.84);
                ui.invoke_change_accent(Accent::Teal);
                ui.invoke_toggle_contrast();
            }
            21 => {
                glass_geometry(&ui, 100, 0.84);
                checkpoint("light custom opacity and contrast");
                ui.invoke_toggle_contrast();
                ui.invoke_system_theme(false);
                ui.invoke_change_theme(ThemeMode::System);
            }
            22 => {
                glass_geometry(&ui, 100, 0.90);
                checkpoint("dark preference retained");
                ui.invoke_system_theme(true);
                ui.set_pointer_away(true);
                ui.invoke_toggle_fade();
            }
            23 => {
                glass_geometry(&ui, 100, 0.69);
                checkpoint("pointer fade");
                ui.set_pointer_away(false);
            }
            24 => {
                glass_geometry(&ui, 100, 0.84);
                checkpoint("light preference restored");
                ui.invoke_toggle_fade();
                ui.invoke_opacity_change(0.5);
            }
            25 => {
                glass_geometry(&ui, 100, 0.5);
                checkpoint("daylight glass at minimum opacity");
                ui.invoke_open_settings();
            }
            26..=33 => {
                let language = (step - 25) % 8;
                assert!(ui.get_settings());
                assert_eq!(
                    ui.window().size(),
                    window_geometry::frame_pixels(428., standard_scale)
                );
                ui.global::<I18n>().invoke_choose(language);
                assert_eq!(ui.global::<I18n>().get_language(), language);
                checkpoint(i18n::CODES[language as usize]);
            }
            34 => {
                use slint::platform::{PointerEventButton, WindowEvent};
                let position = slint::LogicalPosition::new(272., 19.);
                let button = PointerEventButton::Left;
                ui.window()
                    .dispatch_event(WindowEvent::PointerMoved { position });
                ui.window()
                    .dispatch_event(WindowEvent::PointerPressed { position, button });
                ui.window()
                    .dispatch_event(WindowEvent::PointerReleased { position, button });
            }
            35 => {
                assert!(ui.get_mini() && ui.get_settings());
                assert_eq!(
                    ui.window().size(),
                    window_geometry::frame_pixels(36., standard_scale)
                );
                checkpoint("Mini toolbar button");
                ui.invoke_desktop_action("mini".into());
            }
            _ => {
                assert!(!ui.get_mini() && ui.get_settings());
                assert_eq!(
                    ui.window().size(),
                    window_geometry::frame_pixels(428., standard_scale)
                );
                checkpoint("settings restored");
                count.set(1);
                ui.invoke_close_app();
            }
        }
        step += 1;
    });
    Measurement {
        _timer: timer,
        passed,
        expected: 1,
    }
}

// Run each mode in a fresh process so previous drawers cannot inflate
// the resident baseline. Let AppKit map the window before hiding it.
fn resident(ui: &App, mode: &'static str, session: &Rc<Session>) -> Measurement {
    match mode {
        "mini" => ui.invoke_desktop_action("mini".into()),
        "daylight" => ui.invoke_change_theme(ThemeMode::Light),
        "dashboard" | "background" => {}
        _ => unreachable!(),
    }
    let session = Rc::clone(session);
    let ui = ui.as_weak();
    let timer = Timer::default();
    let passed = Rc::new(Cell::new(0));
    let count = passed.clone();
    let mut since = Instant::now();
    let mut hide_pending = mode == "background";
    let mut warmup_peak = 0;
    let mut window = None;
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let ui = ui.unwrap();
        if hide_pending {
            assert!(ui.window().is_visible());
            assert_eq!(ui.window().scale_factor(), 2.);
            ui.hide().expect("hide AppKit window");
            session.refresh(&ui, Refresh::View);
            hide_pending = false;
            since = Instant::now();
        }
        let (footprint, rss, lifetime) = memory();
        if since.elapsed() < WARMUP {
            warmup_peak = warmup_peak.max(footprint);
            return;
        }
        assert_eq!(ui.window().is_visible(), mode != "background");
        if mode == "background" {
            assert_eq!(session.clock.interval(), HIDDEN_INTERVAL);
        } else {
            assert_eq!(ui.window().scale_factor(), 2.);
            assert_eq!(ui.get_frame_height(), if mode == "mini" { 36. } else { 310. });
        }
        assert_eq!(ui.get_mini(), mode == "mini");
        assert_eq!(ui.global::<Theme>().get_light(), mode == "daylight");
        assert!(ui.get_drawer_key().is_empty());
        let stats = window.get_or_insert_with(|| {
            softbuffer::metrics::take();
            Window {
                start: Instant::now(),
                cpu_start: cpu_seconds(),
                footprint: Bytes::new(footprint),
                rss: Bytes::new(rss),
                samples: 0,
                min_rows: 0,
            }
        });
        stats.footprint.observe(footprint);
        stats.rss.observe(rss);
        stats.samples += 1;
        let elapsed = stats.start.elapsed();
        if elapsed < WINDOW || stats.samples <= WINDOW.as_secs() {
            return;
        }
        let cpu = 100. * (cpu_seconds() - stats.cpu_start) / elapsed.as_secs_f64();
        let frames = softbuffer::metrics::take();
        let rendered_cleanly = if mode == "background" {
            frames.reused == 0 && frames.copies == 0
        } else {
            frames.reused >= 50 && frames.copies == 0
        };
        let ok = lifetime < FOOTPRINT_LIMIT
            && stats.footprint.footprint_ok(warmup_peak)
            && cpu < 3.
            && rendered_cleanly;
        println!("::notice title=PulsePad resident::{mode} elapsed={elapsed:?} cpu_percent={cpu:.3} phys_footprint[{}] rss[{}] lifetime_peak={lifetime} frames={frames:?} passed={ok}", stats.footprint, stats.rss);
        count.set(usize::from(ok));
        ui.invoke_desktop_action("quit".into());
    });
    Measurement {
        _timer: timer,
        passed,
        expected: 1,
    }
}

pub(super) fn start(ui: &App, session: &Rc<Session>) -> Measurement {
    checkpoint("window shown");
    if std::env::args().any(|arg| arg == "--appearance") {
        return appearance(ui);
    }
    for mode in ["dashboard", "daylight", "mini", "background"] {
        if std::env::args().any(|arg| arg == format!("--{mode}")) {
            return resident(ui, mode, session);
        }
    }
    let mut case = 0;
    let mut since = Instant::now();
    let mut window = None;
    let mut warmup_peak = 0;
    let passed = Rc::new(Cell::new(0));
    let count = Rc::clone(&passed);
    let scale = ui.window().scale_factor();
    let pixel_width = ui.window().size().width;
    println!("AppKit window scale={scale} physical_width={pixel_width}");
    let ui = ui.as_weak();
    let timer = Timer::default();
    println!("AppKit bench PID={} units=bytes footprint_peak_limit_exclusive={FOOTPRINT_LIMIT} footprint_delta_limit={GROWTH_LIMIT} single_core_limit_exclusive=3%", std::process::id());
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(&(view, grouped)) = CASES.get(case) else { return };
        let ui = ui.unwrap();
        let period = match view {
            "monthly" => Some(TrafficPeriod::Month),
            "live" => Some(TrafficPeriod::LiveDown),
            _ => None,
        };
        let traffic = period.is_some();
        let drawer = if traffic { "network" } else { view };
        if ui.get_drawer_key() != drawer
            || (!traffic && ui.get_grouped() != grouped)
            || period.is_some_and(|p| ui.get_app_traffic().period != p) {
            println!("begin view={view} grouped={grouped}");
            checkpoint("before drawer change");
            if !traffic {
                ui.invoke_grouping(grouped);
            }
            if ui.get_drawer_key() != drawer {
                ui.invoke_activate(drawer.into());
            }
            if let Some(p) = period {
                ui.invoke_traffic_period(p);
            }
            checkpoint("drawer requested");
            since = Instant::now();
            window = None;
            warmup_peak = 0;
            return;
        }
        let (footprint, rss, lifetime_peak) = memory();
        if since.elapsed() < WARMUP {
            warmup_peak = warmup_peak.max(footprint);
            return;
        }
        let rows = if view == "live" {
            let info = ui.get_app_traffic();
            assert_eq!(info.period, TrafficPeriod::LiveDown);
            assert_eq!(ui.get_frame_height(), 560.);
            assert!(!info.caption.is_empty() && info.speeds.row_count() <= 5);
            // The runner may have no active attributable internet connections.
            info.speeds.row_count()
        } else if traffic {
            let info = ui.get_app_traffic();
            assert_eq!(info.period, TrafficPeriod::Month);
            assert_eq!((info.uploads.row_count(), info.downloads.row_count()), (5, 5));
            assert_eq!(ui.get_frame_height(), 626.);
            info.uploads.row_count() + info.downloads.row_count()
        } else {
            ui.get_detail_labels().row_count()
        };
        let stats = window.get_or_insert_with(|| {
            softbuffer::metrics::take(); // Exclude resize and warmup from frame counts.
            Window {
                start: Instant::now(),
                cpu_start: cpu_seconds(),
                footprint: Bytes::new(footprint),
                rss: Bytes::new(rss),
                samples: 0,
                min_rows: rows,
            }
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
        let chart = match drawer { "cpu" => 0, "memory" => 1, "network" => 3, _ => unreachable!() };
        let graph_width = ui.get_charts().row_data(chart)
            .map_or(0, |image| image.size().width);
        let scale = ui.window().scale_factor();
        let pixel_width = ui.window().size().width;
        let sized = pixel_width == (320. * scale).round() as u32
            && graph_width == (renderer::WIDTH * renderer::raster_scale(scale)) as u32;
        if !traffic {
            assert!(ui.get_peak_label().starts_with("60s ↑ "), "missing history peak");
        }
        if drawer == "memory" {
            assert!(ui.get_memory_line().starts_with("Swap "), "missing swap summary");
        }
        let frames = softbuffer::metrics::take();
        // A stalled surface cannot pass as an efficient renderer. Count actual
        // Slint damage bounds separately from the full CGImage presented to CA.
        let painting = frames.partial > 0 && frames.reused > frames.copies;
        let ok = painting && lifetime_peak < FOOTPRINT_LIMIT && sized
            && (view == "live" || stats.min_rows > 0)
            && stats.footprint.footprint_ok(warmup_peak) && cpu < 3.;
        println!("{view} grouped={grouped} elapsed={seconds:.1}s scale={scale} window_width={pixel_width} chart_width={graph_width} samples={} min_rows={} phys_footprint[{}] rss[{}] warmup_footprint_peak={warmup_peak} lifetime_peak={lifetime_peak} CPU={cpu:.2}% passed={ok}",
            stats.samples, stats.min_rows, stats.footprint, stats.rss);
        println!("AppKit frames {frames:?}");
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            println!("::notice title=PulsePad resources::{view} grouped={grouped} scale={scale} cpu_percent={cpu:.2} phys_footprint[{}] warmup_peak={warmup_peak} lifetime_peak={lifetime_peak} min_rows={} frames={frames:?} passed={ok}", stats.footprint, stats.min_rows);
        }
        count.set(count.get() + usize::from(ok));
        case += 1;
        if case == CASES.len() {
            ui.invoke_close_app();
        }
    });
    Measurement {
        _timer: timer,
        passed,
        expected: CASES.len(),
    }
}
