use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{
    self, Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent,
};
use std::sync::atomic::{AtomicUsize, Ordering};

struct TestPlatform {
    window: Rc<MinimalSoftwareWindow>,
    time: Rc<Cell<Duration>>,
}

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.time.get()
    }
}

struct Desktop {
    ui: App,
    session: Rc<Session>,
    time: Rc<Cell<Duration>>,
    dir: PathBuf,
}

impl Desktop {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pulse_pad_ui_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let dir = dir.join("pulse_pad");
        std::fs::create_dir_all(&dir).unwrap();
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        let time = Rc::new(Cell::new(Duration::ZERO));
        platform::set_platform(Box::new(TestPlatform {
            window: window.clone(),
            time: time.clone(),
        }))
        .unwrap();
        let ui = App::new().unwrap();
        let session = initialize(&ui, dir.clone(), Config::default(), Memo::default()).unwrap();
        ui.show().unwrap();
        window.set_size(slint::LogicalSize::new(320., 348.));
        session.start_clock(&ui);
        let desktop = Self {
            ui,
            session,
            time,
            dir,
        };
        desktop.advance(200);
        desktop
    }

    fn advance(&self, millis: u64) {
        self.time
            .set(self.time.get() + Duration::from_millis(millis));
        platform::update_timers_and_animations();
    }

    fn click(&self, x: f32, y: f32) {
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        for event in [
            WindowEvent::PointerMoved { position },
            WindowEvent::PointerPressed { position, button },
            WindowEvent::PointerReleased { position, button },
        ] {
            self.ui.window().dispatch_event(event);
        }
        self.advance(200);
    }

    fn config(&self) -> Config {
        load(&self.dir).unwrap().0
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.session.cancel(&self.ui);
        std::fs::remove_dir_all(self.dir.parent().unwrap()).unwrap();
    }
}

#[test]
fn hit_testing_toolbar_cards_and_return_navigation() {
    let d = Desktop::new();
    assert!(d.ui.invoke_drag_at(145., 18.));
    for (x, y) in [
        (81., 18.),
        (211., 19.),
        (239., 19.),
        (268., 19.),
        (297., 19.),
        (145., 76.),
    ] {
        assert!(
            !d.ui.invoke_drag_at(x, y),
            "native drag overlaps a control at {x},{y}"
        );
    }
    d.click(239., 19.);
    assert!(d.ui.get_editing());
    d.click(81., 18.);
    assert!(d.ui.get_pad() && !d.ui.get_editing());
    assert!(d.ui.invoke_drag_at(211., 19.));
    d.ui.invoke_edit();
    assert!(!d.ui.get_editing());
    d.click(268., 18.);
    assert!(d.ui.get_settings());
    d.click(282., 54.);
    assert!(d.ui.get_pad() && !d.ui.get_settings());
    d.click(36., 18.);
    assert!(!d.ui.get_pad());
    d.click(239., 19.);
    d.click(268., 18.);
    assert!(d.ui.get_settings() && !d.ui.get_editing());
    assert!(d.ui.invoke_drag_at(211., 19.));
    d.ui.invoke_edit();
    assert!(!d.ui.get_editing());
    d.click(81., 18.);
    assert!(d.ui.get_pad() && !d.ui.get_settings());
    d.click(268., 18.);
    d.click(36., 18.);
    assert!(!d.ui.get_pad() && !d.ui.get_settings());
    d.click(297., 60.);
    assert_eq!(d.ui.get_drawer_key(), "cpu");
    d.click(297., 60.);
    assert_eq!(d.ui.get_drawer_key(), "");
    d.ui.invoke_activate("cpu".into());
    d.ui.invoke_activate("memory".into());
    assert_eq!(d.ui.get_drawer_key(), "memory");
    d.click(239., 19.);
    assert!(d.ui.get_editing());
    assert_eq!(d.ui.get_drawer_key(), "");
    d.click(48., 122.);
    assert_eq!(d.config().hidden, ["cpu"]);
    d.click(284., 122.);
    assert_eq!(d.config().order[..2], ["memory", "cpu"]);
    d.click(239., 19.);
    assert_eq!(d.ui.get_cards().row_count(), 3);
}

#[test]
fn settings_callbacks_preview_and_persist_including_hidden_interfaces() {
    let d = Desktop::new();
    assert!(d.ui.get_pinned() && d.config().always_on_top);
    assert_eq!(d.ui.global::<Theme>().get_panel_opacity(), 0.90);
    assert_eq!(d.session.clock.interval(), Duration::from_secs(1));
    d.click(211., 19.);
    assert!(!d.config().always_on_top);
    d.ui.invoke_open_settings();
    d.click(284., 140.);
    assert!(d.ui.get_pinned() && d.config().always_on_top);
    d.ui.invoke_opacity_change(0.72);
    assert_eq!(d.ui.global::<Theme>().get_panel_opacity(), 0.72);
    d.advance(170);
    assert_eq!(d.config().window_opacity, 0.72);
    for seconds in [2, 3, 1] {
        d.ui.invoke_frequency(seconds);
        assert_eq!(d.config().refresh_seconds, seconds as u64);
        assert_eq!(
            d.session.clock.interval(),
            Duration::from_secs(seconds as u64)
        );
    }
    d.ui.invoke_toggle("storage".into());
    assert_eq!(d.config().hidden, ["storage"]);
    assert_eq!(d.ui.get_cards().row_count(), 4);
    d.ui.invoke_select_interface("lo".into());
    assert_eq!(d.config().network.selected.as_deref(), Some("lo"));
    assert!(d.config().network.visible("lo"));
    d.ui.invoke_open_settings();
    d.ui.invoke_activate("network".into());
    assert_eq!(d.ui.get_detail_values().row_data(0).unwrap(), "lo");
    assert_eq!(d.ui.get_detail_labels().row_data(2).unwrap(), "累计下载");
    d.ui.invoke_opacity_change(0.50);
    d.ui.invoke_close_app();
    assert_eq!(d.config().window_opacity, 0.50);
    let legacy: Config = toml::from_str("pinned = false").unwrap();
    assert!(!legacy.always_on_top);
}

#[test]
fn memo_callbacks_debounce_order_edit_delete_and_flush_on_close() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    assert!(!d.session.clock.running());
    for title in ["first", "中文", "last"] {
        d.ui.invoke_add(title.into());
    }
    d.ui.invoke_task_action(1, "star".into());
    assert_eq!(d.ui.get_tasks().row_data(0).unwrap().title, "中文");
    d.ui.invoke_task_action(1, "done".into());
    assert_eq!(d.ui.get_tasks().row_data(2).unwrap().title, "中文");
    d.ui.invoke_changed_text("命令\n第二行".into());
    d.advance(399);
    assert!(!d.dir.join("memos.json").exists());
    d.advance(2);
    let saved = load(&d.dir).unwrap().1;
    assert!(saved.tasks[1].done && saved.tasks[1].starred);
    assert_eq!(saved.scratch, "命令\n第二行");
    assert!(!d.ui.get_editing());
    d.ui.invoke_rename_task(0, "改名".into());
    d.ui.invoke_task_action(2, "delete".into());
    d.ui.invoke_clear_done();
    d.ui.invoke_changed_text("立即保存".into());
    d.ui.invoke_close_app();
    let restored = load(&d.dir).unwrap().1;
    assert_eq!(restored.tasks.len(), 1);
    assert_eq!(restored.tasks[0].text, "改名");
    assert_eq!(restored.scratch, "立即保存");
    assert_eq!(std::fs::read_dir(&d.dir).unwrap().count(), 2);
}

#[test]
fn ranked_drawer_fits_the_actual_row_count_and_animates_closed() {
    let d = Desktop::new();
    let height = || d.ui.window().size().height;
    for key in ["cpu", "memory"] {
        d.ui.invoke_activate(key.into());
        d.session.cancel(&d.ui);
        for count in [3, 10] {
            d.session.update_rows(
                (0..count)
                    .map(|i| DetailRow {
                        label: format!("worker-{i}").into(),
                        value: "10.0%".into(),
                    })
                    .collect(),
            );
            d.advance(1);
            d.advance(150);
            assert_eq!(height(), 348 + 30 + 20 * count);
        }
        d.ui.invoke_activate(key.into());
        d.advance(1);
        d.advance(60);
        assert!((349..578).contains(&height()));
        d.advance(100);
        assert_eq!(height(), 348);
    }
}

#[test]
fn storage_refresh_discards_cache_and_collapse_cancels_work() {
    let d = Desktop::new();
    d.session.disk_cache.replace(Some(vec![DetailRow {
        label: "/cached".into(),
        value: "1 GiB".into(),
    }]));
    d.ui.invoke_activate("storage".into());
    assert_eq!(d.ui.get_detail_labels().row_data(0).unwrap(), "/cached");
    d.advance(200);
    d.click(275., 278.);
    assert!(d.session.disk_cache.borrow().is_none());
    assert!(d.ui.get_loading());
    let generation = d.session.workers.current();
    d.ui.invoke_activate("storage".into());
    assert!(d.session.workers.current() > generation);
    assert!(!d.ui.get_loading());
    d.ui.invoke_worker_ready();
    assert_eq!(d.ui.get_detail_labels().row_count(), 0);
}

#[test]
fn charts_pause_off_monitor_and_disk_image_survives_summary_ticks() {
    let d = Desktop::new();
    let images = || {
        d.ui.get_charts()
            .iter()
            .map(|img| img.to_rgba8_premultiplied().map(|b| b.as_bytes().as_ptr()))
            .collect::<Vec<_>>()
    };
    let disk = images()[2];
    assert!(disk.is_some());
    d.session.tick(&d.ui);
    assert_eq!(images()[2], disk);
    let snapshot = images();
    d.ui.invoke_open_settings();
    d.session.tick(&d.ui);
    assert_eq!(images(), snapshot);
    d.ui.invoke_page(true);
    d.session.tick(&d.ui);
    assert_eq!(images(), snapshot);
}

#[test]
fn grouping_autostart_repository_and_update_state() {
    let d = Desktop::new();
    assert!(d.ui.get_grouped());
    d.click(145., 72.);
    d.click(277., 121.);
    assert!(!d.ui.get_grouped() && !d.config().group_processes_by_app);
    d.click(231., 121.);
    assert!(d.config().group_processes_by_app);
    d.ui.invoke_open_settings();
    let file = d.session.autostart_path();
    d.ui.invoke_toggle_autostart();
    assert!(d.ui.get_autostart() && file.exists());
    d.ui.invoke_toggle_autostart();
    assert!(!file.exists());
    d.ui.invoke_repo_change("bad repo".into());
    d.ui.invoke_check_updates();
    assert!(!d.ui.get_updating() && d.ui.get_update_status().contains("owner/repo"));
    d.ui.invoke_repo_change("owner/repo".into());
    d.advance(200);
    assert_eq!(d.config().github_repo, "owner/repo");
    d.ui.invoke_toggle_auto_check();
    assert!(!d.config().auto_check_updates);
    d.session
        .update_tx
        .send((
            "owner/repo".into(),
            Ok(UpdateReply::Checked(Some("v2.0.0".into()))),
        ))
        .unwrap();
    d.ui.invoke_update_ready();
    assert!(d.ui.get_update_available());
    d.ui.invoke_repo_change("owner/other".into());
    assert!(!d.ui.get_update_available());
    d.session
        .update_tx
        .send((
            "owner/repo".into(),
            Ok(UpdateReply::Checked(Some("v9.0.0".into()))),
        ))
        .unwrap();
    d.ui.invoke_update_ready();
    assert!(!d.ui.get_update_available());
}
