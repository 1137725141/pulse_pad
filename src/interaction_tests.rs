use super::*;
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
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
    window: Rc<MinimalSoftwareWindow>,
    dir: PathBuf,
}

impl Desktop {
    fn new() -> Self {
        Self::with_config(Config::default())
    }

    fn with_gpu() -> Self {
        let d = Self::new();
        // UI fixtures never discover hardware or open the host's driver.
        d.ui.set_gpu_models(model(vec!["NVIDIA Test Adapter".into()]));
        d
    }

    fn with_config(cfg: Config) -> Self {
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
        renderer::notes_font::register(ui.window());
        let session = initialize(
            &ui,
            dir.clone(),
            dir.join("login-entry.lnk"),
            cfg,
            Memo::default(),
        )
        .unwrap();
        ui.show().unwrap();
        window.set_size(slint::LogicalSize::new(320., 310.));
        session.start_clock(&ui);
        let desktop = Self {
            ui,
            session,
            window,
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

    // Materialize conditional components (including auto-focused fields), as
    // the desktop renderer would before dispatching the next key event.
    fn draw(&self) {
        self.window
            .set_size(slint::LogicalSize::new(320., self.ui.get_frame_height()));
        self.window.draw_if_needed(|renderer| {
            let mut pixels =
                vec![slint::Rgb8Pixel::default(); 320 * self.window.size().height as usize];
            renderer.render(&mut pixels, 320);
        });
    }

    fn glass_frame(&self, scale: f32, percent: i32) -> (Vec<PremultipliedRgbaColor>, usize) {
        self.ui
            .window()
            .dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: scale,
            });
        self.ui.set_ui_scale_percent(percent);
        let size = window_geometry::frame_pixels(self.ui.get_frame_height(), scale);
        self.window.set_size(size);
        let w = size.width as usize;
        let mut frame = vec![PremultipliedRgbaColor::default(); w * size.height as usize];
        self.ui.window().request_redraw();
        self.window.draw_if_needed(|renderer| {
            renderer.render(&mut frame, w);
        });
        (frame, w)
    }

    fn press(&self, x: f32, y: f32) {
        let position = slint::LogicalPosition::new(x, y);
        self.move_pointer(x, y);
        self.ui
            .window()
            .dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
    }

    fn move_pointer(&self, x: f32, y: f32) {
        self.ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        });
    }

    fn release(&self, x: f32, y: f32) {
        self.ui
            .window()
            .dispatch_event(WindowEvent::PointerReleased {
                position: slint::LogicalPosition::new(x, y),
                button: PointerEventButton::Left,
            });
    }

    fn click(&self, x: f32, y: f32) {
        self.press(x, y);
        self.release(x, y);
        self.advance(200);
    }

    fn key(&self, key: impl Into<slint::SharedString>) {
        let text = key.into();
        self.ui
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.ui
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn check_private_key(&self, expected: &str) -> PathBuf {
        let host = self.config().remote_hosts.remove(0);
        assert!(host.inline_key.is_none());
        let path = host.token_file.unwrap();
        assert!(path.starts_with(&self.dir));
        assert!(agent::credential(Some(&path), None).unwrap() == expected);
        let config = std::fs::read_to_string(self.dir.join("config.toml")).unwrap();
        assert!(!config.contains(expected) && config.contains("token_file"));
        path
    }

    fn config(&self) -> Config {
        load(&self.dir).unwrap().0
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.session.cancel(&self.ui);
        self.session.sampler.take();
        std::fs::remove_dir_all(self.dir.parent().unwrap()).unwrap();
    }
}

#[test]
fn hit_testing_toolbar_cards_and_return_navigation() {
    let d = Desktop::new();
    assert!(d.ui.invoke_drag_at(165., 18.));
    assert!(!d.ui.invoke_drag_at(127., 18.));
    for (x, y) in [
        (81., 18.),
        (213., 19.),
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
    for (pad, settings) in [(false, false), (true, false), (true, true)] {
        d.ui.invoke_page(pad);
        if settings {
            d.click(247., 18.);
        }
        assert_eq!(d.ui.get_settings(), settings);
        assert!(d.ui.invoke_drag_at(176., 19.)); // The same empty strip on all three pages.
        for x in [198., 222., 247., 272., 297.] {
            assert!(!d.ui.invoke_drag_at(x, 19.));
        }
    }
    d.click(36., 18.);
    assert!(!d.ui.get_pad() && !d.ui.get_settings());
    d.click(247., 18.);
    d.click(81., 18.);
    assert!(d.ui.get_pad() && !d.ui.get_settings());
    d.click(247., 18.);
    d.click(282., 54.);
    assert!(d.ui.get_pad() && !d.ui.get_settings());
    d.click(36., 18.);
    d.click(297., 60.);
    assert_eq!(d.ui.get_drawer_key(), "cpu");
    d.click(297., 60.);
    assert_eq!(d.ui.get_drawer_key(), "");
    d.ui.invoke_activate("cpu".into());
    d.ui.invoke_activate("memory".into());
    assert_eq!(d.ui.get_drawer_key(), "memory");
    d.click(247., 19.);
    assert!(d.ui.get_settings());
    assert_eq!(d.ui.get_drawer_key(), "");
    d.click(130., 169.);
    d.click(128., 191.);
    assert_eq!(d.config().hidden, ["cpu", "gpu"]);
    d.click(282., 218.);
    assert_eq!(d.config().order[..2], ["memory", "cpu"]);
    d.click(247., 19.);
    assert_eq!(d.ui.get_cards().row_count(), 3);
}

#[test]
fn language_menu_uses_real_keys_persists_and_preserves_the_live_session() {
    let d = Desktop::new();
    let locale = d.ui.global::<I18n>();
    let cfg = d.config();
    let series = d.session.monitor.borrow().charts.clone();
    d.click(247., 19.);
    d.draw();
    d.click(163., 90.);
    d.draw();
    d.key(platform::Key::DownArrow);
    d.key(platform::Key::Return);
    assert_eq!(locale.get_language(), 1);
    assert_eq!(String::from(d.config().language), "zh-CN");
    assert!(d.ui.get_settings());
    d.key(platform::Key::Return);
    d.key(platform::Key::UpArrow);
    d.key(platform::Key::Escape);
    assert_eq!(locale.get_language(), 1);
    for (i, code) in i18n::CODES.iter().enumerate().rev() {
        d.click(162., 90.);
        d.draw();
        d.click(156., 133. + 33. * i as f32);
        assert_eq!(String::from(d.config().language), *code);
        assert_eq!(locale.get_language(), i as i32);
        assert!(d.ui.get_settings());
        assert_eq!(d.config().window_opacity, cfg.window_opacity);
        assert_eq!(d.config().refresh_seconds, cfg.refresh_seconds);
        assert_eq!(d.config().network.selected, cfg.network.selected);
        for (img, previous) in d.session.monitor.borrow().charts.iter().zip(&series) {
            assert_eq!(img, previous);
        }
    }
}

#[test]
fn changing_language_in_an_older_profile_only_changes_the_language() {
    let old = r#"
        pinned = false
        focus_minutes = 42
        auto_check_updates = false
        future_option = "Untranslated"
        [preferences]
        title = "日本語 {value}"
        [network]
        selected = "lo"
        include = ["lo"]
        custom_order = ["lo"]
        [network.aliases]
        lo = "Monitor"
        [[probes]]
        name = "CPU"
        address = "127.0.0.1:7890"
        interval_secs = 25
        future_probe_option = 3
        [[remote_hosts]]
        name = "主機"
        url = "127.0.0.1:19190"
        paused = true
        token_file = "fixture"
        future_host_option = false
        [remote_hosts.policy]
        minutes = 60
        quiet = true
        custom_hours = [22, 7]
        [remote_hosts.quota]
        gb = 120
        custom_label = "Plan A"
    "#;
    let mut cfg: Config = toml::from_str(old).unwrap();
    cfg.normalize();
    let d = Desktop::with_config(cfg);
    let read = || {
        let contents = std::fs::read_to_string(d.dir.join("config.toml")).unwrap();
        toml::from_str::<toml::Table>(&contents).unwrap()
    };
    let mut expected = read();
    assert_eq!(expected["language"].as_str(), Some("en"));
    assert_eq!(expected["future_option"].as_str(), Some("Untranslated"));
    assert_eq!(
        expected["preferences"]["title"].as_str(),
        Some("日本語 {value}")
    );
    assert_eq!(expected["network"]["custom_order"][0].as_str(), Some("lo"));
    assert_eq!(
        expected["probes"][0]["future_probe_option"].as_integer(),
        Some(3)
    );
    assert_eq!(
        expected["remote_hosts"][0]["future_host_option"].as_bool(),
        Some(false)
    );
    let host = &expected["remote_hosts"][0];
    assert_eq!(host["policy"]["minutes"].as_integer(), Some(60));
    assert_eq!(host["policy"]["custom_hours"][1].as_integer(), Some(7));
    assert_eq!(host["quota"]["gb"].as_integer(), Some(120));
    assert_eq!(host["quota"]["custom_label"].as_str(), Some("Plan A"));
    d.click(247., 19.);
    for (index, code) in i18n::CODES.iter().enumerate().rev() {
        d.ui.global::<I18n>().invoke_choose(index as i32);
        expected.insert("language".into(), toml::Value::String((*code).into()));
        assert_eq!(read(), expected);
        assert_eq!(String::from(d.config().language), *code);
        assert!(!d.dir.join("memos.json").exists());
    }
}

#[test]
fn every_locale_fits_navigation_dialog_actions_and_security_messages() {
    use slint::private_unstable_api::re_exports::{euclid, FontRequest, LogicalLength, TextWrap};

    let d = Desktop::new();
    let locale = d.ui.global::<I18n>();
    let theme = d.ui.global::<Theme>();
    let renderer = WindowAdapter::renderer(&*d.window);
    let mut failures = Vec::new();
    // (font size, available width, wrapped height or zero for one line).
    // A zero font size is a day-mode Hint with its physical pixel minimum.
    // Use the same bitmap face selection and line breaker as the window.
    let groups = [
        (0., 60., 0., "nav.monitor"),
        (0., 48., 0., "nav.memo"),
        (12., 298., 0., "monitor.empty"),
        (16., 74., 0., "nav.settings"),
        (12., 39., 0., "settings.scale"),
        (12., 50., 0., "settings.mask"),
        (12., 45., 0., "common.back"),
        (13., 75., 0., "settings.language"),
        (13., 210., 0., "settings.appearance settings.monitor settings.network settings.mini settings.startup settings.privacy settings.updates"),
        (0., 86., 0., "theme.light theme.dark theme.system"),
        (12., 64., 0., "theme.accent theme.custom"),
        (12., 87., 0., "opacity.dark opacity.light"),
        (11., 43., 0., "opacity.clear opacity.mid opacity.strong"),
        (0., 266., 0., "window.pass_restore opacity.unsupported"),
        (12., 222., 0., "theme.contrast theme.fade window.always_on_top window.snap window.hide window.pass_once"),
        (12., 127., 0., "settings.cards"),
        (12., 83., 0., "settings.preset"),
        (12., 46., 0., "common.all"),
        (12., 182., 0., "settings.ram settings.disk settings.gpu settings.network_card settings.refresh"),
        (12., 222., 0., "snapshots.last settings.alerts settings.background settings.pressure"),
        (0., 266., 56., "snapshots.help settings.high_pressure settings.high_usage"),
        (0., 266., 38., "settings.host_policy"),
        (0., 266., 53., "settings.mini_help"),
        (12., 50., 0., "settings.speed focus.title"),
        (12., 64., 0., "settings.timer metric.ram"),
        (12., 222., 0., "startup.login startup.tray startup.cpu clips.filter update.auto"),
        (0., 266., 46., "startup.no_tray"),
        (0., 266., 38., "clips.warning"),
        (11., 78., 0., "backups.confirm_clear backups.clear"),
        (12., 78., 0., "backups.replace backups.restore"),
        (12., 66., 0., "common.cancel"),
        (0., 266., 54., "backups.clear_hint backups.replace_hint backups.restore_hint"),
        (13., 102., 0., "update.check"),
        (13., 156., 0., "update.install"),
        (13., 150., 0., "about.title"),
        (0., 200., 0., "about.copyright"),
        (0., 264., 0., "about.no_warranty"),
        (0., 164., 0., "about.contents about.original"),
        (12., 242., 0., "about.built"),
        (13., 72., 0., "common.cancel common.save"),
        (12., 73., 0., "common.apply common.cancel"),
        (12., 130., 0., "about.copy_document"),
        (12., 264., 38., "about.summary"),
        (12., 245., 0., "about.repo about.issue about.license about.star about.third"),
        (0., 258., 60., "about.failed"),
        (12., 52., 0., "mini.done mini.again mini.rest"),
        (13., 77., 0., "mini.break_end mini.focus_end"),
        (12., 48., 0., "mini.reset"),
        (12., 58., 0., "mini.restart common.ok"),
        (12., 25., 0., "mini.minutes"),
        (12., 78., 0., "memo.tasks memo.notes memo.clips"),
        (12., 248., 0., "tasks.placeholder"),
        (12., 84., 0., "tasks.clear"),
        (0., 102., 0., "focus.stats"),
        (13., 133., 0., "focus.week"),
        (11., 40., 0., "time.today"),
        (13., 62., 0., "common.back_arrow notes.new"),
        (12., 80., 0., "notes.undo notes.edit notes.preview"),
        (13., 298., 0., "notes.empty"),
        (13., 48., 0., "common.copy"),
        (12., 42., 0., "common.copy"),
        (13., 71., 0., "common.cancel"),
        (12., 206., 0., "search.hint"),
        (12., 290., 0., "search.start search.empty"),
        (11., 44., 0., "search.task search.note search.clip"),
        (11., 108., 0., "clips.on_exit"),
        (11., 90., 0., "clips.pause"),
        (11., 61., 0., "clips.clear"),
        (12., 298., 0., "clips.empty clips.paused"),
        (11., 66., 0., "clips.star clips.starred"),
        (11., 94., 0., "clips.plain"),
        (11., 50., 0., "clips.task clips.note"),
        (11., 82., 0., "rank.apps rank.processes"),
        (11., 112., 0., "rank.root"),
        (11., 146., 0., "search.apps search.processes"),
        (10., 42., 0., "rank.by_app rank.by_pid"),
        (10., 35., 0., "process.confirm"),
        (11., 55., 0., "common.back_arrow"),
        (11., 61., 0., "watch.pin watch.unpin"),
        (11., 52., 0., "folder.up"),
        (11., 47., 0., "folder.root"),
        (11., 62., 0., "folder.copy"),
        (11., 46., 0., "common.open"),
        (11., 60., 0., "common.stop common.refresh"),
        (11., 42., 0., "gpu.vram"),
        (11., 82., 0., "gpu.clock"),
        (12., 70., 0., "net.live"),
        (12., 63., 0., "time.week"),
        (12., 90., 0., "time.today time.month"),
        (11., 112., 0., "traffic.rates traffic.uploads traffic.downloads"),
        (11., 78., 0., "traffic.up traffic.down"),
        (12., 274., 0., "traffic.unsupported traffic.none traffic.no_up traffic.no_down"),
        (11., 268., 0., "traffic.scope traffic.proxy"),
        (10., 148., 0., "traffic.partial"),
        (13., 66., 0., "vps.name vps.address vps.agent vps.token link.public"),
        (12., 208., 37., "vps.optional vps.hostname vps.private_route vps.keep vps.paste vps.port"),
        (13., 147., 0., "vps.latency vps.resources"),
        (13., 152., 0., "vps.new vps.edit"),
        (13., 73., 0., "vps.add"),
        (13., 77., 0., "setup.guide"),
        (13., 272., 0., "setup.latency setup.platform setup.copy"),
        (13., 129., 0., "vps.commands"),
        (13., 106., 0., "vps.remove vps.delete"),
        (16., 295., 0., "vps.first"),
        (13., 295., 0., "vps.limit vps.extra"),
        (13., 170., 0., "vps.how"),
        (13., 272., 0., "vps.recent vps.connect"),
        (11., 49., 0., "vps.disk"),
        (11., 60., 0., "vps.private vps.proxy vps.tunnel vps.public"),
        (11., 92., 33., "remote.address remote.agent remote.auth remote.failed remote.local_network \
         remote.lost remote.private remote.refresh remote.response remote.timeout remote.token \
         remote.unreachable diagnosis.connect_failed diagnosis.connect_timeout diagnosis.stale \
         diagnosis.timeout diagnosis.wait"),
        (11., 172., 0., "diagnosis.connect_timeout diagnosis.timeout diagnosis.stale"),
        (13., 70., 0., "link.timeout link.silent link.invalid link.offline"),
        (12., 62., 0., "link.timeout link.silent link.invalid link.offline"),
        (13., 56., 0., "common.previous"),
        (11., 53., 0., "vps.trends"),
        (11., 58., 0., "vps.events vps.events_link"),
        (11., 81., 0., "vps.traffic vps.hide_traffic"),
        (12., 50., 0., "link.diagnose vps.events"),
        (12., 73., 0., "vps.refresh chart.link"),
        (12., 128., 0., "vps.copy_public vps.copy_private vps.edit vps.resume vps.pause vps.confirm vps.remove"),
        (11., 45., 0., "link.private link.public"),
        (12., 92., 0., "link.agent link.latency"),
        (11., 57., 0., "link.resources"),
        (11., 46., 0., "common.collapse metric.disk"),
        (12., 64., 0., "event.recent"),
        (13., 176., 0., "quota.title"),
        (11., 60., 0., "quota.gb quota.reset"),
        (12., 90., 0., "quota.both quota.upload quota.download quota.save quota.set quota.edit"),
        (12., 83., 0., "quota.off"),
        (12., 88., 0., "agent.how"),
        (12., 175., 0., "agent.no_usage agent.totals_only"),
        (12., 274., 0., "agent.wait agent.reconnect agent.no_adapter"),
        (13., 192., 0., "policy.title"),
        (13., 286., 0., "policy.delay"),
        (13., 70., 0., "policy.log"),
        (13., 290., 0., "policy.restore policy.quiet policy.resources policy.quota"),
        (13., 258., 0., "diagnosis.address diagnosis.auth diagnosis.connect_failed \
         diagnosis.connect_timeout diagnosis.cpu diagnosis.credentials diagnosis.disk \
         diagnosis.elevated diagnosis.healthy diagnosis.hot diagnosis.load \
         diagnosis.local_network diagnosis.paused diagnosis.pressure diagnosis.private \
         diagnosis.public diagnosis.ram diagnosis.relay diagnosis.service diagnosis.silent \
         diagnosis.slow diagnosis.stale diagnosis.timeout diagnosis.unreachable \
         diagnosis.wait diagnosis.warm"),
        (12., 272., 37., "diagnosis.address_reason diagnosis.auth_reason diagnosis.both_failed \
         diagnosis.cpu_reason diagnosis.credentials_reason diagnosis.disk_free \
         diagnosis.disk_used diagnosis.elevated_reason diagnosis.healthy_agent \
         diagnosis.healthy_port diagnosis.hot_reason diagnosis.load_reason \
         diagnosis.local_reason diagnosis.no_connection diagnosis.paused_reason \
         diagnosis.pressure_reason diagnosis.private_reason diagnosis.public_reason \
         diagnosis.ram_reason diagnosis.relay_reason diagnosis.service_reason \
         diagnosis.silent_reason diagnosis.slow_reason diagnosis.stale_reason \
         diagnosis.timeout_reason diagnosis.unreachable_reason diagnosis.wait_reason \
         diagnosis.warm_reason"),
        (12., 258., 42., "diagnosis.address_next diagnosis.auth_next diagnosis.check_agent \
         diagnosis.check_host diagnosis.cpu_next diagnosis.credentials_next \
         diagnosis.disk_next diagnosis.elevated_next diagnosis.hot_next diagnosis.load_next \
         diagnosis.local_next diagnosis.paused_next diagnosis.pressure_next \
         diagnosis.private_next diagnosis.public_next diagnosis.ram_next \
         diagnosis.relay_next diagnosis.review diagnosis.service_next diagnosis.silent_next \
         diagnosis.slow_next diagnosis.stale_next diagnosis.timeout_next \
         diagnosis.unreachable_next diagnosis.wait_next diagnosis.wait_public \
         diagnosis.warm_next"),
        (13., 61., 0., "policy.button"),
        (12., 284., 53., "policy.hint setup.secret"),
        (12., 290., 40., "vps.no_reply vps.tap vps.methods host.permissions host.retry"),
        (12., 275., 43., "host.public_required host.existing_service host.enter_address host.name_length host.port_range host.token_invalid host.token_required host.token_changed host.unmask remote.need_private"),
        (11., 275., 37., "quota.help quota.invalid quota.day_range quota.direction host.permissions"),
        (12., 276., 0., "agent.no_totals agent.no_daily agent.copy_vps agent.copy_local"),
        (12., 65., 0., "repeat.once repeat.daily repeat.weekdays repeat.weekly"),
        (12., 87., 0., "reminder.today reminder.tomorrow reminder.custom"),
        (12., 150., 0., "reminder.date"),
        (12., 101., 0., "reminder.time"),
        (13., 110., 0., "reminder.remove reminder.save"),
        (12., 268., 36., "reminder.local_time reminder.invalid reminder.future reminder.gone save.retry"),
        (11., 133., 0., "reminder.later10 reminder.later60"),
        (11., 268., 54., "focus.control focus.replace focus.finished focus.explain"),
        (13., 102., 0., "focus.return"),
        (13., 158., 0., "focus.confirm focus.another focus.start"),
    ];
    for (index, code) in i18n::CODES.iter().enumerate() {
        for (size, width, height, keys) in groups {
            for key in keys.split_whitespace() {
                let mut text = locale.invoke_translate(index as i32, key.into());
                assert!(!text.is_empty(), "{key}");
                // The local traffic rows also have to fit the unsaved marker.
                if size == 12. && matches!(key, "time.today" | "time.month") {
                    text += " · ";
                    text.push_str(
                        &locale.invoke_translate(index as i32, "common.temporary".into()),
                    );
                }
                if matches!(
                    key,
                    "policy.restore" | "policy.quiet" | "policy.resources" | "policy.quota"
                ) {
                    text += "   ·   ";
                    text.push_str(&locale.invoke_translate(index as i32, "common.off".into()));
                }
                for scale in [0.85_f32, 1., 1.7, 2.] {
                    let request = FontRequest {
                        family: Some(theme.invoke_label_font(text.clone())),
                        pixel_size: Some(LogicalLength::new(if size == 0. {
                            12_f32.max(11. / scale)
                        } else {
                            size
                        })),
                        ..Default::default()
                    };
                    let limit = (height > 0.).then_some(LogicalLength::new(width));
                    let measured = renderer.text_size(
                        request,
                        &text,
                        limit,
                        euclid::Scale::new(scale),
                        if height > 0. {
                            TextWrap::WordWrap
                        } else {
                            TextWrap::NoWrap
                        },
                    );
                    if measured.width > width || height > 0. && measured.height > height {
                        failures.push(format!(
                            "{code} {key} {scale}x: {measured:?} in {width}×{height}"
                        ));
                        break;
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn validation_errors_remain_translatable_across_language_changes() {
    let d = Desktop::new();
    d.ui.invoke_open_vps();
    let invalid = || {
        d.ui.invoke_configure_host(0, "".into(), "".into(), true, "".into(), "".into(), false)
    };
    let errors = [
        invalid(),
        d.ui.invoke_save_budget("0".into(), "1".into(), 0),
        d.ui.invoke_set_reminder(0, "".into(), "".into(), 0),
    ];
    let locale = d.ui.global::<I18n>();
    for lang in (0..i18n::CODES.len()).rev() {
        locale.invoke_choose(lang as i32);
        assert_eq!(invalid(), errors[0]);
        for key in &errors {
            let message = locale.invoke_translate(lang as i32, key.clone());
            assert!(!message.is_empty());
            assert_eq!(message, tr(key));
            if lang > 0 {
                assert_ne!(message, locale.invoke_translate(0, key.clone()));
            }
        }
    }
}

#[test]
fn task_rename_survives_timer_editing_and_language_selection_until_submitted() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_add("Initial".into());
    d.advance(500);
    d.draw();
    let tasks = d.ui.get_tasks();
    d.click(86., 146.);
    d.key("Pending change");
    d.click(272., 19.);
    d.draw();
    d.click(300., 18.);
    d.key("7");
    d.click(18., 18.);
    d.ui.invoke_desktop_action("mini".into());
    d.advance(100);
    d.draw();
    d.click(247., 19.);
    d.draw();
    d.key(platform::Key::DownArrow);
    d.key(platform::Key::Return);
    d.draw();
    assert_eq!(String::from(d.config().language), "zh-CN");
    assert_eq!(load(&d.dir).unwrap().1.tasks[0].text, "Initial");
    assert!(d.ui.get_tasks() == tasks);
    d.click(92., 19.);
    d.draw();
    assert!(!d.ui.get_settings() && d.ui.get_pad());
    d.key(platform::Key::Return);
    d.advance(500);
    assert_eq!(load(&d.dir).unwrap().1.tasks[0].text, "Pending change");
    // Normal focus loss inside the task list still cancels a rename.
    d.click(86., 146.);
    d.key("Discard");
    d.click(90., 96.);
    d.key("Second item");
    d.key(platform::Key::Return);
    d.advance(500);
    let saved = load(&d.dir).unwrap().1;
    assert_eq!(saved.tasks[0].text, "Pending change");
    assert_eq!(saved.tasks[1].text, "Second item");
}

#[test]
fn reminder_draft_preserves_date_time_and_repeat_when_switching_language() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_add("Calendar".into());
    d.draw();
    d.click(223., 145.);
    d.draw();
    d.click(248., 166.);
    d.key("2040-05-23");
    d.key(platform::Key::Return);
    d.key("14:37");
    d.click(258., 269.);
    d.click(247., 19.);
    d.draw();
    d.key(platform::Key::DownArrow);
    d.key(platform::Key::Return);
    assert_eq!(String::from(d.config().language), "zh-CN");
    assert!(load(&d.dir).unwrap().1.tasks[0].remind_at.is_none());
    d.click(92., 19.);
    d.draw();
    d.click(272., 19.);
    d.draw();
    d.ui.invoke_desktop_action("mini".into());
    d.advance(200);
    d.draw();
    d.click(247., 335.);
    let draft = d.ui.invoke_reminder_draft(0, -1);
    assert_eq!(draft.date, "2040-05-23");
    assert_eq!(draft.time, "14:37");
    assert_eq!(draft.recurrence, 3);
    assert_eq!(load(&d.dir).unwrap().1.tasks[0].recurrence, 3);
}

#[test]
fn note_and_search_resume_keyboard_input_on_return_from_settings_or_mini() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_memo_tab(true);
    d.ui.invoke_open_note(-1);
    d.draw();
    d.key("Text");
    d.click(247., 19.);
    d.draw();
    d.key(platform::Key::End);
    d.key(platform::Key::Return);
    assert_eq!(String::from(d.config().language), "pt-BR");
    d.click(92., 19.);
    d.draw();
    d.key(" A");
    assert_eq!(d.ui.get_note_body(), "Text A");
    d.click(272., 19.);
    d.draw();
    d.key("Invisible");
    d.ui.invoke_desktop_action("mini".into());
    d.advance(200);
    d.draw();
    d.key(" B");
    assert_eq!(d.ui.get_note_body(), "Text A B");
    d.ui.invoke_open_search();
    d.draw();
    d.key("Text");
    d.click(247., 19.);
    d.draw();
    d.key(platform::Key::Home);
    d.key(platform::Key::Return);
    d.ui.invoke_open_search();
    d.advance(200);
    d.draw();
    d.key(" A");
    assert_eq!(d.ui.get_search_query(), "Text A");
    assert_eq!(d.ui.get_search_results().row_count(), 1);
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, "Text A B");
}

#[test]
fn translated_progress_and_editor_survive_opening_settings_and_mini() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_memo_tab(true);
    d.ui.invoke_open_note(-1);
    let draft = "日本語 {asset} · 한국어\nuntouched";
    d.ui.set_note_body(draft.into());
    d.ui.invoke_changed_text(draft.into());
    d.ui.invoke_focus_action("toggle".into());
    d.click(272., 19.);
    assert!(d.ui.get_mini() && d.ui.get_focusing());
    d.ui.invoke_desktop_action("mini".into());
    assert_eq!(d.ui.get_note_body(), draft);
    d.ui.invoke_open_settings();
    let progress = update::Status::Transfer {
        asset: "update.program",
        total: 1048576,
        percent: Some(42),
    };
    d.ui.set_updating(true);
    d.session.installing_update.set(true);
    d.session.show_update(&d.ui, progress.clone());
    let before = d.ui.get_update_status();
    for lang in 1..i18n::CODES.len() {
        d.ui.global::<I18n>().invoke_choose(lang as i32);
        assert!(d.ui.get_settings() && d.ui.get_updating());
        assert_eq!(d.ui.get_update_status(), progress.text());
        assert_ne!(d.ui.get_update_status(), before);
        assert!(d.ui.get_update_status().contains("42%"));
        assert!(d.ui.get_focusing() && d.session.focus_clock.running());
        assert_eq!(d.ui.get_note_body(), draft);
        assert!(d.ui.get_editing_note());
    }
    d.ui.set_installing(true);
    d.ui.global::<I18n>().invoke_choose(0);
    assert_eq!(String::from(d.config().language), "pt-BR");
    d.ui.set_installing(false);
    d.ui.global::<I18n>().invoke_choose(0);
    d.ui.invoke_open_settings();
    assert!(d.ui.get_pad() && d.ui.get_editing_note());
    assert_eq!(d.ui.get_note_body(), draft);
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, draft);
}

#[test]
fn about_buttons_route_to_their_own_destinations_and_recover_from_failure() {
    let d = Desktop::new();
    let actions = Rc::new(RefCell::new(Vec::new()));
    let called = actions.clone();
    let legal = d.ui.global::<Legal>();
    // Stop at the platform boundary. Tests must never launch the real browser.
    legal.on_open(move |target| called.borrow_mut().push(target));
    d.click(247., 19.);
    d.draw();
    d.click(110., 397.);
    d.draw();
    assert_eq!(
        d.ui.get_version(),
        format!("v{}", env!("CARGO_PKG_VERSION"))
    );
    for y in [219., 252., 281., 373.] {
        d.click(106., y);
    }
    assert_eq!(
        *actions.borrow(),
        [
            Destination::Slint,
            Destination::Repository,
            Destination::Issues,
            Destination::Star
        ]
    );
    assert!(!d.ui.get_updating());
    let link = env!("CARGO_PKG_REPOSITORY");
    about::opened(&d.ui, link, false);
    d.draw();
    assert_eq!(legal.get_failed_link(), link);
    d.click(58., 310.);
    assert!(legal.get_failed_link().is_empty());
    let results = legal.invoke_list("slint-build".into());
    assert_eq!(results.row_count(), 1);
    let entry = results.row_data(0).unwrap();
    assert!(legal
        .invoke_read(entry.id, 0)
        .text
        .contains("GENERAL PUBLIC LICENSE"));
    assert!(legal.invoke_read(0, 1).count > 1);
    d.click(110., 95.);
    assert!(d.ui.get_settings());
}

#[test]
fn mini_button_reuses_the_window_and_preserves_all_four_pages() {
    let d = Desktop::new();
    let pinned = d.ui.get_pinned();
    for (page, action) in ["monitor", "memo", "vps", "settings"].iter().enumerate() {
        match page {
            0 => d.ui.invoke_page(false),
            1 => d.ui.invoke_page(true),
            2 => d.ui.invoke_open_vps(),
            _ => d.ui.invoke_open_settings(),
        }
        let state = || {
            (
                d.ui.get_settings(),
                d.ui.get_pad(),
                d.ui.get_vps(),
                d.ui.get_pinned(),
            )
        };
        let before = state();
        for percent in [85, 100] {
            d.ui.invoke_change_scale(percent);
            d.advance(500);
            let size = d.ui.window().size();
            for _ in 0..25 {
                d.click(272., 19.);
                assert!(d.ui.get_mini(), "{action}");
                assert!(d.ui.window().is_visible());
                assert_eq!(d.ui.get_pinned(), pinned);
                assert_eq!(d.ui.get_frame_height(), 36.);
                assert_eq!(d.ui.window().size().width, size.width);
                d.ui.invoke_desktop_action("mini".into());
                d.advance(200);
                assert_eq!(state(), before);
                assert_eq!(d.ui.window().size(), size);
                assert!(d.ui.invoke_drag_at(170., 18.));
                assert!(!d.ui.invoke_drag_at(272., 18.));
            }
        }
    }
}

#[test]
fn reordered_card_switches_and_move_to_top_are_independent() {
    let d = Desktop::with_gpu();
    d.click(247., 19.);
    d.click(130., 169.);
    d.click(282., 272.); // Network to the top, then CPU above it.
    d.click(282., 218.);
    let order = ["cpu", "network", "memory", "storage", "gpu"];
    assert_eq!(d.config().order, order);
    d.click(242., 218.);
    assert_eq!(d.config().order, order);
    assert_eq!(d.config().hidden, ["gpu", "network"]);
    let shown = || {
        d.ui.get_cards()
            .iter()
            .filter(|card| card.shown)
            .map(|card| card.key.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(), ["cpu", "memory", "storage"]);
    d.click(262., 218.); // gap between the Network switch and arrow
    d.click(282., 191.); // first row is already at the top
    assert_eq!(d.config().order, order);
    assert_eq!(d.config().hidden, ["gpu", "network"]);
    d.click(282., 299.); // moving a hidden GPU must keep it hidden
    assert_eq!(
        d.config().order,
        ["gpu", "cpu", "network", "memory", "storage"]
    );
    assert_eq!(d.config().hidden, ["gpu", "network"]);
    assert_eq!(shown(), ["cpu", "memory", "storage"]);
    d.click(242., 245.); // Network is now the third switch
    assert_eq!(d.config().hidden, ["gpu"]);
    assert_eq!(shown(), ["cpu", "network", "memory", "storage"]);
}

#[test]
fn dashboard_card_drag_commits_only_on_drop_and_preserves_hidden_rows() {
    let d = Desktop::with_config(Config {
        order: ["memory", "gpu", "network", "storage", "cpu"]
            .map(String::from)
            .to_vec(),
        hidden: vec!["storage".into()],
        ..Config::default()
    });
    d.session.clock.stop();
    d.session.save_config(&d.ui);
    d.draw();
    let original = d.config().order;
    let visible = || {
        d.ui.get_cards()
            .iter()
            .map(|card| card.key.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(visible(), ["memory", "network", "cpu"]);
    d.press(145., 204.);
    d.move_pointer(140., 138.);
    d.move_pointer(140., 72.);
    d.draw();
    assert_eq!(d.ui.get_drag_card(), "cpu");
    assert_eq!(d.config().order, original);
    assert_eq!(visible(), ["memory", "network", "cpu"]);
    d.release(140., 72.);
    d.draw();
    assert_eq!(d.ui.get_drag_card(), "");
    assert_eq!(d.ui.get_drawer_key(), "");
    assert_eq!(visible(), ["cpu", "memory", "network"]);
    assert_eq!(
        d.config().order,
        ["cpu", "gpu", "memory", "storage", "network"]
    );
    assert_eq!(d.config().hidden, ["storage"]);
    assert_eq!(d.ui.get_frame_height(), 244.);
    d.press(150., 72.);
    d.move_pointer(150., 138.);
    d.release(150., 230.); // release carries the final position
    assert_eq!(d.config().order, original);
    d.ui.invoke_open_settings();
    assert_eq!(visible(), ["memory", "network", "storage", "cpu"]);
    d.ui.invoke_move_card("cpu".into(), "memory".into());
    assert_eq!(d.config().order, original);
}

#[test]
fn dashboard_card_drag_distinguishes_clicks_return_cancel_and_drawer_controls() {
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_animate_drawer(false);
    d.draw();
    d.press(140., 72.);
    d.move_pointer(140., 138.);
    d.move_pointer(140., 74.);
    d.release(140., 74.);
    assert_eq!(d.ui.get_drawer_key(), "");
    d.press(140., 72.);
    d.move_pointer(140., 138.);
    d.key(platform::Key::Escape);
    assert_eq!(d.ui.get_drag_card(), "");
    d.move_pointer(140., 204.);
    d.release(140., 204.);
    assert_eq!(d.session.cfg.borrow().order, CARDS);
    assert_eq!(d.ui.get_drawer_key(), "");
    // A few pixels of unintentional movement still open the drawer.
    d.press(148., 138.);
    d.move_pointer(145., 141.);
    d.release(145., 141.);
    assert_eq!(d.ui.get_drawer_key(), "memory");
    d.draw();
    let extra = d.ui.get_frame_height() - 310.;
    assert!(extra > 0.);
    d.press(272., 179.); // process grouping control, outside the header
    d.move_pointer(272., 70.);
    d.release(272., 70.);
    assert_eq!(d.session.cfg.borrow().order, CARDS);
    // Crossing the open drawer must account for its extra height.
    d.press(143., 204. + extra);
    d.move_pointer(143., 138. + extra);
    d.release(143., 138. + extra);
    d.draw();
    assert_eq!(
        d.config().order,
        ["cpu", "storage", "memory", "network", "gpu"]
    );
    assert_eq!(d.ui.get_drawer_key(), "memory");
    d.press(143., 204.);
    d.move_pointer(143., 72.);
    d.release(143., 72.);
    d.draw();
    assert_eq!(
        d.config().order,
        ["memory", "cpu", "storage", "network", "gpu"]
    );
    assert_eq!(d.ui.get_drawer_key(), "memory");
    assert_eq!(d.ui.get_frame_height(), 310. + extra);
    d.click(143., 72.);
    assert_eq!(d.ui.get_drawer_key(), "");
}

#[test]
fn dashboard_card_drag_does_not_flash_unrelated_readings() {
    let d = Desktop::new();
    d.session.clock.stop();
    d.draw();
    let levels = |cpu: i32, memory: i32| {
        for (i, level) in [cpu, memory].into_iter().enumerate() {
            d.session.monitor.borrow_mut().values[i] = CardValues {
                primary: format!("{level}%").into(),
                level,
                ..Default::default()
            };
        }
        d.session.render_cards(&d.ui);
        d.draw();
        d.advance(16);
    };
    let amber = |top: usize| {
        let (pixels, w) = d.glass_frame(1., 100);
        pixels
            .chunks_exact(w)
            .skip(top + 24)
            .take(30)
            .flat_map(|row| &row[105..185])
            .any(|p| p.red.saturating_sub(p.blue) > 80)
    };
    levels(4, 79);
    levels(5, 80);
    d.advance(500);
    d.press(140., 72.);
    d.move_pointer(140., 138.);
    d.release(140., 138.);
    d.draw();
    d.advance(16);
    assert!(!amber(42) && !amber(108), "false spike after changing rows");
    levels(55, 80);
    assert!(!amber(42) && amber(108), "CPU spike should follow CPU");
}

#[test]
fn dashboard_card_drag_keeps_process_search_and_cancels_on_navigation() {
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_animate_drawer(false);
    d.ui.invoke_activate("cpu".into());
    d.session.cancel(&d.ui);
    d.advance(200);
    d.draw();
    d.click(192., 111.);
    d.key("worker");
    assert_eq!(d.ui.get_process_query(), "worker");
    let second = 138. + d.ui.get_frame_height() - 310.;
    d.press(150., 72.);
    d.move_pointer(150., second);
    d.advance(16);
    d.key(platform::Key::Escape);
    d.release(150., second);
    assert_eq!(d.session.cfg.borrow().order, CARDS);
    assert_eq!(d.ui.get_process_query(), "worker");
    d.press(150., 72.);
    d.move_pointer(150., second);
    d.release(150., second);
    d.advance(16);
    d.draw();
    assert_eq!(d.config().order[..2], ["memory", "cpu"]);
    assert_eq!(d.ui.get_process_query(), "worker");
    d.click(192., 177.); // close the search on the moved CPU drawer
    assert_eq!(d.ui.get_process_query(), "");
    assert!(!d.session.busy.get());
    d.press(150., 138.);
    d.move_pointer(150., 72.);
    assert_eq!(d.ui.get_drag_card(), "cpu");
    d.ui.invoke_page(true);
    d.draw();
    d.release(150., 72.);
    d.ui.invoke_page(false);
    d.draw();
    assert_eq!(d.ui.get_drag_card(), "");
    assert_eq!(d.config().order[..2], ["memory", "cpu"]);
}

#[test]
fn dashboard_card_drag_works_across_gpu_and_chart_at_both_scales() {
    let d = Desktop::with_gpu();
    d.session.clock.stop();
    d.ui.set_gpu_models(model(vec!["GPU A".into(), "GPU B".into()]));
    d.ui.invoke_open_settings();
    d.ui.invoke_card_preset(true);
    d.ui.invoke_page(false);
    d.draw();
    d.press(258., 320.);
    d.move_pointer(258., 72.);
    d.release(258., 72.);
    assert_eq!(d.config().order, CARDS);
    assert_eq!(d.ui.get_gpu_index(), 0);
    d.click(258., 320.);
    assert_eq!(d.ui.get_gpu_index(), 1);
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        d.ui.invoke_change_theme(mode);
        for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
            d.glass_frame(scale, percent);
            d.press(253., 345.); // below the adapter switch
            d.move_pointer(155., 81.);
            let (frame, width) = d.glass_frame(scale, percent);
            let line = (39. * scale).floor() as usize;
            let pixel = frame[line * width + (40. * scale) as usize];
            assert!(
                pixel.blue.saturating_sub(pixel.red) > 50,
                "missing drop marker at {scale}x"
            );
            d.release(155., 81.);
            assert_eq!(
                d.config().order,
                ["gpu", "cpu", "memory", "storage", "network"]
            );
            assert_eq!(d.ui.get_drawer_key(), "");
            assert_eq!(d.ui.get_gpu_index(), 1);
            d.glass_frame(scale, percent);
            d.press(49., 138.);
            assert!(d.session.cursor.get().is_some());
            d.move_pointer(50., 72.);
            assert!(d.session.cursor.get().is_none());
            d.release(50., 72.);
            assert_eq!(
                d.config().order,
                ["cpu", "gpu", "memory", "storage", "network"]
            );
            d.press(152., 138.);
            d.move_pointer(152., 336.);
            d.release(152., 336.);
            assert_eq!(d.config().order, CARDS);
            assert_eq!(d.ui.get_drawer_key(), "");
        }
    }
}

#[test]
fn local_card_presets_resize_the_panel_and_keep_custom_order() {
    let d = Desktop::with_gpu();
    let keys = || {
        d.ui.get_cards()
            .iter()
            .map(|card| card.key.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(), ["cpu", "memory", "storage", "network"]);
    d.click(247., 19.);
    d.click(130., 169.);
    assert_eq!(d.ui.get_visible_card_count(), 4);
    assert_eq!(keys(), CARDS);
    d.click(194., 164.); // CPU + memory
    assert_eq!(d.ui.get_visible_card_count(), 2);
    assert!(d.ui.get_cpu_memory_only());
    assert_eq!(d.config().hidden, ["gpu", "network", "storage"]);
    d.click(36., 19.);
    assert_eq!(keys(), ["cpu", "memory"]);
    assert_eq!(d.ui.get_frame_height(), 178.);
    assert!(!d.session.gpu.borrow().started());

    d.click(247., 19.);
    d.click(130., 169.);
    let switch = || {
        let (frame, width) = d.glass_frame(1., 100);
        frame[299 * width + 228..299 * width + 257]
            .iter()
            .map(|p| p.blue)
            .collect::<Vec<_>>()
    };
    let off = switch();
    d.click(242., 299.);
    assert_ne!(switch(), off);
    d.click(282., 299.); // move GPU from last to first
    assert_eq!(d.ui.get_visible_card_count(), 3);
    assert!(!d.ui.get_cpu_memory_only());
    assert_eq!(d.config().order[0], "gpu");
    assert_eq!(d.config().hidden, ["network", "storage"]);
    d.click(265., 164.); // all five, preserving custom order
    assert!(d.config().hidden.is_empty());
    assert!(!d.session.gpu.borrow().started());
    d.ui.invoke_toggle_mask();
    d.click(36., 19.);
    assert_eq!(keys(), ["gpu", "cpu", "memory", "storage", "network"]);
    assert_eq!(d.ui.get_frame_height(), 376.);
    assert!(!d.session.gpu.borrow().started());
    d.ui.invoke_activate("gpu".into());
    assert_eq!(d.ui.get_drawer_key(), "");
    d.ui.invoke_desktop_action("mini".into());
    assert_eq!(d.ui.get_frame_height(), 36.);
    assert_eq!(d.config().mini_metrics, Config::default().mini_metrics);
}

#[test]
fn no_discrete_adapter_omits_gpu_everywhere_and_keeps_a_saved_opt_in() {
    let cfg = Config {
        order: ["memory", "gpu", "network", "storage", "cpu"]
            .map(String::from)
            .to_vec(),
        hidden: vec![],
        ..Config::default()
    };
    let d = Desktop::with_config(cfg);
    let keys = || {
        d.ui.get_cards()
            .iter()
            .map(|c| c.key.to_string())
            .collect::<Vec<_>>()
    };
    let four = ["memory", "network", "storage", "cpu"];
    assert_eq!(keys(), four);
    assert_eq!(d.ui.get_frame_height(), 310.);
    assert!(!d.session.gpu_visible(&d.ui));
    d.ui.invoke_activate("gpu".into());
    assert_eq!(d.ui.get_drawer_key(), "");
    d.click(247., 19.);
    d.click(130., 169.);
    assert_eq!(keys(), four);
    assert_eq!(d.ui.get_visible_card_count(), 4);
    d.ui.invoke_toggle("gpu".into());
    d.ui.invoke_move_card_to_top("gpu".into());
    d.click(242., 218.); // Network remains the second visible row.
    assert_eq!(d.config().hidden, ["network"]);
    assert_eq!(
        d.config().order,
        ["memory", "gpu", "network", "storage", "cpu"]
    );
    d.click(194., 164.);
    assert!(d.ui.get_cpu_memory_only());
    assert_eq!(d.config().hidden, ["network", "storage"]);
    d.click(36., 19.);
    assert_eq!(keys(), ["memory", "cpu"]);
    assert_eq!(d.ui.get_frame_height(), 178.);
    d.click(247., 19.);
    d.click(130., 169.);
    d.click(265., 164.);
    assert_eq!(d.ui.get_visible_card_count(), 4);
    assert!(d.config().hidden.is_empty());
    d.click(242., 305.); // The snapshot row moves up by one card slot.
    assert!(d.config().snapshots);
    d.click(36., 19.);
    d.ui.invoke_toggle_mask();
    d.ui.invoke_page(true);
    d.ui.invoke_toggle_mask();
    d.ui.invoke_page(false);
    d.advance(3000);
    assert_eq!(keys(), four);
    assert_eq!(d.ui.get_frame_height(), 310.);
    assert!(!d.session.gpu.borrow().started());
}

#[test]
fn all_cards_on_integrated_graphics_does_not_opt_in_to_a_future_gpu() {
    let d = Desktop::new();
    renderer::notes_font::register(d.ui.window());
    assert!(!d.ui.get_has_discrete_gpu());
    d.ui.invoke_open_settings();
    d.ui.invoke_card_preset(false);
    assert_eq!(d.config().hidden, ["gpu", "network", "storage"]);
    d.ui.invoke_card_preset(true);
    assert_eq!(d.config().hidden, ["gpu"]);
    assert_eq!(d.ui.get_visible_card_count(), 4);
    assert_eq!(d.ui.get_cards().row_count(), 4);
    d.click(130., 169.);
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        d.ui.invoke_change_theme(mode);
        for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
            let (frame, w) = d.glass_frame(scale, percent);
            assert_eq!(frame.len() / w, (428. * scale).round() as usize);
            if mode == ThemeMode::Light {
                assert_daylight_text(
                    &frame,
                    w,
                    scale,
                    &[("Network", 22., 126., 272.), ("snapshots", 22., 141., 305.)],
                );
            }
            for enabled in [true, false] {
                d.click(274., 305.);
                assert_eq!(d.config().snapshots, enabled);
                assert_eq!(d.config().hidden, ["gpu"]);
            }
        }
    }
    d.ui.invoke_page(false);
    d.advance(2000);
    assert!(!d.session.gpu.borrow().started());
}

#[test]
fn each_local_card_selection_uses_only_the_requested_rows() {
    let d = Desktop::with_gpu();
    d.session.clock.stop();
    d.ui.invoke_toggle_mask();
    for mask in 0usize..(1 << CARDS.len()) {
        d.ui.invoke_open_settings();
        let mut expected = Vec::new();
        for (i, key) in CARDS.iter().enumerate() {
            let show = mask & (1 << i) != 0;
            if show {
                expected.push(*key);
            }
            if d.ui.get_cards().row_data(i).unwrap().shown != show {
                d.ui.invoke_toggle((*key).into());
            }
        }
        assert_eq!(d.ui.get_visible_card_count() as usize, expected.len());
        assert_eq!(d.ui.get_cpu_memory_only(), expected == ["cpu", "memory"]);
        d.ui.invoke_page(false);
        let visible: Vec<_> = d.ui.get_cards().iter().map(|c| c.key.to_string()).collect();
        assert_eq!(visible, expected);
        // The empty selection retains one row for the settings hint.
        assert_eq!(
            d.ui.get_frame_height(),
            46. + 66. * visible.len().max(1) as f32
        );
        d.draw();
    }
    assert!(!d.session.gpu.borrow().started());
}

#[test]
fn discrete_card_renders_without_a_chart_and_masks_the_model() {
    let d = Desktop::new();
    renderer::notes_font::register(d.ui.window());
    d.session.clock.stop();
    d.ui.set_gpu_models(model(vec![
        "AMD Test Adapter X".into(),
        "NVIDIA Second Device".into(),
    ]));
    let second = d.ui.get_gpu_models().row_data(1).unwrap();
    assert_eq!(second.brand, "NVIDIA");
    assert_eq!(second.model, "Second Device");
    d.ui.invoke_open_settings();
    d.ui.invoke_card_preset(true);
    d.ui.invoke_page(false);
    assert_eq!(d.ui.get_charts().row_count(), config::METRIC_COUNT);
    let model_pixels = || {
        let (frame, w) = d.glass_frame(1., 100);
        frame
            .chunks_exact(w)
            .skip(307)
            .take(58)
            .flat_map(|row| row[105..290].iter().map(|p| p.red))
            .collect::<Vec<_>>()
    };
    let first = model_pixels();
    d.click(258., 320.);
    assert_eq!(d.ui.get_gpu_index(), 1);
    assert_eq!(d.ui.get_drawer_key(), "");
    assert_ne!(first, model_pixels());
    d.ui.invoke_toggle_mask();
    let hidden = model_pixels();
    d.ui.set_gpu_models(model(vec!["A".into(), "B".into()]));
    assert_eq!(hidden, model_pixels());
    d.ui.invoke_toggle_mask();
    assert_ne!(hidden, model_pixels());
    d.ui.invoke_change_theme(ThemeMode::Light);
    d.ui.set_gpu_models(model(vec![
        "Test Adapter A".into(),
        "NVIDIA Test Adapter B Laptop GPU".into(),
    ]));
    for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
        let (frame, w) = d.glass_frame(scale, percent);
        assert_daylight_text(
            &frame,
            w,
            scale,
            &[("GPU", 105., 138., 321.), ("model", 105., 227., 345.)],
        );
    }
}

#[test]
fn gpu_drawer_tracks_one_adapter_and_forgets_private_rows() {
    let d = Desktop::new();
    renderer::notes_font::register(d.ui.window());
    d.session.clock.stop();
    d.ui.set_gpu_models(model(vec![
        "NVIDIA GeForce RTX 5060 Laptop GPU".into(),
        "NVIDIA Second Device".into(),
    ]));
    d.ui.invoke_activate("gpu".into());
    assert_eq!(d.ui.get_drawer_key(), "");
    d.ui.invoke_open_settings();
    d.ui.invoke_card_preset(true);
    d.ui.invoke_page(false);
    let reading = GraphicsReading {
        issue: "".into(),
        usage: 35,
        memory: "2.3 / 8.0 GiB".into(),
        temperature: "56°C".into(),
        power: "28 W".into(),
        clock: "1800 MHz".into(),
        live: true,
    };
    let processes = || {
        model(
            (0..7)
                .map(|i| GpuProcess {
                    name: format!("Viewer {i}").into(),
                    pid: format!("{}", 1000 + i).into(),
                    memory: "105.3 MiB".into(),
                })
                .collect(),
        )
    };
    d.ui.set_gpu_reading(reading.clone());
    d.draw();
    d.click(155., 345.);
    assert_eq!(d.ui.get_drawer_key(), "gpu");
    assert_eq!(d.ui.get_frame_height(), 484.);
    assert_eq!(d.ui.get_gpu_reading(), reading);
    d.ui.set_gpu_processes(processes());
    d.ui.set_gpu_status("".into());
    assert_eq!(d.ui.get_frame_height(), 572.);
    assert!(!d.session.busy.get());
    d.draw();
    d.click(258., 320.);
    assert_eq!(d.ui.get_gpu_index(), 1);
    assert_eq!(d.ui.get_drawer_key(), "gpu");
    assert!(!d.ui.get_gpu_reading().live);
    assert_eq!(d.ui.get_gpu_processes().row_count(), 0);
    d.ui.set_gpu_reading(reading.clone());
    d.ui.set_gpu_processes(processes());
    d.ui.invoke_toggle_mask();
    assert_eq!(d.ui.get_drawer_key(), "");
    assert_eq!(d.ui.get_gpu_processes().row_count(), 0);
    assert!(!d.ui.get_gpu_reading().live);
    d.ui.invoke_activate("gpu".into());
    d.ui.invoke_next_gpu();
    assert_eq!(d.ui.get_gpu_index(), 1);
    assert_eq!(d.ui.get_drawer_key(), "");
    d.ui.invoke_toggle_mask();
    d.ui.set_gpu_reading(reading);
    d.ui.invoke_activate("gpu".into());
    d.ui.set_gpu_processes(processes());
    d.ui.invoke_activate("network".into());
    assert_eq!(d.ui.get_drawer_key(), "network");
    assert_eq!(d.ui.get_gpu_processes().row_count(), 0);
    d.ui.invoke_activate("gpu".into());
    d.ui.set_gpu_processes(processes());
    d.ui.invoke_desktop_action("lock".into());
    assert_eq!(d.ui.get_gpu_processes().row_count(), 0);
    assert!(!d.ui.get_gpu_reading().live);
    d.ui.invoke_desktop_action("unlock".into());
    d.ui.invoke_activate("gpu".into());
    assert_eq!(d.ui.get_frame_height(), 376.);
    assert!(!std::fs::read_to_string(d.dir.join("config.toml"))
        .unwrap()
        .contains("Viewer"));
}

#[test]
fn gpu_metrics_and_processes_are_legible_in_both_layouts() {
    let d = Desktop::new();
    renderer::notes_font::register(d.ui.window());
    d.session.clock.stop();
    d.ui.set_gpu_models(model(vec!["NVIDIA GeForce RTX 5060 Laptop GPU".into()]));
    d.ui.invoke_open_settings();
    d.ui.invoke_card_preset(true);
    d.ui.invoke_page(false);
    d.ui.set_gpu_reading(GraphicsReading {
        issue: "".into(),
        usage: 100,
        memory: "2.3 / 8.0 GiB".into(),
        temperature: "56°C".into(),
        power: "28 W".into(),
        clock: "1800 MHz".into(),
        live: true,
    });
    d.draw();
    d.click(260., 320.);
    assert_eq!(d.ui.get_drawer_key(), "gpu");
    d.ui.set_gpu_processes(model(vec![GpuProcess {
        name: "Browser".into(),
        pid: "11023".into(),
        memory: "324.0 MiB".into(),
    }]));
    d.ui.set_gpu_status("".into());
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        d.ui.invoke_change_theme(mode);
        for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
            let (frame, w) = d.glass_frame(scale, percent);
            assert_eq!(w, (320. * scale).round() as usize);
            assert_eq!(frame.len() / w, (484. * scale).round() as usize);
            // The source bitmap doubles at 2x. Its logical radius must
            // still be 18px, with no painted arc in the neighbouring rows.
            let pos = |v: f32| (v * scale).round() as usize;
            let arc_pixels = |top: f32, bottom: f32| {
                frame
                    .chunks_exact(w)
                    .take(pos(bottom))
                    .skip(pos(top))
                    .flat_map(|row| &row[pos(48.)..pos(66.)])
                    .filter(|p| i16::from(p.green) - i16::from(p.red) > 52)
                    .count()
            };
            assert!(arc_pixels(315., 322.) >= 6, "missing top arc at {scale}x");
            assert_eq!(arc_pixels(295., 311.), 0, "oversized arc at {scale}x");
            assert_eq!(arc_pixels(361., 375.), 0, "arc in drawer at {scale}x");
            if mode == ThemeMode::Light {
                assert_daylight_text(
                    &frame,
                    w,
                    scale,
                    &[
                        ("gpu usage", 41., 73., 336.),
                        ("gpu temperature", 139., 181., 321.),
                        ("gpu power", 188., 238., 321.),
                        ("gpu memory", 136., 282., 345.),
                        ("gpu model", 22., 200., 380.),
                        ("gpu clock", 214., 298., 403.),
                        ("gpu process", 21., 135., 454.),
                        ("gpu PID", 151., 214., 454.),
                        ("gpu process memory", 216., 299., 454.),
                    ],
                );
            }
        }
    }
}

#[test]
fn theme_follows_desktop_until_manually_overridden_and_remembers_opacities() {
    let d = Desktop::new();
    let t = d.ui.global::<Theme>();
    let legacy: Config = toml::from_str("window_opacity = 0.74").unwrap();
    assert_eq!(legacy.theme, ThemeMode::Dark);
    assert_eq!(legacy.opacity(false), 0.74);
    assert_eq!(legacy.opacity(true), 0.96);
    assert!(!legacy.high_contrast && !legacy.auto_fade);
    assert_eq!(legacy.accent, Accent::Blue);
    d.ui.invoke_system_theme(true);
    assert!(!t.get_light());
    d.ui.invoke_opacity_change(0.74);
    d.click(198., 19.);
    assert!(t.get_light() && d.config().theme == ThemeMode::Light);
    assert_eq!(t.get_panel_opacity(), 0.96);
    assert!(d.ui.get_pinned());
    d.ui.invoke_opacity_change(0.89);
    d.ui.invoke_change_theme(ThemeMode::System);
    d.ui.invoke_system_theme(false);
    assert!(!t.get_light());
    assert_eq!(t.get_panel_opacity(), 0.74);
    d.ui.invoke_system_theme(true);
    assert!(t.get_light());
    assert_eq!(t.get_panel_opacity(), 0.89);
    let cfg = d.config();
    assert_eq!(cfg.theme, ThemeMode::System);
    assert_eq!((cfg.window_opacity, cfg.light_window_opacity), (0.74, 0.89));
    d.click(198., 19.);
    d.ui.invoke_system_theme(false);
    d.ui.invoke_system_theme(true);
    assert!(!t.get_light() && d.config().theme == ThemeMode::Dark);
    d.ui.invoke_open_settings();
    d.click(120., 131.);
    d.click(246., 139.);
    assert!(d.ui.get_settings() && t.get_light());
    assert_eq!(d.config().theme, ThemeMode::System);
    let cpu = t.get_cpu();
    for (x, tint) in [
        (204., Accent::Violet),
        (238., Accent::Teal),
        (272., Accent::Orange),
        (170., Accent::Blue),
    ] {
        d.click(x, 170.);
        assert_eq!(d.config().accent, tint);
        assert_eq!(t.get_cpu(), cpu);
        assert_eq!(t.get_accent(), t.invoke_swatch(tint));
    }
    let muted = t.get_muted();
    d.click(274., 241.);
    assert!(d.config().high_contrast && t.get_high_contrast());
    assert!(t.get_muted().red() < muted.red());
    d.click(274., 268.);
    assert!(d.config().auto_fade);
}

#[test]
fn custom_tint_preserves_user_rgb_and_adapts_for_contrast() {
    use crate::appearance::{hex, readable_tint};
    use crate::renderer::luminance;
    for bad in [
        "",
        "xy3456",
        "000",
        "0xAABBCC",
        "#AABBCC00",
        "+FFFFF",
        "绿绿",
    ] {
        assert!(hex(bad).is_none());
        assert_eq!(readable_tint(bad, true, false).alpha(), 0);
    }
    assert_eq!(hex("  12abCe ").as_deref(), Some("#12ABCE"));
    for shade in ["000000", "#FFFFFF", "FF0000", "00FF00", "0000FF", "909090"] {
        for high in [false, true] {
            let day = readable_tint(shade, true, high);
            let night = readable_tint(shade, false, high);
            assert_eq!((day.alpha(), night.alpha()), (255, 255));
            assert!(luminance(day) <= if high { 0.055 } else { 0.11 });
            assert!(luminance(night) >= if high { 0.64 } else { 0.42 });
        }
    }

    let d = Desktop::new();
    d.ui.invoke_open_settings();
    d.click(120., 131.);
    d.draw();
    d.click(114., 170.);
    d.key("ZZZ");
    d.key(platform::Key::Return);
    assert_eq!(d.config().accent, Accent::Blue);
    d.key(platform::Key::Escape);
    d.click(114., 170.);
    d.key("#E7409d");
    d.key(platform::Key::Return);
    assert_eq!(d.config().accent, Accent::Custom);
    assert_eq!(d.config().custom_accent, "#E7409D");
    let theme = d.ui.global::<Theme>();
    let night = theme.get_accent();
    d.click(198., 19.);
    assert!(luminance(theme.get_accent()) < luminance(night));
    d.click(170., 170.);
    assert_eq!(d.config().accent, Accent::Blue);
    assert_eq!(d.config().custom_accent, "#E7409D");
}

#[test]
fn leaving_window_does_not_dim_an_editor_alert_or_saved_preference() {
    let d = Desktop::new();
    d.session.clock.stop();
    let t = d.ui.global::<Theme>();
    d.ui.set_pointer_away(false);
    d.ui.invoke_toggle_fade();
    d.advance(1);
    d.ui.set_pointer_away(true);
    d.advance(1);
    d.advance(400);
    assert!(!t.get_faded());
    d.ui.set_pointer_away(false);
    d.advance(300);
    assert!(!t.get_faded());
    d.ui.set_pointer_away(true);
    d.advance(1);
    d.advance(510);
    assert!(t.get_faded());
    assert!((t.get_surface_opacity() - 0.75).abs() < 1e-5);
    assert_eq!(d.config().window_opacity, 0.90);
    d.ui.set_alert_pulse(true);
    d.advance(1);
    assert!(!t.get_faded());
    d.ui.set_alert_pulse(false);
    d.ui.invoke_page(true);
    d.ui.invoke_memo_tab(true);
    d.ui.invoke_open_note(-1);
    d.ui.set_note_body("unsaved".into());
    d.ui.invoke_changed_text("unsaved".into());
    d.ui.invoke_change_theme(ThemeMode::Light);
    d.advance(1);
    d.advance(610);
    assert!(!t.get_faded() && d.ui.get_editing_note());
    assert_eq!(d.ui.get_note_body(), "unsaved");
    assert_eq!(d.ui.get_note_count(), 1);
    d.ui.invoke_open_settings();
    d.advance(610);
    assert!(!t.get_faded());
    d.ui.invoke_page(false);
    d.ui.invoke_desktop_action("mini".into());
    d.advance(1);
    d.advance(510);
    assert!(d.ui.get_mini() && t.get_faded());
    assert!((t.get_surface_opacity() - 0.81).abs() < 1e-5);
    d.ui.set_pointer_away(false);
    d.advance(1);
    assert_eq!(t.get_surface_opacity(), 0.96);
    d.ui.invoke_toggle_fade();
    d.ui.set_pointer_away(true);
    d.advance(610);
    assert!(!t.get_faded());
}

#[test]
fn language_switch_preserves_cpu_reading_and_missing_sample_state() {
    use collectors::summary::Summary;
    let d = Desktop::new();
    let session = &d.session;
    session.clock.stop();
    session.monitor.replace(Monitor::new(&d.ui));
    let cfg = Config::default();
    let start = Instant::now();
    for (index, (cpu, label, level)) in [
        (None, "--", 0),
        (Some(47.6), "47.6%", 48),
        (None, "--", 0),
        (Some(3.2), "3.2%", 3),
    ]
    .into_iter()
    .enumerate()
    {
        {
            let mut monitor = session.monitor.borrow_mut();
            monitor.record(
                &cfg.network,
                start + Duration::from_secs(index as u64),
                Summary {
                    cpu,
                    ..Default::default()
                },
                1,
            );
            monitor.render(&d.ui, &cfg);
        }
        session.render_cards(&d.ui);
        let reading = d.ui.get_values().row_data(0).unwrap();
        assert_eq!(reading.primary, label);
        assert_eq!(reading.level, level);
        let peak = session.monitor.borrow().peak(false);
        d.ui.global::<I18n>().invoke_choose((index + 1) as i32);
        assert_eq!(d.ui.get_values().row_data(0).unwrap(), reading);
        assert_eq!(session.monitor.borrow().peak(false), peak);
    }
}

#[test]
fn live_theme_recolours_all_four_cached_charts_without_resampling() {
    use collectors::{memory::Memory, network::Rate, storage::Capacity, summary::Summary};
    let d = Desktop::new();
    let s = &d.session;
    s.clock.stop();
    let at = Instant::now();
    let cfg = Config::default();
    let mut m = Monitor::new(&d.ui);
    for n in 0..3 {
        m.record(
            &cfg.network,
            at + Duration::from_secs(n),
            Summary {
                cpu: Some(40. + 5. * n as f64),
                memory: Some(Memory {
                    used: 60,
                    total: 100,
                    swap_total: None,
                    swap_used: 0,
                    psi: None,
                    pressure: Default::default(),
                }),
                storage: Some(Capacity {
                    available: 100.,
                    used_percent: 31.,
                    free_percent: 69.,
                }),
                network: vec![Rate {
                    name: "eth0".into(),
                    up: 2000.,
                    down: 500.,
                    ..Default::default()
                }],
                ..Summary::default()
            },
            1,
        );
    }
    m.render(&d.ui, &cfg);
    s.monitor.replace(m);
    d.ui.set_drawer_key("memory".into());
    s.render_cards(&d.ui);
    let pixels = || {
        d.ui.get_charts()
            .iter()
            .map(|image| image.to_rgba8_premultiplied().unwrap().as_bytes().to_vec())
            .collect::<Vec<_>>()
    };
    let dark = pixels();
    let peak = d.ui.get_peak_label();
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        d.ui.invoke_change_theme(mode);
        let t = d.ui.global::<Theme>();
        for (i, colour) in [t.get_cpu(), t.get_memory(), t.get_storage(), t.get_upload()]
            .into_iter()
            .enumerate()
        {
            assert_eq!(d.ui.get_readings().row_data(i).unwrap().accent, colour);
            assert_eq!(pixels()[i] == dark[i], mode == ThemeMode::Dark, "plot {i}");
        }
        assert_eq!(d.ui.get_drawer_key(), "memory");
        assert_eq!(
            s.monitor.borrow().age(at + Duration::from_secs(5)),
            Some(Duration::from_secs(3))
        );
        assert_eq!(d.ui.get_peak_label(), peak);
        assert!(!s.busy.get());
    }
    // A disconnected host keeps the last values; repainting must not invent a new point.
    let mut frozen = s.monitor.replace(Monitor::new(&d.ui));
    frozen.pause();
    d.ui.invoke_page(true);
    d.ui.invoke_change_theme(ThemeMode::Light);
    assert_eq!(pixels(), dark);
    frozen.render(&d.ui, &cfg);
    assert_ne!(
        frozen.cards[1].accent,
        d.ui.get_readings().row_data(1).unwrap().accent
    );
}

#[test]
fn day_and_night_toolbar_icons_and_reused_frames_match_at_each_scale() {
    use RepaintBufferType::{NewBuffer, ReusedBuffer};
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_pointer_away(false);
    for scale in [0.85, 1., 1.7, 2.] {
        d.ui.window()
            .dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: scale,
            });
        let size = window_geometry::frame_pixels(310., scale);
        d.window.set_size(size);
        let w = size.width as usize;
        let mut pixels = vec![slint::Rgb8Pixel::default(); w * size.height as usize];
        let paint = |mode, dst: &mut [slint::Rgb8Pixel]| {
            d.ui.window().request_redraw();
            d.window.draw_if_needed(|r| {
                r.set_repaint_buffer_type(mode);
                r.render(dst, w);
            });
        };
        paint(NewBuffer, &mut pixels);
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            paint(ReusedBuffer, &mut pixels);
            d.ui.invoke_change_theme(mode);
            paint(ReusedBuffer, &mut pixels);
            let mut reference = vec![slint::Rgb8Pixel::default(); pixels.len()];
            paint(NewBuffer, &mut reference);
            assert!(pixels == reference, "stale pixels in {mode:?} at {scale}x");
            let p = |n: f32| (n * scale).round() as usize;
            let mut ink = 0;
            for y in p(11.)..p(27.) {
                for x in p(189.)..p(206.) {
                    let pixel = pixels[y * w + x];
                    if if mode == ThemeMode::Light {
                        pixel.r < 134
                    } else {
                        pixel.r > 120
                    } {
                        ink += 1;
                    }
                }
            }
            assert!(
                ink as f32 >= 13. * scale * scale,
                "missing switch {mode:?} at {scale}x ({ink} pixels)"
            );
        }
    }
}

// Premultiplied channels give the result on black. Measure text only, away
// from icons and dividers, and require multiple strokes at 4.5:1.
fn assert_daylight_text(
    frame: &[PremultipliedRgbaColor],
    width: usize,
    scale: f32,
    labels: &[(&str, f32, f32, f32)],
) {
    let pos = |n: f32| (n * scale).round() as usize;
    for &(label, left, right, center) in labels {
        let mut bright = 0_f32;
        let mut samples = Vec::new();
        for y in pos(center - 9.)..pos(center + 9.) {
            for x in pos(left)..pos(right) {
                let p = frame[y * width + x];
                let v =
                    renderer::luminance(slint::Color::from_rgb_u8(p.red, p.green, p.blue)) + 0.05;
                bright = bright.max(v);
                samples.push(v);
            }
        }
        let ink = samples.into_iter().filter(|v| *v * 4.5 <= bright).count();
        assert!(
            ink as f32 >= 12. * scale * scale,
            "{label} at {scale}x ({ink} pixels)"
        );
    }
}

#[test]
fn daylight_glass_tracks_the_slider_on_collapsed_metrics_only() {
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_supports_alpha(true);
    d.ui.invoke_change_theme(ThemeMode::Light);
    d.session.values.set_row_data(
        3,
        CardValues {
            primary: "↑ 16.3 KB/s".into(),
            secondary: "↓ 8.7 KB/s".into(),
            ..Default::default()
        },
    );
    for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
        for (opacity, expected) in [(0.50, 204), (0.80, 245), (1., 255)] {
            d.ui.invoke_opacity_change(opacity);
            let (frame, w) = d.glass_frame(scale, percent);
            let pos = |n: f32| (n * scale).round() as usize;
            let alpha = |x, y| frame[pos(y) * w + pos(x)].alpha;
            assert!(alpha(170., 8.).abs_diff((opacity * 255.).round() as u8) <= 2);
            // Read the clear strip between the plot and text on each card.
            for y in [72., 138., 204., 270.] {
                let a = alpha(100., y);
                assert!(a.abs_diff(expected) <= 3, "{a} at {y}, {opacity}, {scale}x");
            }
            if opacity == 0.50 {
                for x in [75., 235.] {
                    assert!(
                        alpha(x, 19.).abs_diff(227) <= 3,
                        "toolbar at x={x} {scale}x, alpha {}",
                        alpha(x, 19.)
                    );
                }
                assert_daylight_text(
                    &frame,
                    w,
                    scale,
                    &[
                        ("CPU", 105., 138., 57.),
                        ("upload", 106., 197., 279.),
                        ("download", 206., 298., 279.),
                    ],
                );
            }
        }
    }

    d.ui.invoke_opacity_change(0.50);
    let card_alpha = || {
        let (frame, w) = d.glass_frame(1., 100);
        frame[72 * w + 100].alpha
    };
    d.ui.set_drawer_key("cpu".into());
    assert!(card_alpha().abs_diff(242) <= 3);
    d.ui.set_drawer_key("".into());
    d.ui.invoke_toggle_contrast();
    assert_eq!(card_alpha(), 255);
    d.ui.invoke_toggle_contrast();
    d.ui.set_supports_alpha(false);
    assert_eq!(card_alpha(), 255);
    d.ui.set_supports_alpha(true);
    d.ui.invoke_change_theme(ThemeMode::Dark);
    d.ui.invoke_opacity_change(0.50);
    assert!(card_alpha().abs_diff(184) <= 3);
}

#[test]
fn daylight_settings_stay_legible_over_a_dark_desktop_at_both_sizes() {
    let d = Desktop::new();
    // Desktop::new skips the production entry point. Dynamic CJK labels
    // must use the shipped Reading and Notes faces, not a host fallback.
    renderer::notes_font::register(d.ui.window());
    d.session.clock.stop();
    d.ui.set_supports_alpha(true);
    d.ui.invoke_change_theme(ThemeMode::Light);
    d.ui.invoke_change_accent(Accent::Violet);
    d.ui.invoke_opacity_change(0.80);
    d.ui.invoke_open_settings();
    d.ui.set_autostart(true);
    d.ui.set_update_status("You're up to date".into());
    d.draw();
    for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
        let (frame, w) = d.glass_frame(scale, percent);
        assert_daylight_text(
            &frame,
            w,
            scale,
            &[
                ("login", 185., 270., 283.),
                ("privacy", 185., 270., 321.),
                ("version", 185., 270., 359.),
            ],
        );
    }
    d.click(120., 359.);
    d.advance(300);
    for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
        let (frame, w) = d.glass_frame(scale, percent);
        let pos = |n: f32| (n * scale).round() as usize;
        let alpha = |x, y| frame[pos(y) * w + pos(x)].alpha;
        // A genuine 80% glass gap remains between the controls. Protect the
        // actual reading surfaces from unrelated text behind the window.
        assert!(alpha(170., 8.).abs_diff(204) <= 2);
        for (x, y) in [
            (58., 18.),
            (224., 19.),
            (54., 57.),
            (173., 191.),
            (157., 345.),
        ] {
            assert!(
                alpha(x, y) >= 248,
                "background bleeding through at {x},{y} at {scale}x"
            );
        }
        assert_daylight_text(
            &frame,
            w,
            scale,
            &[
                ("scale", 66., 117., 54.),
                ("compact", 131., 171., 54.),
                ("standard", 178., 219., 54.),
                ("version", 185., 270., 95.),
                ("update", 22., 110., 205.),
                ("check", 26., 93., 347.),
            ],
        );
    }
}

#[test]
fn opening_cpu_drawer_allows_a_full_interval_after_the_baseline() {
    let d = Desktop::new();
    let ticks = Rc::new(Cell::new(0));
    let observed = ticks.clone();
    d.session
        .clock
        .start(TimerMode::Repeated, Duration::from_secs(1), move || {
            observed.set(observed.get() + 1);
        });
    d.advance(950);
    d.ui.invoke_activate("cpu".into());
    d.advance(100);
    assert_eq!(ticks.get(), 0);
    d.advance(901);
    assert_eq!(ticks.get(), 1);
}

#[test]
fn opening_cpu_near_a_three_second_tick_keeps_the_summary_baseline() {
    let d = Desktop::new();
    d.ui.invoke_frequency(3);
    let at = collectors::summary::now();
    d.ui.invoke_page(true);
    let s = &d.session;
    s.refresh_at(&d.ui, Refresh::Timer, at + Duration::from_secs(3));
    d.ui.invoke_page(false);
    let opened = at + Duration::from_millis(5500);
    d.ui.set_drawer_key("cpu".into());
    s.refresh_at(&d.ui, Refresh::OpenCpu, opened);
    assert!(s.busy.get());
    assert_eq!(s.monitor.borrow().age(opened), Some(Duration::ZERO));
    d.ui.invoke_activate("cpu".into());
    s.refresh_at(&d.ui, Refresh::Timer, opened + Duration::from_secs(3));
    let m = s.monitor.borrow();
    assert!(m.latest.network.iter().any(|rate| !rate.baseline));
}

#[test]
fn settings_callbacks_preview_and_persist_including_hidden_interfaces() {
    let d = Desktop::new();
    assert!(d.ui.get_pinned() && d.config().always_on_top);
    assert_eq!(d.ui.global::<Theme>().get_panel_opacity(), 0.90);
    assert_eq!(d.session.clock.interval(), Duration::from_secs(1));
    d.click(222., 19.);
    assert!(!d.config().always_on_top);
    d.ui.invoke_open_settings();
    d.click(130., 131.);
    d.click(284., 295.);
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
    assert_eq!(d.config().hidden, ["gpu", "storage"]);
    assert_eq!(d.ui.get_cards().row_count(), 4);
    #[cfg(windows)]
    let interface = d
        .session
        .monitor
        .borrow()
        .latest
        .network
        .iter()
        .find(|r| d.config().network.visible(&r.name))
        .unwrap()
        .name
        .clone();
    #[cfg(windows)]
    let loopback = interface.as_str();
    #[cfg(unix)]
    let loopback = if cfg!(target_os = "macos") {
        "lo0"
    } else {
        "lo"
    };
    d.ui.invoke_select_interface(loopback.into());
    assert_eq!(d.config().network.selected.as_deref(), Some(loopback));
    assert!(d.config().network.visible(loopback));
    d.ui.invoke_open_settings();
    let network = d.ui.get_readings().row_data(3).unwrap();
    assert_eq!(network.title, "NETWORK");
    assert_eq!(network.badge, loopback);
    if cfg!(target_os = "macos") {
        assert!(d.ui.get_readings().row_data(0).unwrap().badge.is_empty());
    }
    d.ui.invoke_activate("network".into());
    let offset = d.ui.get_detail_values().row_count() - 3;
    assert_eq!(d.ui.get_detail_values().row_data(offset).unwrap(), loopback);
    assert_eq!(
        d.ui.get_detail_labels().row_data(offset + 2).unwrap(),
        "Total received"
    );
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
    assert!(d.session.clock.running()); // Local history continues without rendering charts.
    for title in ["first", "中文", "last"] {
        d.ui.invoke_add(title.into());
    }
    d.ui.invoke_task_action(1, "star".into());
    assert_eq!(d.ui.get_tasks().row_data(0).unwrap().title, "中文");
    d.ui.invoke_task_action(1, "done".into());
    assert_eq!(d.ui.get_tasks().row_data(2).unwrap().title, "中文");
    d.advance(399);
    assert!(!d.dir.join("memos.json").exists());
    d.advance(2);
    let saved = load(&d.dir).unwrap().1;
    assert!(saved.tasks[1].done && saved.tasks[1].starred);
    d.click(70., 142.);
    d.key("cancelled");
    d.key(platform::Key::Escape);
    assert_eq!(d.session.memo.borrow().tasks[0].text, "first");
    d.click(70., 142.);
    d.key("改名");
    d.key(platform::Key::Return);
    assert_eq!(d.ui.get_tasks().row_data(0).unwrap().title, "改名");
    d.ui.invoke_task_action(2, "delete".into());
    d.ui.invoke_clear_done();
    d.ui.invoke_close_app();
    let restored = load(&d.dir).unwrap().1;
    assert_eq!(restored.tasks.len(), 1);
    assert_eq!(restored.tasks[0].text, "改名");
    let mut files: Vec<_> = std::fs::read_dir(&d.dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            "config.toml",
            "disk-history.json",
            "memo-history-0.json",
            "memo-history-1.json",
            "memos.json",
            "traffic.json"
        ]
    );
}

#[test]
fn quit_commits_the_latest_traffic_before_the_session_drops() {
    let d = Desktop::new();
    let t = memo::now() / 1000;
    let sample = collectors::network::Rate {
        name: "enFixture".into(),
        sent: 4321,
        ..Default::default()
    };
    d.session
        .sampler
        .borrow_mut()
        .traffic
        .as_mut()
        .unwrap()
        .update(t, &[sample]);
    d.ui.invoke_desktop_action("quit".into());
    assert!(!d.session.clock.running());
    assert!(d.session.sampler.borrow().traffic.is_none());
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(d.dir.join("traffic.json")).unwrap()).unwrap();
    assert_eq!(saved["last"]["enFixture"][1]["up"], 4321);
}

#[test]
fn notes_tab_hit_targets_drafts_feedback_and_navigation_flush() {
    let d = Desktop::new();
    d.click(81., 18.);
    d.click(160., 54.);
    assert!(d.ui.get_notes_tab() && !d.ui.get_editing_note());
    d.click(155., 260.);
    assert!(!d.ui.get_editing_note());
    d.click(280., 94.);
    assert!(d.ui.get_editing_note());
    assert!(d.ui.get_note_status().is_empty());
    d.click(54., 134.);
    d.key("   ");
    d.click(40., 89.);
    assert!(!d.ui.get_editing_note());
    assert_eq!(d.ui.get_note_count(), 0);
    assert!(!d.dir.join("memos.json").exists());

    d.click(280., 94.);
    d.click(40., 133.);
    d.key("标题");
    d.key(platform::Key::Return);
    d.key("正文");
    assert_eq!(d.ui.get_note_body(), "标题\n正文");
    assert_eq!(d.ui.get_note_status(), "Saving…");
    d.advance(399);
    assert!(!d.dir.join("memos.json").exists());
    d.advance(2);
    assert!(d.ui.get_note_status().starts_with("Saved "));
    d.click(40., 89.);
    assert_eq!(d.ui.get_notes().row_data(0).unwrap().preview, "正文");

    d.click(262., 143.);
    assert!(d.ui.get_notes().row_data(0).unwrap().pinned && !d.ui.get_editing_note());
    d.click(232., 143.);
    assert_eq!(d.ui.get_copy_status(), "Can't copy");
    assert!(!d.ui.get_editing_note());
    d.advance(1500);
    assert!(d.ui.get_copy_status().is_empty());
    d.click(55., 140.);
    assert!(d.ui.get_editing_note() && d.ui.get_note_pinned());
    assert!(d.ui.get_note_status().starts_with("Updated "));
    d.ui.invoke_changed_text("切页前修改".into());
    d.click(47., 54.);
    assert!(!d.ui.get_notes_tab() && !d.ui.get_editing_note());
    let saved = load(&d.dir).unwrap().1;
    assert_eq!(saved.notes[0].content, "切页前修改");
    assert!(saved.notes[0].pinned);
    d.click(164., 54.);
    d.click(58., 138.);
    d.click(295., 89.);
    assert!(!d.ui.get_editing_note() && d.ui.get_notes().row_count() == 0);
    assert!(load(&d.dir).unwrap().1.notes.is_empty());
}

#[test]
fn pinned_note_actions_apply_to_the_displayed_card_and_failed_saves_can_retry() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_memo_tab(true);
    for title in ["earlier", "later"] {
        d.ui.invoke_open_note(-1);
        d.ui.invoke_changed_text(title.into());
        d.ui.invoke_memo_tab(true);
    }
    assert_eq!(d.ui.get_notes().row_data(0).unwrap().title, "later");
    d.click(262., 219.); // Pin the second displayed card.
    assert_eq!(d.ui.get_notes().row_data(0).unwrap().title, "earlier");
    d.click(289., 144.);
    assert!(!d.ui.get_editing_note());
    assert_eq!(d.ui.get_notes().row_data(0).unwrap().title, "later");

    d.click(52., 143.);
    d.ui.invoke_changed_text("retry".into());
    let path = d.dir.join("memos.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap(); // rename cannot replace a directory
    d.click(40., 89.);
    assert!(d.ui.get_editing_note());
    assert_eq!(d.ui.get_note_status(), "Save failed");
    std::fs::remove_dir(&path).unwrap();
    d.click(40., 89.);
    assert!(!d.ui.get_editing_note());
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, "retry");
}

#[test]
fn note_back_and_window_close_flush_last_keystroke() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_memo_tab(true);
    d.ui.invoke_open_note(-1);
    d.ui.invoke_changed_text("before back".into());
    d.ui.invoke_memo_tab(true);
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, "before back");
    d.ui.invoke_open_note(0);
    d.ui.invoke_changed_text("before close".into());
    d.ui.invoke_close_app();
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, "before close");
}

#[test]
#[cfg(unix)]
fn local_network_period_rows_switch_independent_top_fives_and_collapse() {
    let d = Desktop::new();
    // Use a real on-disk ledger but keep the rankings deterministic even
    // on a machine with no physical network interface.
    let path = d.dir.join("traffic.json");
    let mut sampler = d.session.sampler.borrow_mut();
    sampler.traffic.take();
    let mut data: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut entries = serde_json::Map::new();
    for i in 1..=7 {
        entries.insert(
            format!("Editor {i}"),
            serde_json::json!({
                "today": { "up": i*1000, "down": (8-i)*2000 },
                "month": { "up": (8-i)*1000000, "down": i*2000000 },
            }),
        );
    }
    data["apps"] = serde_json::json!({"started": memo::now()/1000, "by_name": entries});
    config::atomic_write(&path, &serde_json::to_vec(&data).unwrap()).unwrap();
    sampler.track(Some(path));
    drop(sampler);
    d.session.monitor.borrow_mut().latest.traffic = None;
    d.click(120., 270.);
    d.draw();
    let closed = d.ui.get_frame_height();
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::Closed);
    assert_eq!(d.ui.get_app_traffic().today_up, "—");
    d.click(40., 334.);
    d.draw();
    let daily = d.ui.get_app_traffic();
    assert_eq!(daily.period, TrafficPeriod::Today);
    assert_eq!(d.ui.get_frame_height(), 626.);
    assert_eq!(
        (daily.uploads.row_count(), daily.downloads.row_count()),
        (5, 5)
    );
    assert_eq!(daily.uploads.row_data(0).unwrap().label, "Editor 7");
    assert_eq!(daily.uploads.row_data(0).unwrap().value, "7 KB");
    assert_eq!(daily.downloads.row_data(0).unwrap().label, "Editor 1");
    assert_eq!(daily.downloads.row_data(0).unwrap().value, "14 KB");
    assert_eq!(d.ui.get_detail_pids().row_count(), 0);
    d.session.render_cards(&d.ui);
    assert!(d.ui.get_app_traffic() == daily);
    d.ui.invoke_toggle_mask();
    let masked = d.ui.get_app_traffic();
    assert!(masked.uploads == daily.uploads && masked.downloads == daily.downloads);
    assert_eq!(masked.uploads.row_data(0).unwrap().label, "App 01");
    assert!(masked.downloads.iter().all(|r| !r.label.contains("Editor")));
    d.ui.invoke_toggle_mask();
    assert_eq!(
        d.ui.get_app_traffic().uploads.row_data(0).unwrap().label,
        "Editor 7"
    );
    d.click(284., 356.);
    let monthly = d.ui.get_app_traffic();
    assert_eq!(monthly.period, TrafficPeriod::Month);
    assert_eq!(monthly.uploads.row_data(0).unwrap().label, "Editor 1");
    assert_eq!(monthly.downloads.row_data(0).unwrap().label, "Editor 7");
    assert_eq!(monthly.downloads.row_data(4).unwrap().value, "6.0 MB");
    d.click(169., 356.);
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::Closed);
    assert_eq!(d.ui.get_frame_height(), closed);
    d.click(250., 334.);
    d.click(120., 72.);
    assert_eq!(d.ui.get_app_traffic().uploads.row_count(), 0);
    assert_eq!(d.ui.get_drawer_key(), "cpu");
    d.click(80., 18.);
    d.click(35., 18.);
    d.ui.invoke_activate("network".into());
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::Closed);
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
            assert_eq!(
                height(),
                310 + 30 + 19 * count + if key == "memory" { 18 } else { 0 }
            );
        }
        d.ui.invoke_activate(key.into());
        d.advance(1);
        d.advance(60);
        assert!((311..if key == "memory" { 548 } else { 530 }).contains(&height()));
        d.advance(100);
        assert_eq!(height(), 310);
    }
}

#[test]
fn drawer_transition_is_paced_can_reverse_and_goes_idle() {
    let d = Desktop::new();
    d.session.clock.stop();
    d.session.update_rows(vec![DetailRow::default(); 10]);
    let height = || d.ui.get_frame_height();
    d.ui.set_drawer_key("memory".into());
    let mut last = height();
    let mut changes = 0;
    for _ in 0..170 {
        d.advance(1);
        let next = height();
        assert!(next >= last);
        changes += usize::from(next != last);
        last = next;
    }
    assert_eq!(last, 548.);
    assert!((6..=10).contains(&changes), "draws: {changes}");
    assert!(!d.ui.window().has_active_animations());
    d.ui.set_drawer_key("".into());
    d.advance(1);
    d.advance(49);
    let middle = height();
    assert!((311.0..548.0).contains(&middle));
    d.ui.set_drawer_key("memory".into());
    d.advance(1);
    assert_eq!(height(), middle);
    d.advance(160);
    d.advance(1);
    assert_eq!(height(), 548.);
    assert!(!d.ui.window().has_active_animations());
}

#[test]
fn native_drawer_resize_uses_only_the_target_height() {
    let d = Desktop::new();
    d.ui.set_animate_drawer(false);
    d.ui.invoke_activate("cpu".into());
    d.session.cancel(&d.ui);
    d.session.update_rows(vec![DetailRow::default(); 10]);
    d.advance(1);
    d.advance(1); // Dispatch the queued frame-height change.
    let h = if d.ui.get_battery().is_empty() {
        530
    } else {
        552
    };
    assert_eq!(d.ui.window().size().height, h);
    // Both laptop and desktop geometries are exercised on every runner.
    d.ui.set_battery("30%  ·  充电中".into());
    d.ui.set_battery_health("健康 95%".into());
    d.advance(2);
    d.draw();
    assert_eq!(d.ui.get_frame_height(), 552.);
    d.ui.set_battery(Default::default());
    d.advance(2);
    assert_eq!(d.ui.get_frame_height(), 530.);
    d.ui.invoke_activate("cpu".into());
    d.advance(1);
    d.advance(1); // Dispatch the queued frame-height change.
    assert_eq!(d.ui.window().size().height, 310);
}

#[test]
fn display_presets_scale_the_shared_layout_once_and_persist() {
    let d = Desktop::new();
    let old: Config = toml::from_str("refresh_seconds = 2").unwrap();
    assert_eq!(old.ui_scale_percent, 100);
    let mut invalid: Config = toml::from_str("ui_scale_percent = -1").unwrap();
    invalid.normalize();
    assert_eq!(invalid.ui_scale_percent, 100);

    d.ui.invoke_open_settings();
    d.click(151., 54.); // compact preset in the fixed settings header
    assert_eq!(d.config().ui_scale_percent, 85);
    assert_eq!(d.ui.window().size(), slint::PhysicalSize::new(272, 364));
    for (base, width, height) in [(2., 544, 728), (1., 272, 364), (2., 544, 728)] {
        window_geometry::apply_scale(&d.ui, base);
        assert_eq!(
            d.ui.window().size(),
            slint::PhysicalSize::new(width, height)
        );
    }
    d.click(200., 54.);
    assert_eq!(d.config().ui_scale_percent, 100);
    assert_eq!(d.ui.window().size(), slint::PhysicalSize::new(640, 856));
}

#[test]
fn storage_refresh_discards_cache_and_collapse_cancels_work() {
    let d = Desktop::new();
    d.session.browser.borrow_mut().current.rows = Some(vec![DetailRow {
        label: "/cached".into(),
        value: "1 GiB".into(),
    }]);
    d.ui.invoke_activate("storage".into());
    assert_eq!(d.ui.get_detail_labels().row_data(0).unwrap(), "/cached");
    d.advance(200);
    d.click(275., 246.);
    assert!(d.session.browser.borrow().current.rows.is_none());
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
    assert_eq!(d.ui.get_charts().row_data(2).unwrap().size().width, 80);
    d.ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2. });
    d.session.refresh(&d.ui, Refresh::View);
    for i in [1, 2] {
        assert_eq!(d.ui.get_charts().row_data(i).unwrap().size().width, 160);
    }
    let disk = images()[2];
    assert!(disk.is_some());
    d.session.refresh(&d.ui, Refresh::View);
    assert_eq!(images()[2], disk);
    let snapshot = images();
    d.ui.invoke_open_settings();
    d.session.refresh(&d.ui, Refresh::View);
    assert_eq!(images(), snapshot);
    d.ui.invoke_page(true);
    d.session.refresh(&d.ui, Refresh::View);
    assert_eq!(images(), snapshot);
}

#[test]
fn local_sampling_continues_on_every_page_without_rendering_or_restarting_the_clock() {
    let d = Desktop::new();
    d.ui.invoke_toggle_alerts();
    let at = collectors::summary::now();
    let s = &d.session;
    let original = s.monitor.borrow().charts.clone();
    let mut seconds = 0;
    for page in ["notes", "settings", "vps", "mini"] {
        match page {
            "notes" => d.ui.invoke_page(true),
            "settings" => d.ui.invoke_open_settings(),
            "vps" => d.ui.invoke_open_vps(),
            _ => d.ui.invoke_desktop_action("mini".into()),
        }
        assert_eq!(s.clock.interval(), Duration::from_secs(1));
        for _ in 0..6 {
            seconds += 1;
            let now = at + Duration::from_secs(seconds);
            s.refresh_at(&d.ui, Refresh::Timer, now);
            let m = s.monitor.borrow();
            assert_eq!(m.age(now), Some(Duration::ZERO), "{page}");
            assert!(m.latest.memory.is_some());
            assert!(m.latest.network.iter().any(|r| !r.baseline), "{page}");
            assert!(!s.busy.get());
            for (chart, old) in m.charts.iter().zip(&original) {
                if old.size().width > 0 {
                    assert_eq!(chart, old, "offscreen chart changed on {page}");
                }
            }
        }
    }
    d.ui.invoke_desktop_action("mini".into());
    d.ui.invoke_page(false);
    assert_eq!(d.ui.get_charts().row_data(1).unwrap().size().width, 80);
    assert!(!s.view_paused.get());
    // Repeated navigation within the same sample slot must not measure a
    // few milliseconds of CPU/network activity or replace the latest sample.
    let next = at + Duration::from_secs(seconds + 1);
    s.refresh_at(&d.ui, Refresh::Timer, next);
    s.refresh_at(&d.ui, Refresh::View, next + Duration::from_millis(800));
    assert_eq!(
        s.monitor.borrow().age(next + Duration::from_secs(1)),
        Some(Duration::from_secs(1))
    );
}

#[test]
fn hidden_window_slows_the_clock_and_resumes_using_the_previous_period() {
    let d = Desktop::new();
    d.ui.invoke_toggle_alerts();
    d.ui.invoke_frequency(2);
    let s = &d.session;
    d.ui.invoke_activate("memory".into());
    d.ui.invoke_desktop_action("toggle".into());
    assert!(!d.ui.window().is_visible() && !s.busy.get());
    assert_eq!(s.clock.interval(), Duration::from_secs(5));
    let at = collectors::summary::now();
    for i in [5, 10] {
        let now = at + Duration::from_secs(i);
        s.refresh_at(&d.ui, Refresh::Timer, now);
        assert!(!s.busy.get() && s.view_paused.get());
        let m = s.monitor.borrow();
        assert_eq!(m.age(now), Some(Duration::ZERO));
        assert!(m.latest.network.iter().any(|r| !r.baseline));
    }
    // Waking four seconds into a five-second tray interval is on time.
    d.ui.show().unwrap();
    s.refresh_at(&d.ui, Refresh::View, at + Duration::from_secs(14));
    assert_eq!(s.clock.interval(), Duration::from_secs(2));
    assert!(!s.view_paused.get() && s.busy.get());
    assert!(s
        .monitor
        .borrow()
        .latest
        .network
        .iter()
        .any(|r| !r.baseline));
    d.ui.invoke_activate("memory".into());
    // Missing many actual ticks must still invalidate both rate baselines.
    s.refresh_at(&d.ui, Refresh::Timer, at + Duration::from_secs(40));
    let m = s.monitor.borrow();
    assert!(m.latest.cpu.is_none());
    assert!(m.latest.network.iter().all(|r| r.baseline));
}

#[test]
fn offscreen_history_draws_real_samples_across_tray_periods_and_breaks_after_sleep() {
    use collectors::{memory::Memory, network::Rate, summary::Summary};
    let d = Desktop::new();
    let cfg = Config::default();
    let at = Instant::now();
    let mut monitor = Monitor::new(&d.ui);
    let sample = || Summary {
        cpu: Some(50.),
        memory: Some(Memory {
            used: 50,
            total: 100,
            swap_total: None,
            swap_used: 0,
            psi: None,
            pressure: Default::default(),
        }),
        network: vec![Rate {
            name: "eth0".into(),
            up: 2000.,
            down: 500.,
            ..Default::default()
        }],
        ..Summary::default()
    };
    for (sec, interval) in [
        (0, 1),
        (1, 1),
        (6, 5),
        (11, 5),
        (15, 5),
        (16, 1),
        (35, 1),
        (36, 1),
    ] {
        monitor.record(
            &cfg.network,
            at + Duration::from_secs(sec),
            sample(),
            interval,
        );
    }
    assert!(monitor.charts.iter().all(|image| image.size().width == 0));
    for scale in [1, 2] {
        d.ui.window()
            .dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: scale as f32,
            });
        monitor.render(&d.ui, &cfg);
        for i in [0, 1, 3] {
            let image = monitor.charts[i].to_rgba8_premultiplied().unwrap();
            let has_ink = |x: usize| {
                image
                    .as_slice()
                    .chunks_exact(80 * scale)
                    .any(|row| row[x * scale].a > 0)
            };
            assert!((5..35).all(has_ink), "tray gap in chart {i}");
            assert!((42..69).all(|x| !has_ink(x)), "sleep joined in chart {i}");
            assert!(has_ink(75));
        }
    }
}

#[test]
fn grouping_autostart_repository_and_update_state() {
    let d = Desktop::new();
    assert!(d.ui.get_grouped());
    d.click(145., 72.);
    d.click(277., 113.);
    assert!(!d.ui.get_grouped() && !d.config().group_processes_by_app);
    d.click(231., 113.);
    assert!(d.config().group_processes_by_app);
    d.ui.invoke_open_settings();
    let file = &d.session.autostart_file;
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
    assert!(!d.config().auto_download_updates);
    d.ui.invoke_toggle_auto_download();
    assert!(d.config().auto_download_updates);
    d.ui.invoke_toggle_auto_download();
    d.session
        .update_tx
        .send((
            "owner/repo".into(),
            Ok(UpdateReply::Checked(Some(update::Available {
                tag: "v2.0.0".into(),
                asset: "pulse_pad",
            }))),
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
            Ok(UpdateReply::Checked(Some(update::Available {
                tag: "v9.0.0".into(),
                asset: "pulse_pad",
            }))),
        ))
        .unwrap();
    d.ui.invoke_update_ready();
    assert!(!d.ui.get_update_available());
}

#[test]
fn mini_preferences_and_clipboard_actions_are_shared_and_ephemeral() {
    let d = Desktop::new();
    assert_eq!(d.ui.get_github_repo(), "1137725141/pulse_pad");
    assert!(d.ui.get_alerts_enabled());
    d.ui.invoke_toggle_tray();
    d.ui.invoke_toggle_alerts();
    assert!(d.config().close_to_tray);
    assert!(!d.config().alerts_enabled);
    d.ui.invoke_activate("cpu".into());
    d.ui.invoke_desktop_action("mini".into());
    assert!(d.ui.get_mini());
    assert_eq!(d.ui.get_frame_height(), 36.);
    assert_eq!(d.ui.get_drawer_key(), "");
    assert!(d.ui.invoke_drag_at(160., 18.));
    d.ui.invoke_desktop_action("mini".into());
    d.advance(200);
    assert!(!d.ui.get_mini());
    assert_eq!(d.ui.get_frame_height(), 310.);
    d.session
        .clipboard
        .borrow_mut()
        .record("synthetic clipboard entry");
    d.session.publish_clipboard(&d.ui);
    d.ui.invoke_page(true);
    d.click(260., 54.);
    assert!(d.ui.get_clipboard_tab());
    assert_eq!(d.ui.get_clips().row_count(), 1);
    d.ui.invoke_clipboard_action(0, "task".into());
    d.ui.invoke_clipboard_action(0, "note".into());
    d.advance(401);
    let saved = std::fs::read_to_string(d.dir.join("memos.json")).unwrap();
    let memo: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(memo["tasks"][0]["text"], "synthetic clipboard entry");
    assert_eq!(memo["notes"][0]["content"], "synthetic clipboard entry");
    assert!(memo.get("clipboard").is_none());
    d.click(160., 54.);
    assert!(d.ui.get_notes_tab() && !d.ui.get_clipboard_tab());
    d.click(50., 54.);
    assert!(!d.ui.get_notes_tab() && !d.ui.get_clipboard_tab());
    d.ui.invoke_clipboard_action(-1, "clear".into());
    assert_eq!(d.ui.get_clips().row_count(), 0);
}

#[test]
fn simultaneous_readings_repaint_only_the_changed_bands() {
    use RepaintBufferType::{NewBuffer, ReusedBuffer};
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_supports_alpha(true);
    d.ui.set_animate_drawer(false);
    for (scale, percent) in [(1., 100), (0.85, 85), (2., 100), (1.7, 85)] {
        d.ui.window()
            .dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: scale,
            });
        d.ui.set_ui_scale_percent(percent);
        let size = window_geometry::frame_pixels(310., scale);
        d.window.set_size(size);
        let mut pixels =
            vec![PremultipliedRgbaColor::default(); (size.width * size.height) as usize];
        let paint = |kind, dst: &mut [PremultipliedRgbaColor]| {
            d.ui.window().request_redraw();
            let mut area = 0u32;
            d.window.draw_if_needed(|r| {
                r.set_repaint_buffer_type(kind);
                area = r
                    .render(dst, size.width as usize)
                    .iter()
                    .map(|(_, s)| s.width * s.height)
                    .sum();
            });
            area
        };
        let update = |i: usize, n: u8| {
            let scale = renderer::raster_scale(scale) as u32;
            let h = if i == 0 { 16 } else { 42 };
            let mut chart = slint::SharedPixelBuffer::new(80 * scale, h * scale);
            chart
                .make_mut_slice()
                .fill(slint::Rgb8Pixel::new(n, 128, 210));
            let mut monitor = d.session.monitor.borrow_mut();
            monitor.charts[i] = slint::Image::from_rgb8(chart);
            let (primary, secondary) = match i {
                0 => (format!("{n}.1%"), format!("{n}%")),
                1 => (format!("{n}.1 / 64.0 GiB"), String::new()),
                _ => (format!("↑ {n} KB/s"), format!("↓ {n}.0 MB/s")),
            };
            monitor.values[i] = CardValues {
                level: 8,
                primary: primary.into(),
                secondary: secondary.into(),
            };
        };
        for (n, light) in [(8, false), (10, true)] {
            d.ui.invoke_change_theme(if light {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            });
            for i in [0, 1, 3] {
                update(i, n);
            }
            d.session.render_cards(&d.ui);
            d.advance(1);
            paint(NewBuffer, &mut pixels);
            paint(ReusedBuffer, &mut pixels);
            assert_eq!(paint(ReusedBuffer, &mut pixels), 0);
            for i in [0, 1, 3] {
                update(i, n + 1);
            }
            d.session.render_cards(&d.ui);
            d.advance(1);
            let area = paint(ReusedBuffer, &mut pixels);
            // Three 60px cards change, but only their readings and traces
            // should need paint. The storage card and glass gaps stay intact.
            assert!(
                area > 0 && area * 3 < size.width * size.height,
                "unexpected damage {area} at {scale}x"
            );
            assert_eq!(paint(ReusedBuffer, &mut pixels), 0, "idle at {scale}x");
            let mut reference = vec![PremultipliedRgbaColor::default(); pixels.len()];
            paint(NewBuffer, &mut reference);
            assert_eq!(
                pixels
                    .iter()
                    .zip(reference)
                    .position(|(a, b)| (a.red, a.green, a.blue, a.alpha)
                        != (b.red, b.green, b.blue, b.alpha)),
                None,
                "{scale}x"
            );
        }
    }
}

#[test]
fn reused_drawer_frames_match_full_redraw_at_both_display_scales() {
    use RepaintBufferType::{NewBuffer, ReusedBuffer};
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_animate_drawer(false);
    d.ui.set_drawer_key("cpu".into());
    d.ui.set_grouped(false);
    d.session.identities.replace(
        (0..10)
            .map(|i| desktop_state::ProcessIdentity {
                pid: i32::MAX - i,
                born: 1,
            })
            .collect(),
    );
    d.session.publish_pids(&d.ui);
    let rows = |value: &str| {
        d.session.update_rows(
            (0..10)
                .map(|i| DetailRow {
                    label: format!("Process {i}").into(),
                    value: if i == 2 { value } else { "0.2%" }.into(),
                })
                .collect(),
        );
    };
    for scale in [1., 2., 1.7, 0.85] {
        rows("100.0%");
        d.ui.window()
            .dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: scale,
            });
        let size = window_geometry::frame_pixels(d.ui.get_frame_height(), scale);
        d.window.set_size(size);
        let mut pixels = vec![slint::Rgb8Pixel::default(); (size.width * size.height) as usize];
        let paint = |mode, dst: &mut [slint::Rgb8Pixel]| {
            let mut dirty = None;
            d.ui.window().request_redraw();
            d.window.draw_if_needed(|r| {
                r.set_repaint_buffer_type(mode);
                dirty = Some(r.render(dst, size.width as usize).bounding_box_size());
            });
            dirty.unwrap()
        };
        // The first buffer after a resize has age zero. Slint also rebuilds
        // its item cache once when switching to the retained buffer.
        paint(NewBuffer, &mut pixels);
        paint(ReusedBuffer, &mut pixels);
        d.session.publish_pids(&d.ui);
        rows("100.0%");
        assert_eq!(
            paint(ReusedBuffer, &mut pixels).width,
            0,
            "idle at {scale}x"
        );
        rows("3%");
        let dirty = paint(ReusedBuffer, &mut pixels);
        assert!(
            dirty.width > 0 && dirty.height < size.height,
            "{scale}x: {dirty:?}"
        );
        // Even with a process drawer open, the two Network rates change
        // nearly every second. They must not invalidate the entire window.
        d.session.values.set_row_data(
            3,
            CardValues {
                level: 0,
                primary: format!("↑ {scale} MB/s").into(),
                secondary: "↓ 52 KB/s".into(),
            },
        );
        let rates = paint(ReusedBuffer, &mut pixels);
        assert!(
            rates.width > 0 && rates.height <= (32. * scale).ceil() as u32,
            "rates at {scale}x: {rates:?}"
        );
        let mut plot = slint::SharedPixelBuffer::new(80, 42);
        plot.make_mut_slice()
            .fill(slint::Rgb8Pixel::new(0, (scale * 100.) as u8, 150));
        d.session
            .charts
            .set_row_data(3, slint::Image::from_rgb8(plot));
        let graph = paint(ReusedBuffer, &mut pixels);
        assert!(
            graph.width > 0 && graph.height <= (44. * scale).ceil() as u32,
            "chart at {scale}x: {graph:?}"
        );
        let mut reference = vec![slint::Rgb8Pixel::default(); pixels.len()];
        paint(NewBuffer, &mut reference);
        let mismatch = pixels.iter().zip(&reference).position(|(a, b)| a != b);
        assert_eq!(mismatch, None, "stale pixel at {scale}x");
    }
}

#[test]
fn process_confirmation_hits_the_row_and_resets_on_view_changes() {
    let d = Desktop::new();
    d.ui.invoke_activate("cpu".into());
    d.ui.invoke_grouping(false);
    d.session
        .identities
        .replace(vec![desktop_state::ProcessIdentity {
            pid: i32::MAX,
            born: 1,
        }]);
    d.session.publish_pids(&d.ui);
    let actions = d.ui.get_detail_pids();
    assert_eq!(actions.row_data(0), Some(i32::MAX));
    d.ui.invoke_toggle_mask();
    assert_eq!(actions.row_count(), 0);
    d.ui.invoke_toggle_mask();
    assert_eq!(actions.row_data(0), Some(i32::MAX));
    d.ui.set_detail_status("".into());
    d.session.update_rows(vec![DetailRow {
        label: "synthetic process".into(),
        value: "1.0%".into(),
    }]);
    d.advance(0); // Dispatch the height change before advancing the animation clock.
    d.advance(200);
    let offset = if d.ui.get_battery().is_empty() {
        0.
    } else {
        22.
    };
    d.click(280., 136. + offset);
    assert_eq!(d.ui.get_confirm_pid(), i32::MAX);
    d.advance(3001);
    assert_eq!(d.ui.get_confirm_pid(), 0);
    d.ui.invoke_terminate(0);
    d.ui.invoke_terminate(0);
    assert_eq!(d.ui.get_confirm_pid(), 0);
    assert_eq!(d.ui.get_feedback(), tr("process.changed"));
    d.ui.invoke_terminate(0);
    d.ui.invoke_grouping(true);
    assert_eq!(d.ui.get_confirm_pid(), 0);
    d.ui.invoke_terminate(0);
    assert_eq!(d.ui.get_confirm_pid(), 0);
    d.ui.invoke_activate("cpu".into());
    assert_eq!(d.ui.get_detail_pids().row_count(), 0);
}

#[test]
fn mini_shows_local_used_gib_and_preserves_temperature_alerts() {
    use collectors::{memory::Memory, summary::Summary};

    let d = Desktop::new();
    d.ui.invoke_desktop_action("mini".into());
    d.session.cfg.borrow_mut().hidden = vec!["cpu".into(), "memory".into()];
    let sample = Summary {
        cpu: Some(8.0),
        temperature: Some(92.),
        memory: Some(Memory {
            used: 13 << 29,
            total: 16 << 30,
            swap_total: None,
            swap_used: 0,
            psi: None,
            pressure: Default::default(),
        }),
        ..Summary::default()
    };
    let now = collectors::summary::now();
    let cfg = d.session.cfg.borrow();
    let mut monitor = d.session.monitor.borrow_mut();
    monitor.record(&cfg.network, now, sample, 1);
    monitor.render_mini(&d.ui);
    assert_eq!(d.ui.get_mini_cpu(), "8.0");
    assert_eq!(d.ui.get_mini_memory(), "6.5");
    assert_eq!(monitor.latest.temperature, Some(92.));
    assert_eq!(monitor.latest.memory.unwrap().percent(), 40.625);
    monitor.record(&cfg.network, now, Summary::default(), 1);
    monitor.render_mini(&d.ui);
    assert!(d.ui.get_mini_cpu().is_empty() && d.ui.get_mini_memory().is_empty());
}

#[test]
fn mini_focus_controls_are_outside_the_drag_region() {
    let d = Desktop::new();
    assert_eq!(d.ui.get_hosts().row_count(), 0);
    d.ui.invoke_desktop_action("mini".into());
    d.advance(100);
    assert!(d.ui.invoke_drag_at(213., 18.));
    for x in [214., 230., 252., 300., 313.] {
        assert!(!d.ui.invoke_drag_at(x, 18.));
    }
    assert_eq!(d.ui.get_focus_label(), "25:00");
    assert!(!d.ui.get_focus_paused() && !d.session.focus_clock.running());
    d.click(300., 18.);
    assert!(!d.ui.invoke_drag_at(20., 18.));
    d.click(124., 18.);
    d.click(285., 18.);
    assert_eq!(d.config().focus_minutes, 45);
    d.click(230., 18.);
    assert!(d.ui.get_focusing() && d.session.focus_clock.running());
    d.click(300., 18.);
    d.click(55., 18.);
    d.click(19., 18.); // Cancelling a draft must not reset or stop a countdown.
    assert!(d.ui.get_focusing() && d.session.focus_clock.running());
    d.click(252., 18.);
    assert!(d.ui.get_focus_paused() && !d.session.focus_clock.running());
    d.click(300., 18.);
    d.click(230., 18.);
    assert_eq!(d.ui.get_focus_label(), "45:00");
    assert_eq!(d.ui.get_focus_remaining(), 1.);
    assert!(!d.ui.get_focus_paused() && !d.session.focus_clock.running());
    d.click(300., 18.);
    d.key("3");
    d.key("7");
    d.key(slint::platform::Key::Return);
    assert_eq!(d.config().focus_minutes, 37);
    assert_eq!(d.ui.get_focus_label(), "37:00");
}

#[test]
fn vps_form_keeps_unsaved_fields_private_through_language_changes_and_mini() {
    let d = Desktop::new();
    let fixture = format!("fixture-{}", std::process::id());
    d.click(137., 19.);
    d.click(264., 55.);
    d.click(223., 94.);
    d.click(137., 141.);
    d.key("Example {value}");
    d.click(137., 180.);
    d.key("127.0.0.1:1");
    d.click(137., 225.);
    d.key(fixture.as_str());
    d.click(272., 19.);
    d.draw();
    assert!(d.ui.get_mini() && d.ui.get_vps_setup());
    d.key("invisible");
    d.ui.invoke_desktop_action("mini".into());
    d.advance(200);
    d.draw();
    d.click(247., 19.);
    d.draw();
    for index in 1..i18n::CODES.len() {
        d.ui.global::<I18n>().invoke_choose(index as i32);
        assert!(d.ui.get_vps_setup());
        assert!(d.config().remote_hosts.is_empty());
        let config = std::fs::read_to_string(d.dir.join("config.toml")).unwrap();
        assert!(!config.contains(&fixture) && !config.contains("Example {value}"));
    }
    d.click(137., 19.);
    d.draw();
    d.click(276., 55.);
    assert!(!d.ui.get_vps_setup());
    let config = d.config();
    assert_eq!(config.remote_hosts.len(), 1);
    assert_eq!(config.remote_hosts[0].name, "Example {value}");
    assert_eq!(config.remote_hosts[0].url, "http://127.0.0.1:1");
    d.check_private_key(&fixture);
}

#[test]
fn vps_editor_manages_three_hosts_and_preserves_the_local_monitor() {
    let d = Desktop::new();
    d.click(125., 18.);
    assert!(d.ui.get_vps());
    assert_eq!(d.ui.get_hosts().row_count(), 0);
    let save = |i, port, remove| {
        d.ui.invoke_configure_host(
            i,
            "demo".into(),
            format!("127.0.0.1:{port}").into(),
            false,
            "".into(),
            "".into(),
            remove,
        )
    };
    assert_eq!(save(0, 1, false), "");
    assert_ne!(save(0, 1, false), "");
    assert_eq!(save(0, 2, false), "");
    assert_eq!(save(0, 3, false), "");
    assert_ne!(save(0, 4, false), "");
    assert_eq!(d.config().remote_hosts.len(), 3);
    assert_eq!(save(2, 4, false), "");
    assert_eq!(d.ui.get_hosts().row_data(1).unwrap().name, "demo");
    assert!(d.config().remote_hosts[1].url.ends_with(":4"));
    d.ui.invoke_select_host(2);
    assert_eq!(d.ui.get_active_host(), 0); // TCP-only hosts cannot open a process view.
    d.click(282., 93.);
    assert_eq!(d.ui.get_host_menu(), 1);
    d.click(224., 297.);
    assert_eq!(d.config().remote_hosts.len(), 3);
    d.click(224., 297.);
    assert_eq!(d.config().remote_hosts.len(), 2);
    assert_eq!(d.ui.get_hosts().row_count(), 2);
    d.click(36., 18.);
    assert!(!d.ui.get_vps());
    assert_eq!(d.ui.get_frame_height(), 310.);
    assert_ne!(save(1, 1, true), "");
}

#[test]
fn vps_routes_only_remote_data_and_never_publishes_process_actions() {
    let d = Desktop::with_gpu();
    d.ui.invoke_open_settings();
    d.ui.invoke_card_preset(true);
    d.ui.invoke_open_vps();
    let key = format!("fixture-{}", std::process::id());
    d.session.clipboard.borrow_mut().record(&key);
    assert_eq!(
        d.ui.invoke_configure_host(
            0,
            "fixture".into(),
            "127.0.0.1:1".into(),
            true,
            key.into(),
            "".into(),
            false
        ),
        ""
    );
    assert!(d.session.clipboard.borrow().0.is_empty());
    d.advance(50);
    assert_eq!(d.ui.get_hosts().row_count(), 1);
    d.click(121., 110.);
    assert_eq!(d.ui.get_active_host(), 1);
    assert_eq!(d.ui.get_frame_height(), 370.);
    assert!(d.ui.get_cards().iter().all(|card| card.key != "gpu"));
    assert!(!d.session.gpu.borrow().started());
    d.press(145., 132.);
    d.move_pointer(145., 264.);
    assert_eq!(d.ui.get_drag_card(), "");
    d.release(145., 264.);
    d.ui.invoke_move_card("cpu".into(), "memory".into());
    assert_eq!(d.config().order, CARDS);
    d.ui.invoke_activate("network".into());
    d.ui.invoke_traffic_period(TrafficPeriod::Month);
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::Closed);
    assert_eq!(d.ui.get_app_traffic().today_up, "");
    d.ui.invoke_activate("network".into());
    assert!(!d.ui.get_grouped());
    d.ui.invoke_activate("memory".into());
    d.ui.invoke_host_action(1, "trend".into());
    d.advance(200);
    assert_eq!(d.ui.get_drawer_key(), "");
    assert_eq!(d.ui.get_frame_height(), 516.);
    d.ui.invoke_host_action(1, "traffic".into());
    assert!(d.ui.get_show_traffic() && d.ui.get_trend_host() == 0);
    assert_eq!(d.ui.get_frame_height(), 456.);
    d.ui.invoke_activate("memory".into());
    assert!(!d.ui.get_show_traffic());
    d.ui.invoke_grouping(true);
    d.ui.invoke_grouping(false);
    assert!(d.config().group_processes_by_app);
    d.session
        .identities
        .borrow_mut()
        .push(desktop_state::ProcessIdentity { pid: 42, born: 7 });
    d.session.publish_pids(&d.ui);
    assert_eq!(d.ui.get_detail_pids().row_count(), 0);
    d.ui.invoke_terminate(0);
    assert_eq!(d.ui.get_confirm_pid(), 0);
    d.click(41., 55.);
    assert_eq!(d.ui.get_active_host(), 0);
    assert_eq!(d.ui.get_drawer_key(), "");
    assert!(d.ui.get_grouped());
    // The age below the menu is part of the card's hit area.
    d.click(282., 114.);
    assert_eq!(d.ui.get_active_host(), 1);
    assert!(!d.ui.get_vps_setup());
    d.click(41., 55.);
    d.ui.invoke_toggle_mask();
    d.click(36., 18.);
    assert!(!d.session.gpu.borrow().started());
    assert!(d.ui.get_memory_line().starts_with("Swap "));
}

#[test]
fn vps_response_and_route_labels_fit_the_compact_and_retina_window() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(TestPlatform {
        window: window.clone(),
        time: Default::default(),
    }))
    .unwrap();
    let ui = App::new().unwrap();
    i18n::Language::default().initialize(&ui);
    let theme = ui.global::<Theme>();
    let font = theme.get_ui_font();
    theme.on_label_font(move |_| font.clone());
    ui.set_vps(true);
    let host = ServerRow {
        name: "Long fixture server name".into(),
        metrics: true,
        route: "SIN".into(),
        age: "12s".into(),
        public_address: "fixture".into(),
        ping: probes::latency(350),
        ..Default::default()
    };
    ui.set_hosts(model(vec![
        ServerRow {
            public_ping: LinkReading {
                timing: LinkTiming::Proxy,
                ..probes::latency(68)
            },
            ..host.clone()
        },
        ServerRow {
            public_ping: LinkReading {
                timing: LinkTiming::Tunnel,
                status: LinkState::NoResponse,
                ms: 0,
            },
            ..host.clone()
        },
        ServerRow {
            public_ping: probes::latency(1250),
            ..host
        },
    ]));
    ui.show().unwrap();
    for scale in [0.85, 1., 1.7, 2.] {
        ui.window().dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
        let px = |n: f32| (n * scale).round() as usize;
        for detail in [false, true] {
            ui.set_active_host(i32::from(detail));
            let (w, h) = (px(320.), px(ui.get_frame_height()));
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            let mut image = vec![slint::Rgb8Pixel::new(0, 0, 0); w * h];
            ui.window().request_redraw();
            window.draw_if_needed(|renderer| {
                renderer.render(&mut image, w);
            });
            let ink = |x0, x1, y0, y1, min_red| {
                (px(y0)..px(y1)).any(|y| (px(x0)..px(x1)).any(|x| image[y * w + x].r > min_red))
            };
            if detail {
                assert!(ink(84., 180., 43., 57., 165), "host name at {scale}x");
                assert!(ink(84., 180., 59., 73., 85), "route at {scale}x");
            } else {
                let dot = |y: f32| image[px(y) * w + px(252.)];
                for top in [85., 176., 267.] {
                    assert!(ink(36., 136., top + 19., top + 39., 85), "path at {scale}x");
                    assert!(ink(260., 303., top + 19., top + 39., 85), "age at {scale}x");
                    assert!(ink(141., 189., top, top + 20., 95), "label at {scale}x");
                    assert!(ink(191., 245., top, top + 20., 175), "reading at {scale}x");
                    assert!(
                        ink(191., 245., top + 19., top + 39., 175),
                        "agent at {scale}x"
                    );
                    assert!(
                        dot(top + 29.).r > dot(top + 29.).b,
                        "slow agent at {scale}x"
                    );
                }
                assert!(dot(95.).g > dot(95.).r, "quick response at {scale}x");
                assert!(dot(186.).r > dot(186.).b, "no response at {scale}x");
                assert!(dot(277.).r > dot(277.).b, "slow connection at {scale}x");
                assert!(ink(16., 285., 357., 381., 85), "hint at {scale}x");
            }
        }
    }
    ui.hide().unwrap();
}

#[test]
fn vps_comparison_is_payload_free_and_independent_of_the_private_agent() {
    use std::io::Read;
    use std::net::{Ipv4Addr, TcpListener};

    let d = Desktop::new();
    let listen = || TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let agent = listen();
    let address = agent.local_addr().unwrap().to_string();
    let key = format!("fixture-{}", std::process::id());
    let worker_key = key.clone();
    let worker = std::thread::spawn(move || {
        let mut service = crate::agent::Service::new(&worker_key);
        // A single connection must both provide the timing and fetch the summary.
        service.handle(agent.accept().unwrap().0).unwrap();
    });
    let save = |index, input: &str, public: &str| {
        assert_eq!(
            d.ui.invoke_configure_host(
                index,
                "test".into(),
                address.as_str().into(),
                true,
                input.into(),
                public.into(),
                false,
            ),
            ""
        );
    };
    let wait = |stage: &str, ready: fn(&ServerRow) -> bool| {
        let limit = Instant::now() + Duration::from_secs(5);
        loop {
            d.session.deliver_hosts(&d.ui);
            let row = d.ui.get_hosts().row_data(0).unwrap();
            if ready(&row) {
                return row;
            }
            assert!(
                Instant::now() < limit,
                "{stage}: agent={:?}, comparison={:?}, has summary={}",
                row.ping.status,
                row.public_ping.status,
                row.memory >= 0.
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let verify_tcp_only = |listener: &TcpListener| {
        listener.set_nonblocking(true).unwrap();
        let (mut client, _) = listener.accept().unwrap();
        client.set_nonblocking(false).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        assert_eq!(client.read(&mut [0; 1]).unwrap(), 0);
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    };
    let public = listen();
    let service = public.local_addr().unwrap().to_string();
    d.ui.invoke_open_vps();
    save(0, &key, &service);
    let original = d.check_private_key(&key);
    let online = wait("both online", |r| {
        r.public_ping.status == LinkState::Connected && r.memory >= 0.
    });
    assert_eq!(online.ping.status, LinkState::Connected);
    assert!(online.problem.is_empty());
    worker.join().unwrap();
    d.click(215., 95.);
    assert!(d.ui.get_trend_public());
    assert_eq!(d.ui.get_link_chart().count, 1);
    assert_eq!(d.ui.get_active_host(), 0);
    assert_eq!(d.ui.get_frame_height(), 362.);
    d.click(215., 114.);
    assert!(!d.ui.get_trend_public());
    assert_eq!(d.ui.get_link_chart().count, 1);
    d.click(215., 114.);
    assert_eq!(d.ui.get_trend_host(), 0);
    verify_tcp_only(&public);
    d.click(282., 93.);
    d.click(225., 121.);
    assert_eq!(d.ui.get_copy_status(), "Can't copy");
    assert_eq!(d.ui.get_host_menu(), 0);

    // Replace only the comparison address. Keep the last good agent readings
    // and the credential, even when the new public service refuses connections.
    let closed = listen().local_addr().unwrap().to_string();
    save(1, "", &closed);
    // Winsock can retry a refused loopback connection beyond the 1.5 s
    // probe budget. Either failure must discard the previous latency.
    let private_only = wait("comparison failed", |r| {
        r.public_ping.status == LinkState::Offline
            || (cfg!(windows) && r.public_ping.status == LinkState::Timeout)
    });
    assert_eq!(private_only.public_ping.ms, 0);
    assert_eq!(private_only.ping, online.ping);
    assert_eq!(private_only.memory, online.memory);
    assert_eq!(private_only.level, online.level);
    assert!(private_only.problem.is_empty());
    assert!(d.check_private_key(&key) == original);

    // With the agent gone, its link goes offline independently of the public one.
    save(1, "", &service);
    d.session.poll_hosts(&d.ui, true, false);
    let public_only = wait("agent failed", |r| {
        r.public_ping.status == LinkState::Connected && !r.problem.is_empty()
    });
    assert_eq!(public_only.level, -1);
    assert_eq!(public_only.memory, online.memory);
    verify_tcp_only(&public);
    save(1, "", "");
    assert!(d
        .ui
        .get_hosts()
        .row_data(0)
        .unwrap()
        .public_address
        .is_empty());
    assert!(d.config().remote_hosts[0].public_address.is_none());
}

#[test]
fn vps_upgrade_prefills_only_the_public_field_and_requires_a_private_target() {
    let d = Desktop::new();
    d.ui.invoke_open_vps();
    assert_eq!(
        d.ui.invoke_configure_host(
            0,
            "demo".into(),
            "127.0.0.1:1".into(),
            false,
            "".into(),
            "".into(),
            false,
        ),
        ""
    );
    d.click(121., 109.);
    assert!(d.ui.get_vps_setup());
    d.click(135., 226.);
    d.key(format!("fixture-{}", std::process::id()));
    d.click(285., 55.);
    assert!(d.ui.get_vps_setup());
    assert!(d.config().remote_hosts[0].inline_key.is_none());

    d.click(135., 180.);
    d.key("127.0.0.1:2");
    d.click(285., 55.);
    assert!(!d.ui.get_vps_setup());
    let cfg = d.config();
    let saved = &cfg.remote_hosts[0];
    assert!(saved.url.ends_with(":2"));
    d.check_private_key(&format!("fixture-{}", std::process::id()));
    assert_eq!(saved.public_address.as_deref(), Some("127.0.0.1:1"));
}

#[test]
fn host_menu_pause_is_durable_and_independent_of_the_alert_switch() {
    let d = Desktop::new();
    d.ui.invoke_open_vps();
    d.ui.invoke_configure_host(
        0,
        "fixture".into(),
        "127.0.0.1:1".into(),
        true,
        format!("fixture-{}", std::process::id()).into(),
        "".into(),
        false,
    );
    d.click(282., 93.);
    assert_eq!(d.ui.get_host_menu(), 1);
    d.click(226., 238.);
    assert!(d.config().remote_hosts[0].paused);
    assert_eq!(d.ui.get_host_menu(), 0);
    d.click(80., 120.);
    assert_eq!(d.ui.get_active_host(), 0);
    d.click(200., 95.);
    assert!(!d.config().remote_hosts[0].paused);
    d.ui.invoke_toggle_background();
    assert!(!d.config().vps_background && d.config().alerts_enabled);
}

#[test]
fn search_does_not_rescan_on_keystrokes_and_resets_on_close() {
    let d = Desktop::new();
    d.ui.invoke_activate("cpu".into());
    d.session.cancel(&d.ui);
    d.advance(0);
    d.advance(300);
    d.click(192., 111.);
    d.key("worker");
    assert_eq!(d.ui.get_process_query(), "worker");
    assert!(!d.session.busy.get());
    d.key(platform::Key::Escape);
    assert_eq!(d.ui.get_process_query(), "");
    d.click(192., 111.);
    d.key("other");
    assert_eq!(d.ui.get_process_query(), "other");
    d.ui.invoke_activate("cpu".into());
    assert_eq!(d.ui.get_process_query(), "");
}

#[test]
fn mini_presets_keep_the_timer_and_custom_selection_independent() {
    let d = Desktop::new();
    d.ui.invoke_change_mini("speed".into());
    d.ui.invoke_desktop_action("mini".into());
    assert!(d.ui.get_mini_layout().network && !d.ui.get_mini_layout().timer);
    assert!(d.ui.invoke_drag_at(275., 18.));
    assert_eq!(d.ui.get_frame_height(), 36.);
    assert!(!d.ui.get_mini_up().is_empty() && !d.ui.get_mini_down().is_empty());
    d.ui.invoke_change_mini("timer".into());
    assert!(!d.ui.invoke_drag_at(275., 18.));
    for k in ["cpu", "memory", "network", "timer"] {
        d.ui.invoke_change_mini(k.into());
    }
    assert_eq!(d.config().mini_metrics, ["timer"]);
    assert!(d.ui.invoke_drag_at(275., 18.) && !d.ui.invoke_drag_at(160., 18.));
    d.ui.invoke_change_mini("focus".into());
    assert_eq!(d.ui.get_mini_layout(), Config::default().mini_layout());
}

#[test]
fn notification_border_has_a_bounded_fade_and_repeated_alerts_extend_the_hold() {
    let d = Desktop::new();
    assert_eq!(d.ui.get_alert_step(), 0);
    d.session.remind(&d.ui, "first", true);
    d.advance(1);
    for level in 1..=8 {
        d.advance(61);
        assert_eq!(d.ui.get_alert_step(), level);
    }
    d.advance(2400);
    d.session.remind(&d.ui, "again", true);
    d.advance(2500);
    assert!(d.ui.get_alert_pulse());
    assert_eq!(d.ui.get_alert_step(), 8);
    d.advance(510);
    assert!(!d.ui.get_alert_pulse());
    d.advance(1);
    for level in (0..8).rev() {
        d.advance(61);
        assert_eq!(d.ui.get_alert_step(), level);
    }
    d.advance(10_000);
    assert_eq!(d.ui.get_alert_step(), 0);
}

#[test]
fn task_reminder_is_editable_persistent_and_one_shot() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_add("call".into());
    d.click(223., 145.);
    d.click(153., 166.); // Tomorrow
    d.key("11:22");
    d.click(247., 335.);
    let task = || load(&d.dir).unwrap().1.tasks.remove(0);
    let reminder = task().remind_at.expect("clock control");
    let draft = d.ui.invoke_reminder_draft(0, -1);
    assert_eq!(draft.time, "11:22");
    assert_eq!(draft.date, d.ui.invoke_reminder_draft(0, 1).date);
    assert!(d.ui.get_tasks().row_data(0).unwrap().due.ends_with("11:22"));
    d.session.check_due(&d.ui, reminder - 1);
    assert_eq!(task().remind_at, Some(reminder));
    d.session.check_due(&d.ui, reminder);
    assert!(task().remind_at.is_none() && d.ui.get_alert_pulse());
    d.advance(3500);
    d.session.check_due(&d.ui, reminder + 5000);
    assert!(!d.ui.get_alert_pulse());
    assert_eq!(
        d.ui.invoke_set_reminder(0, draft.date.clone(), draft.time.clone(), 0),
        ""
    );
    d.click(180., 145.);
    d.click(60., 335.);
    assert!(task().remind_at.is_none());
    d.ui.invoke_set_reminder(0, draft.date, draft.time, 0);
    d.ui.invoke_task_action(0, "done".into());
    d.ui.invoke_task_action(0, "done".into());
    d.advance(500);
    assert!(task().remind_at.is_none());
}

#[test]
fn undo_restores_the_original_note_and_expires_after_five_seconds() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_memo_tab(true);
    for title in ["first note", "second note"] {
        d.ui.invoke_open_note(-1);
        d.ui.invoke_changed_text(title.into());
        d.ui.invoke_memo_tab(true);
    }
    d.ui.invoke_note_action(1, "pin".into());
    d.advance(500);
    let before = load(&d.dir).unwrap().1;
    d.click(289., 144.);
    assert!(d.ui.get_can_undo());
    d.click(158., 94.);
    assert!(!d.ui.get_can_undo());
    assert_eq!(before, load(&d.dir).unwrap().1);
    d.ui.invoke_note_action(0, "delete".into());
    d.advance(1000);
    d.ui.invoke_note_action(0, "delete".into());
    d.advance(4001);
    assert!(d.ui.get_can_undo());
    assert_eq!(d.session.undo.borrow().len(), 1);
    d.advance(1000);
    d.ui.invoke_undo_note();
    assert!(!d.ui.get_can_undo() && load(&d.dir).unwrap().1.notes.is_empty());
}

#[test]
fn clipboard_pause_and_explicit_saves_never_persist_ordinary_history() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.click(260., 54.);
    let record = |s| d.session.record_clipboard(&d.ui, s);
    record("ordinary");
    record("saved command");
    d.click(46., 155.);
    assert_eq!(d.ui.get_saved_count(), 1);
    assert_eq!(load(&d.dir).unwrap().1.saved_clips, ["saved command"]);
    d.click(190., 94.);
    assert_eq!(d.ui.get_privacy_minutes(), 10);
    record("private");
    assert_eq!(d.ui.get_clips().row_count(), 2);
    let until = d.config().clipboard_pause_until.unwrap();
    d.session.sync_privacy(&d.ui, until - 20);
    assert_eq!(d.ui.get_privacy_minutes(), 1);
    d.session.sync_privacy(&d.ui, until);
    assert_eq!(d.ui.get_privacy_minutes(), 0);
    assert_eq!(d.config().clipboard_pause_until, None);
    for n in 1..=36 {
        d.session.record_clipboard(&d.ui, &format!("clip-{n}"));
    }
    record("saved command");
    assert_eq!(d.ui.get_clips().row_count(), 25);
    assert_eq!(d.ui.get_clips().row_data(0).unwrap(), "saved command");
    d.click(280., 94.);
    assert_eq!(d.ui.get_clips().row_count(), 1);
    d.click(46., 155.);
    assert_eq!(d.ui.get_saved_count(), 0);
    assert!(load(&d.dir).unwrap().1.saved_clips.is_empty());
    let json = std::fs::read_to_string(d.dir.join("memos.json")).unwrap();
    for text in ["private", "ordinary", "saved command", "clip-"] {
        assert!(!json.contains(text));
    }
}

#[test]
fn search_from_another_page_locates_all_three_types_without_writing_history() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    for i in 0..12 {
        d.ui.invoke_add(format!("row{i}").into());
    }
    d.ui.invoke_add("example task".into());
    d.ui.invoke_memo_tab(true);
    d.ui.invoke_open_note(-1);
    d.ui.invoke_changed_text("title\nEXAMPLE text".into());
    d.session.record_clipboard(&d.ui, "example command");
    d.ui.invoke_open_vps();
    d.ui.invoke_open_search();
    d.draw();
    assert!(d.ui.get_search_open());
    d.key("example");
    let results = d.ui.get_search_results();
    assert_eq!(results.row_count(), 3);
    assert_eq!(results.row_data(0).unwrap().kind, HitType::Task);
    assert_eq!(results.row_data(1).unwrap().kind, HitType::Note);
    assert_eq!(results.row_data(2).unwrap().kind, HitType::Clip);
    d.click(120., 187.);
    assert_eq!(d.ui.get_copy_status(), "Can't copy");
    assert!(d.ui.get_search_open());
    d.click(120., 146.);
    assert!(d.ui.get_editing_note() && !d.ui.get_search_open());
    assert_eq!(d.ui.get_note_body(), "title\nEXAMPLE text");
    d.draw();
    d.ui.invoke_open_search();
    d.draw();
    assert!(d.ui.get_search_open());
    d.key("example");
    assert_eq!(d.ui.get_search_query(), "example");
    d.key(platform::Key::Return);
    assert_eq!(d.ui.get_focus_task(), 12);
    assert!(!d.ui.get_notes_tab() && !d.ui.get_search_open());
    d.click(155., 366.);
    assert!(d.ui.get_search_open());
    d.draw();
    d.key(platform::Key::Escape);
    assert!(!d.ui.get_search_open());
    assert!(!std::fs::read_to_string(d.dir.join("memos.json"))
        .unwrap()
        .contains("example command"));
}

#[test]
fn network_buttons_and_task_outlines_survive_compact_and_retina_scaling() {
    let d = Desktop::new();
    let frame = |scale: f32| {
        d.ui.window()
            .dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: scale,
            });
        let px = move |n: f32| (n * scale).round() as usize;
        let (w, h) = (px(320.), px(d.ui.get_frame_height()));
        d.window
            .set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let mut image = vec![slint::Rgb8Pixel::default(); w * h];
        d.ui.window().request_redraw();
        d.window.draw_if_needed(|r| {
            r.render(&mut image, w);
        });
        move |left, top, right, bottom, blue| {
            (px(top)..px(bottom)).any(|y| (px(left)..px(right)).any(|x| image[y * w + x].b >= blue))
        }
    };
    let scales = [0.85, 1., 1.7, 2.];
    d.click(120., 270.);
    for scale in scales {
        let visible = frame(scale);
        // Look in the empty padding beside the labels. Text alone must not pass.
        let edges: &[(f32, f32)] = if cfg!(windows) {
            &[(21., 84.)]
        } else {
            &[(21., 91.), (97., 160.)]
        };
        for &(left, right) in edges {
            for edge in [left, right] {
                assert!(
                    visible(edge - 2., 309., edge + 2., 317., 110),
                    "chip at {edge}, {scale}x"
                );
            }
        }
    }
    d.ui.invoke_page(true);
    d.ui.invoke_add("example".into());
    for scale in scales {
        let visible = frame(scale);
        for x in [30.5, 234.5] {
            let y = 145.5;
            for (dx, dy) in [(-6., 0.), (6., 0.), (0., -6.), (0., 6.)] {
                assert!(
                    visible(x + dx - 2., y + dy - 2., x + dx + 2., y + dy + 2., 150),
                    "missing outline at {x} ({dx}, {dy}), {scale}x"
                );
            }
        }
        assert!(
            visible(233., 141., 236., 144., 170),
            "minute hand at {scale}x"
        );
        assert!(
            visible(236., 144., 239., 147., 170),
            "hour hand at {scale}x"
        );
    }
}

#[test]
#[cfg(unix)]
fn local_speed_and_week_share_one_drawer_and_hide_sensitive_labels() {
    let d = Desktop::new();
    d.click(120., 270.);
    d.draw();
    let base = d.ui.get_frame_height();
    d.click(53., 312.);
    d.draw();
    assert_eq!(d.ui.get_frame_height(), 560.);
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::LiveDown);
    d.click(174., 381.);
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::LiveUp);
    d.click(270., 381.);
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::LiveDown);
    d.click(114., 312.);
    d.draw();
    let info = d.ui.get_app_traffic();
    assert_eq!(info.period, TrafficPeriod::Week);
    assert_eq!(info.week.days.row_count(), 7);
    assert_eq!(info.week.days.row_data(0).unwrap().label, "Today");
    assert!(info.speeds.row_count() == 0 && info.uploads.row_count() == 0);
    assert_eq!(d.ui.get_frame_height(), 570.);
    d.click(114., 312.);
    assert_eq!(d.ui.get_frame_height(), base);
    d.session.monitor.borrow_mut().latest.addresses.lan_ip = Some(std::net::Ipv4Addr::LOCALHOST);
    d.session.render_cards(&d.ui);
    assert_eq!(d.ui.get_detail_values().row_data(0).unwrap(), "127.0.0.1");
    d.ui.invoke_toggle_mask();
    assert_eq!(d.ui.get_detail_values().row_data(0).unwrap(), "•••");
    assert!(d.ui.get_readings().row_data(3).unwrap().badge.is_empty());
    d.ui.invoke_toggle_mask();
    assert_eq!(d.ui.get_detail_values().row_data(0).unwrap(), "127.0.0.1");
}

#[test]
#[cfg(unix)]
fn live_app_drawer_has_five_aligned_rows_and_opens_both_totals_in_place() {
    let d = Desktop::new();
    d.click(120., 270.);
    d.ui.invoke_traffic_period(TrafficPeriod::LiveDown);
    let mut traffic = d.ui.get_app_traffic();
    traffic.speeds = model(
        (1..=5)
            .map(|i| SpeedRow {
                label: format!("Example {i} with a long name").into(),
                up: "123.4 KB/s".into(),
                down: "567.8 MB/s".into(),
                fraction: (6 - i) as f32 / 5.,
                today: "↑ 12.4 MB   ↓ 26.9 MB".into(),
                month: "↑ 48.5 GB   ↓ 95.1 GB".into(),
            })
            .collect(),
    );
    d.ui.set_app_traffic(traffic);
    d.draw();
    // A low-space warning can animate the window border while the user
    // inspects an app. Exercise that overlap even on an idle test machine.
    d.session.remind(&d.ui, "test", false);
    d.advance(1);
    let frame = || {
        let mut pixels = vec![slint::Rgb8Pixel::default(); 320 * 560];
        d.ui.window().request_redraw();
        d.window.draw_if_needed(|r| {
            r.render(&mut pixels, 320);
        });
        pixels
    };
    let list = frame();
    for y in (394..=482).step_by(22) {
        for (left, right) in [(25, 125), (150, 218), (225, 294)] {
            assert!((y..y + 18).any(|row| (left..right).any(|x| list[row * 320 + x].g > 120)));
        }
    }
    d.click(71., 490.);
    assert_eq!(d.ui.get_frame_height(), 560.);
    let details = frame();
    for top in [505, 523] {
        assert!((top..top + 14).any(|y| (30..200).any(|x| details[320 * y + x].g > 130)));
    }
    // Compare the two lines inside the drawer, independently of the pulse.
    let same_footer = |pixels: &[slint::Rgb8Pixel]| {
        (505..541).all(|y| {
            let row = y * 320 + 21..y * 320 + 299;
            pixels[row.clone()] == list[row]
        })
    };
    assert!(
        !same_footer(&details),
        "app totals did not replace the hint"
    );
    d.click(71., 490.);
    let closed = frame();
    assert_ne!(list[505 * 320], closed[505 * 320], "expected a live pulse");
    assert!(
        same_footer(&closed),
        "hint did not return after closing totals"
    );
}

#[test]
fn task_focus_uses_one_clock_across_sort_pause_completion_and_rest() {
    let d = Desktop::new();
    d.ui.invoke_change_mini("speed".into());
    d.ui.invoke_page(true);
    d.ui.invoke_add("Draft".into());
    d.ui.invoke_add("Draft".into());
    d.click(223., 145.);
    d.click(159., 101.);
    d.click(60., 126. + 65.);
    d.click(145., 328.);
    d.draw();
    assert!(d.ui.get_mini() && d.ui.get_focusing());
    assert_eq!(d.ui.get_focus_label(), "15:00");
    assert_eq!(d.ui.get_task_clock().task, 1);
    assert_ne!(d.ui.get_focus_minutes() as u64, d.config().focus_minutes);
    assert!(!d.ui.invoke_drag_at(240., 18.));
    d.click(240., 18.);
    assert!(d.ui.get_focus_paused() && !d.session.focus_clock.running());
    d.click(240., 18.);
    d.ui.invoke_desktop_action("mini".into());
    d.ui.invoke_rename_task(0, "Changed".into());
    d.ui.invoke_task_action(1, "star".into());
    d.ui.invoke_link_task(1, 45, false);
    assert_eq!(d.ui.get_task_clock().title, "Changed");
    let at = collectors::summary::now() + Duration::from_secs(1000);
    d.session.focus_action_at(&d.ui, "tick", at);
    d.session
        .focus_action_at(&d.ui, "tick", at + Duration::from_secs(2));
    assert!(d.ui.get_task_clock().finished && d.ui.get_alert_pulse());
    assert_eq!(d.ui.get_task_clock().today, 15);
    assert_eq!(d.ui.get_completed(), 0);
    assert!(!d.session.focus_clock.running());
    d.ui.invoke_desktop_action("mini".into());
    d.draw();
    d.click(245., 18.);
    assert_eq!(d.ui.get_focus_label(), "05:00");
    assert!(d.ui.get_task_clock().rest);
    d.session.focus_action_at(&d.ui, "tick", at);
    assert_eq!(d.ui.get_task_clock().today, 15);
    d.click(194., 18.);
    assert_eq!(d.ui.get_focus_label(), "15:00");
    d.session.focus_action_at(&d.ui, "tick", at);
    d.click(146., 18.);
    assert_eq!(d.ui.get_completed(), 1);
    assert_eq!(d.ui.get_task_clock().task, 0);
    assert_eq!(d.ui.get_focus_label(), "25:00");
    assert!(!d.ui.get_mini_layout().timer);
    d.advance(500);
    let saved = load(&d.dir).unwrap().1;
    assert!(saved.tasks[0].done && !saved.tasks[1].done && !saved.tasks[0].linked);
    assert_eq!(saved.tasks[0].focused_minutes, 30);
    assert_eq!(saved.today_focus.unwrap().1, 30);
}

#[test]
fn linked_task_survives_index_changes_but_deletion_and_stop_detach() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    for s in ["old", "duplicate", "duplicate"] {
        d.ui.invoke_add(s.into());
    }
    d.ui.invoke_link_task(2, 25, false);
    d.ui.invoke_desktop_action("mini".into());
    d.ui.invoke_task_action(0, "done".into());
    d.ui.invoke_clear_done();
    assert_eq!(d.ui.get_task_clock().task, 2);
    d.ui.invoke_task_action(0, "delete".into());
    assert_eq!(d.ui.get_task_clock().task, 1);
    d.ui.invoke_task_action(0, "delete".into());
    assert_eq!(d.ui.get_task_clock().task, 0);
    assert!(!d.session.focus_clock.running());
    d.ui.invoke_add("New".into());
    d.ui.invoke_focus_action("toggle".into());
    d.ui.invoke_link_task(0, 15, false);
    assert!(!d.ui.get_mini() && d.ui.get_task_clock().task == 0);
    d.ui.invoke_link_task(0, 15, true);
    assert!(d.ui.get_mini() && d.ui.get_task_clock().task == 1);
    d.ui.invoke_toggle_mask();
    assert!(!d.ui.get_task_clock().title.contains("New"));
    d.ui.invoke_toggle_mask();
    assert_eq!(d.ui.get_task_clock().title, "New");
    d.click(300., 18.);
    assert!(!d.ui.get_focusing() && d.ui.get_task_clock().task == 0);
    assert_eq!(d.ui.get_completed(), 0);
}

#[test]
fn screen_mask_keeps_edits_and_blocks_clipboard_search_and_remote_identity() {
    let d = Desktop::new();
    d.ui.invoke_open_settings();
    d.click(245., 54.);
    assert!(d.ui.get_masked() && d.config().privacy_mask);
    d.ui.invoke_page(true);
    d.ui.invoke_open_search();
    assert!(!d.ui.get_search_open());
    d.session.record_clipboard(&d.ui, "not recorded");
    assert_eq!(d.ui.get_clips().row_count(), 0);
    d.click(159., 262.);
    assert!(!d.ui.get_masked());
    d.ui.invoke_memo_tab(true);
    d.ui.invoke_open_note(-1);
    d.ui.set_note_body("My draft".into());
    d.ui.invoke_changed_text("My draft".into());
    d.ui.invoke_toggle_mask();
    d.draw();
    assert!(d.ui.get_masked());
    d.ui.invoke_open_settings();
    assert!(d.ui.get_note_status().starts_with("Saved "));
    d.ui.global::<I18n>().invoke_choose(1);
    d.ui.invoke_open_settings();
    d.ui.invoke_toggle_mask();
    d.draw();
    assert!(d.ui.get_editing_note());
    assert_eq!(d.ui.get_note_body(), "My draft");
    assert!(d.ui.get_note_status().starts_with("已保存 "));
    d.ui.global::<I18n>().invoke_choose(0);
    d.ui.invoke_open_vps();
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, "My draft");
    assert_eq!(
        d.ui.invoke_configure_host(
            0,
            "Example".into(),
            "127.0.0.1:1".into(),
            false,
            "".into(),
            "".into(),
            false
        ),
        ""
    );
    d.ui.invoke_toggle_mask();
    let row = d.ui.get_hosts().row_data(0).unwrap();
    assert_eq!(row.name, "VPS 01");
    assert!(row.url.is_empty() && !row.public_address.contains("127.0.0.1"));
    assert_ne!(
        d.ui.invoke_configure_host(1, "".into(), "".into(), false, "".into(), "".into(), true),
        ""
    );
    d.ui.invoke_host_action(1, "copy-public".into());
    assert!(d.ui.get_copy_status().is_empty());
    d.ui.invoke_toggle_mask();
    assert_eq!(d.ui.get_hosts().row_data(0).unwrap().name, "Example");
    assert!(!d.config().privacy_mask);
}

#[test]
fn legacy_agent_help_is_scoped_to_traffic_and_never_records_its_commands() {
    let d = Desktop::new();
    d.ui.invoke_open_vps();
    assert_eq!(
        d.ui.invoke_configure_host(
            0,
            "Example".into(),
            "127.0.0.1:1".into(),
            true,
            format!("fixture-{}", std::process::id()).into(),
            "".into(),
            false,
        ),
        ""
    );
    d.ui.invoke_select_host(1);
    d.click(252., 84.);
    // Drive the model below without mixing in timed loopback reports.
    d.session.clock.stop();
    let mut row = d.ui.get_hosts().row_data(0).unwrap();
    let set_state = |row: &mut ServerRow, state| {
        row.traffic = state;
        d.session.host_rows.set_row_data(0, row.clone());
        d.draw();
    };
    for state in [
        AgentTraffic::Waiting,
        AgentTraffic::Unavailable,
        AgentTraffic::NoAdapter,
    ] {
        set_state(&mut row, state);
        d.click(255., 121.);
        d.ui.invoke_host_action(1, "upgrade".into());
        assert_eq!(d.ui.get_traffic_mode(), TrafficView::Totals);
    }
    set_state(&mut row, AgentTraffic::Missing);
    d.click(255., 121.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Upgrade);
    assert_eq!(d.ui.get_frame_height(), 572.);
    d.draw();
    d.click(160., 270.);
    assert_eq!(d.ui.get_copy_status(), "Can't copy");
    d.advance(1501);
    d.click(45., 115.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Totals);
    d.click(52., 163.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Week);
    set_state(&mut row, AgentTraffic::Totals);
    d.click(150., 224.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Upgrade);
    d.click(45., 115.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Week);
    d.click(150., 224.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Upgrade);
    set_state(&mut row, AgentTraffic::Daily);
    d.ui.invoke_host_action(1, "copy-upgrade".into());
    assert!(d.ui.get_copy_status().is_empty());
    d.session.publish_hosts();
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Totals);
    d.click(186., 84.);
    assert_eq!(d.ui.get_event_host(), 1);
    assert!(!d.ui.get_show_traffic());
    d.ui.invoke_host_action(1, "copy-upgrade".into());
    assert!(d.ui.get_copy_status().is_empty());
    d.ui.invoke_toggle_mask();
    d.ui.invoke_host_action(1, "traffic".into());
    d.ui.invoke_host_action(1, "upgrade".into());
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Totals);
    d.ui.invoke_toggle_mask();
    let setup = remote::guide_command(false);
    let upgrade = remote::guide_command(true);
    for command in [setup.as_str(), upgrade.as_str(), remote::LOCAL_UPGRADE] {
        assert!(remote::is_guide_command(command));
        d.session.record_clipboard(&d.ui, command);
    }
    assert_eq!(d.ui.get_clips().row_count(), 0);
    assert!(upgrade.starts_with("bash -s -- upgrade "));
    assert!(setup.starts_with("bash -s -- install "));
    assert!(setup.contains(include_str!("remote/setup.sh")));
}

#[test]
fn vps_guide_changes_only_the_literal_message_block() {
    let d = Desktop::new();
    let marker = "done <<'PULSEPAD_MESSAGES'\n";
    let (prefix, rest) = include_str!("remote/setup.sh").split_once(marker).unwrap();
    let (original, suffix) = rest.split_once("PULSEPAD_MESSAGES\n").unwrap();
    for index in (0..i18n::CODES.len()).rev() {
        d.ui.global::<I18n>().invoke_choose(index as i32);
        for (upgrade, action) in [(false, "install"), (true, "upgrade")] {
            let command = remote::guide_command(upgrade);
            let (head, rest) = command.split_once(marker).unwrap();
            let (messages, tail) = rest.split_once("PULSEPAD_MESSAGES\n").unwrap();
            assert_eq!(
                head,
                format!("bash -s -- {action} <<'PULSEPAD_SETUP'\n{prefix}")
            );
            assert_eq!(tail, format!("{suffix}\nPULSEPAD_SETUP\n"));
            assert_eq!(messages.lines().count(), original.lines().count());
            for (entry, english) in messages.lines().zip(original.lines()) {
                let key = english.split_once('\t').unwrap().0;
                assert_eq!(
                    entry.split_once('\t'),
                    Some((key, tr(&format!("service.{key}"))))
                );
            }
            assert!(remote::is_guide_command(&command));
        }
    }
}

#[test]
fn vps_budget_draft_survives_mini_and_live_language_changes_until_saved() {
    let d = Desktop::new();
    d.ui.invoke_open_vps();
    let key = format!("fixture-{}", std::process::id());
    assert_eq!(
        d.ui.invoke_configure_host(
            0,
            "Example".into(),
            "127.0.0.1:1".into(),
            true,
            key.clone().into(),
            "".into(),
            false
        ),
        ""
    );
    d.ui.invoke_select_host(1);
    d.click(252., 84.);
    d.click(262., 163.);
    d.draw();
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Budget);
    d.click(135., 155.);
    d.key("175");
    d.click(155., 196.);
    d.click(272., 19.);
    d.draw();
    assert!(d.ui.get_mini());
    assert_eq!(
        d.ui.invoke_save_budget("99".into(), "1".into(), 0),
        "host.return_usage"
    );
    d.key("9");
    d.ui.invoke_desktop_action("mini".into());
    d.advance(200);
    d.draw();
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Budget);
    d.click(247., 19.);
    d.draw();
    d.key(platform::Key::DownArrow);
    d.key(platform::Key::Return);
    assert_eq!(String::from(d.config().language), "zh-CN");
    assert!(d.config().remote_hosts[0].quota.is_none());
    d.click(113., 19.); // Center of VPS after switching to Simplified Chinese.
    d.draw();
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Budget);
    assert_eq!(d.ui.get_frame_height(), 572.);
    d.click(262., 268.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Totals);
    let budget = d.ui.get_hosts().row_data(0).unwrap().budget;
    assert_eq!((budget.gb, budget.reset, budget.direction), (175, 1, 1));
    assert!(d.config().remote_hosts[0].quota.is_some());
    d.check_private_key(&key);
}

#[test]
fn vps_events_traffic_and_quota_editor_are_exclusive_and_keep_agent_credentials() {
    let d = Desktop::new();
    d.ui.invoke_open_vps();
    let key = format!("fixture-{}", std::process::id());
    assert_eq!(
        d.ui.invoke_configure_host(
            0,
            "Example".into(),
            "127.0.0.1:1".into(),
            true,
            key.clone().into(),
            "".into(),
            false
        ),
        ""
    );
    d.click(282., 93.);
    d.click(270., 174.);
    assert_eq!(d.ui.get_event_host(), 1);
    d.ui.invoke_host_action(1, "trend".into());
    assert_eq!(d.ui.get_event_host(), 0);
    d.ui.invoke_select_host(1);
    d.click(184., 84.);
    assert_eq!(d.ui.get_frame_height(), 516.);
    assert_eq!(d.ui.get_event_host(), 1);
    d.click(252., 84.);
    assert!(d.ui.get_show_traffic() && d.ui.get_event_host() == 0);
    d.click(52., 163.);
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Week);
    d.click(42., 116.);
    d.click(262., 163.);
    d.draw();
    assert_eq!(d.ui.get_traffic_mode(), TrafficView::Budget);
    assert_ne!(d.ui.invoke_save_budget("50".into(), "32".into(), 0), "");
    assert_eq!(d.ui.invoke_save_budget("50".into(), "18".into(), 1), "");
    assert_eq!(d.ui.get_frame_height(), 520.);
    let saved = d.config().remote_hosts.remove(0);
    let original = d.check_private_key(&key);
    let budget = d.ui.get_hosts().row_data(0).unwrap().budget;
    assert_eq!((budget.gb, budget.reset, budget.direction), (50, 18, 1));
    d.ui.invoke_activate("cpu".into());
    assert!(!d.ui.get_show_traffic() && d.ui.get_event_host() == 0);
    d.ui.invoke_select_host(0);
    assert_eq!(
        d.ui.invoke_configure_host(
            1,
            "Other".into(),
            "127.0.0.1:1".into(),
            true,
            "".into(),
            "".into(),
            false
        ),
        ""
    );
    assert_eq!(saved.quota, d.config().remote_hosts[0].quota);
    assert!(d.check_private_key(&key) == original);
    assert_eq!(
        d.ui.invoke_configure_host(
            1,
            "Other".into(),
            "127.0.0.1:2".into(),
            true,
            key.into(),
            "".into(),
            false
        ),
        ""
    );
    assert!(d.config().remote_hosts[0].quota.is_none());
    assert!(original.is_file() && d.config().remote_hosts[0].token_file != Some(original));
}

#[test]
fn mini_jump_and_snapshot_preferences_respect_privacy() {
    let d = Desktop::new();
    d.ui.invoke_desktop_action("mini".into());
    d.session.mini_jump(&d.ui, 42.);
    assert!(!d.ui.get_mini());
    assert_eq!(d.ui.get_drawer_key(), "cpu");
    assert!(!d.config().snapshots);
    d.ui.invoke_preference(0);
    assert!(d.config().snapshots);
    for i in 0..7 {
        d.ui.invoke_snapshot_ready(SnapshotInfo {
            stamp: format!("sample {i}").into(),
            reason: "snapshot.cpu".into(),
            value: "98".into(),
            ..Default::default()
        });
    }
    assert_eq!(d.ui.get_snapshots().row_count(), 5);
    d.session.toggle_mask(&d.ui);
    d.ui.invoke_snapshot_ready(SnapshotInfo {
        stamp: "masked".into(),
        ..Default::default()
    });
    assert!(d
        .ui
        .get_snapshots()
        .row_data(0)
        .unwrap()
        .starts_with("sample 6   CPU 98%"));
    d.ui.invoke_preference(0);
    assert_eq!(d.ui.get_snapshots().row_count(), 0);
}

#[test]
fn temporary_clips_expire_without_removing_favorites() {
    let d = Desktop::new();
    d.session.record_clipboard(&d.ui, "keep");
    d.session.clipboard_action(&d.ui, 0, "save");
    d.session.record_clipboard(&d.ui, "expire");
    d.session.clipboard_action(&d.ui, -1, "expiry");
    assert_eq!(d.config().clip_minutes, 10);
    let mut history = d.session.clipboard.borrow_mut();
    let at = history.0[0].1;
    assert!(!history.expire(at + 599999, 10));
    assert!(history.expire(at + 600000, 10));
    assert_eq!(d.session.memo.borrow().saved_clips, ["keep"]);
}

#[test]
fn note_preview_week_and_private_history_are_reachable_and_restore_only_after_confirmation() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.draw();
    d.click(235., 367.);
    d.draw();
    assert_eq!(d.ui.get_focus_week().row_count(), 7);
    d.click(50., 101.);
    d.click(160., 54.);
    d.click(280., 94.);
    d.draw();
    let body = "# Plan\n- item\n> quote";
    d.ui.set_note_body(body.into());
    d.ui.invoke_changed_text(body.into());
    d.click(128., 94.);
    d.draw();
    assert_eq!(d.ui.get_note_preview().row_count(), 3);
    d.ui.invoke_changed_text("ignored".into());
    d.key(platform::Key::Escape);
    d.draw();
    assert_eq!(d.ui.get_note_preview().row_count(), 0);
    assert_eq!(d.ui.get_note_body(), body);
    d.click(43., 95.);
    d.click(289., 144.);
    d.advance(401);
    assert!(load(&d.dir).unwrap().1.notes.is_empty());
    d.ui.invoke_open_settings();
    d.draw();
    d.click(130., 321.);
    d.draw();
    assert_eq!(d.ui.get_history_entries().row_count(), 1);
    d.click(247., 220.);
    assert!(load(&d.dir).unwrap().1.notes.is_empty());
    d.click(247., 220.);
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, body);
    assert!(!d.ui.get_can_undo());
    d.ui.invoke_toggle_mask();
    d.ui.invoke_memo_history(0);
    d.ui.invoke_memo_history(-2);
    assert_eq!(d.session.memo.borrow().notes[0].content, body);
    assert_eq!(d.ui.get_history_entries().row_count(), 2);
    d.ui.invoke_toggle_mask();
    d.draw();
    d.click(264., 194.);
    d.draw();
    assert_eq!(d.ui.get_history_entries().row_count(), 2);
    d.click(264., 194.);
    assert_eq!(d.ui.get_history_entries().row_count(), 0);
    assert_eq!(load(&d.dir).unwrap().1.notes[0].content, body);
}

#[test]
fn keyboard_clipboard_navigation_filter_and_privacy_are_coherent() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    d.ui.invoke_select_clipboard();
    assert!(d.session.cfg.borrow().filter_sensitive);
    d.session.record_clipboard(&d.ui, "123456");
    assert_eq!(d.ui.get_clips().row_count(), 0);
    d.ui.invoke_preference(4);
    d.session.record_clipboard(&d.ui, "123456");
    assert_eq!(d.ui.get_clips().row_count(), 1);
    d.ui.invoke_preference(4);
    assert_eq!(d.ui.get_clips().row_count(), 0);
    for i in 0..12 {
        d.session.record_clipboard(&d.ui, &format!("item {i}"));
    }
    d.draw();
    for _ in 0..13 {
        d.key(platform::Key::DownArrow);
    }
    d.draw();
    assert_eq!(d.ui.get_clip_cursor(), 11);
    d.key(platform::Key::UpArrow);
    assert_eq!(d.ui.get_clip_cursor(), 10);
    d.key(platform::Key::Return);
    assert_eq!(d.ui.get_copy_status(), "Can't copy");
    d.session.record_clipboard(&d.ui, "another");
    assert_eq!(d.ui.get_clip_cursor(), -1);
    d.ui.invoke_clipboard_action(-1, "privacy".into());
    d.ui.invoke_clipboard_action(0, "copy".into());
    assert_eq!(d.ui.get_copy_status(), "Copy requested");
    d.ui.invoke_toggle_mask();
    d.key(platform::Key::DownArrow);
    assert_eq!(d.ui.get_clip_cursor(), -1);
    d.ui.invoke_clipboard_action(0, "save".into());
    assert!(d.session.memo.borrow().saved_clips.is_empty());
}

#[test]
fn task_drag_and_snooze_survive_restart_without_moving_another_row() {
    let d = Desktop::new();
    d.ui.invoke_page(true);
    for title in ["A", "B", "C"] {
        d.ui.invoke_add(title.into());
    }
    d.draw();
    let button = PointerEventButton::Left;
    let start = slint::LogicalPosition::new(90., 142.);
    let end = slint::LogicalPosition::new(90., 208.);
    for e in [
        WindowEvent::PointerMoved { position: start },
        WindowEvent::PointerPressed {
            position: start,
            button,
        },
        WindowEvent::PointerMoved { position: end },
        WindowEvent::PointerReleased {
            position: end,
            button,
        },
    ] {
        d.ui.window().dispatch_event(e);
    }
    d.draw();
    assert_eq!(d.ui.get_tasks().row_data(2).unwrap().title, "A");
    d.click(222., 208.);
    d.draw();
    d.click(95., 360.);
    let tasks = load(&d.dir).unwrap().1.tasks;
    assert_eq!(tasks[2].text, "A");
    assert!(tasks[2].snooze_at.unwrap() >= memo::now() + 590_000);
    assert!(tasks[0].deadline().is_none());
    d.ui.invoke_task_action(2, "done".into());
    assert!(d.session.memo.borrow().tasks[2].deadline().is_none());
}

#[test]
fn cursor_tracks_the_same_real_sample_on_all_curves_without_resampling() {
    use collectors::{
        memory::{Memory, Pressure},
        network::Rate,
        summary::Summary,
    };
    let d = Desktop::new();
    d.session.clock.stop();
    let start = Instant::now();
    let mut m = Monitor::new(&d.ui);
    for s in 0..=5 {
        m.record(
            &Config::default().network,
            start + Duration::from_secs(s),
            Summary {
                sampled_at: 1200 + s,
                cpu: Some(10. + s as f64),
                memory: Some(Memory {
                    used: 3 << 30,
                    total: 8 << 30,
                    psi: None,
                    pressure: Pressure::Normal,
                    swap_used: 0,
                    swap_total: None,
                }),
                network: vec![Rate {
                    name: "en0".into(),
                    up: 1000.,
                    down: 2500.,
                    ..Default::default()
                }],
                ..Default::default()
            },
            1,
        );
    }
    m.render(&d.ui, &Config::default());
    d.session.monitor.replace(m);
    d.session.render_cards(&d.ui);
    d.draw();
    let fly = |x, y| {
        d.ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        });
        d.advance(10);
        d.ui.global::<Inspection>().get_reading()
    };
    let read = fly(50., 70.);
    assert_eq!(read.cpu, "12.0%");
    assert!(read.memory.contains("3.00 GiB") && read.memory.contains("37.5%"));
    assert!(read.network.contains("1.0 KB/s") && read.network.contains("2.5 KB/s"));
    assert_eq!(read.cpu_x, read.network_x);
    assert_eq!(fly(50., 139.).stamp, read.stamp);
    assert_eq!(fly(50., 271.).stamp, read.stamp);
    assert_eq!(fly(155., 271.).stamp, "");
    assert_eq!(d.session.monitor.borrow().latest.sampled_at, 1205);
    d.click(46., 72.);
    assert_eq!(d.ui.get_drawer_key(), "cpu");
}

#[test]
fn software_renderer_keeps_the_cursor_and_process_numerals_visible_at_every_scale() {
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_animate_drawer(false);
    d.ui.invoke_change_theme(ThemeMode::Light);
    let view = d.ui.global::<Inspection>();
    d.ui.set_drawer_key("memory".into());
    let series = [("0.0%", "5 MiB"), ("100.0%", "8.00 GiB")];
    for (cpu, memory) in series {
        view.set_reading(CurveReading {
            stamp: "12:23:54".into(),
            cpu: cpu.into(),
            memory: memory.into(),
            ..Default::default()
        });
        view.set_process(ProcessPanel {
            label: "Editor".into(),
            cpu: cpu.into(),
            memory: memory.into(),
            ..Default::default()
        });
        for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
            let (frame, w) = d.glass_frame(scale, percent);
            // An eliding Text can drop its entire line if the font metrics exceed
            // the available height. Check only the value, not its surrounding title.
            assert_daylight_text(
                &frame,
                w,
                scale,
                &[
                    ("CPU cursor", 105., 176., 81.),
                    ("Memory cursor", 105., 176., 147.),
                    ("process CPU", 31., 119., 252.),
                    ("process memory", 173., 272., 252.),
                ],
            );
        }
    }
}

#[test]
fn opacity_presets_are_independent_and_fallback_keeps_the_saved_value() {
    let d = Desktop::new();
    d.ui.set_supports_alpha(true);
    d.ui.invoke_open_settings();
    d.click(120., 131.);
    let theme = d.ui.global::<Theme>();
    d.click(134., 194.);
    assert_eq!(theme.get_panel_opacity(), 0.62);
    d.ui.invoke_change_theme(ThemeMode::Light);
    d.advance(200);
    d.click(175., 194.);
    assert_eq!(theme.get_panel_opacity(), 0.86);
    d.ui.set_supports_alpha(false);
    d.draw();
    d.click(216., 194.);
    assert_eq!(theme.get_panel_opacity(), 0.96);
    assert_eq!(d.config().light_window_opacity, 0.96);
    assert_eq!(d.config().window_opacity, 0.62);
}

#[test]
fn watched_rows_follow_the_clicked_identity_hide_sensitive_fields_and_limit_to_three() {
    let d = Desktop::new();
    d.session.clock.stop();
    d.ui.set_animate_drawer(false);
    d.ui.set_drawer_key("memory".into());
    let names: Vec<_> = ["Editor (2)", "Server", "Another", "Fourth"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    d.session.follows.borrow_mut().groups = names.clone();
    d.session.update_rows(
        names
            .iter()
            .map(|n| DetailRow {
                label: n.as_str().into(),
                value: "4 MiB".into(),
            })
            .collect(),
    );
    d.ui.set_detail_status("".into());
    let view = d.ui.global::<Inspection>();
    d.draw();
    d.click(53., 219.);
    d.session.follows.borrow_mut().groups.swap(0, 1);
    d.advance(200);
    assert_eq!(view.get_process().label, "Editor (2)");
    d.draw();
    assert_eq!(d.ui.get_frame_height(), 504.);
    d.click(260., 182.);
    assert!(view.get_process().pinned);
    d.key(platform::Key::Escape);
    assert!(view.get_process().label.is_empty());
    d.session.follows.borrow_mut().groups = names.clone();
    for row in 1..4 {
        view.invoke_pick(row, false, false);
        d.advance(350);
        view.invoke_watch("pin".into(), -1);
        assert_eq!(view.get_process().pinned, row != 3);
        view.invoke_watch("back".into(), -1);
    }
    assert_eq!(d.config().watched_apps, names[..3]);
    assert_eq!(view.get_pins().row_count(), 3);
    view.invoke_watch("select".into(), 1);
    assert_eq!(view.get_process().label, "Server");
    d.ui.invoke_toggle_mask();
    assert_eq!(view.get_pins().row_count(), 0);
    assert_eq!(view.get_process().label, "");
    assert!(d.session.watch_targets(&d.ui).is_empty());
    view.invoke_pick(0, false, false);
    d.advance(450);
    assert_eq!(view.get_process().label, "");
    d.ui.invoke_toggle_mask();
    d.ui.invoke_activate("memory".into());
    assert!(d.session.watch_targets(&d.ui).is_empty());
    assert_eq!(view.get_pins().row_count(), 0);
}

#[test]
fn storage_navigates_cached_entries_and_stop_does_not_write_nested_history() {
    let d = Desktop::new();
    d.session.clock.stop();
    let history = d.dir.join("disk-history.json");
    let before = std::fs::read(&history).ok();
    let folder = collectors::storage::root().join("sample folder");
    let label = DetailRow {
        label: "/sample folder   +2 MiB".into(),
        value: "1.5 GiB".into(),
    };
    d.session.browser.borrow_mut().current.rows = Some(vec![label.clone()]);
    d.session.browser.borrow_mut().current.entries = vec![folder.clone()];
    d.ui.invoke_activate("storage".into());
    d.draw();
    let inspect = d.ui.global::<Inspection>();
    d.click(81., 286.);
    d.advance(200);
    assert_eq!(inspect.get_directory().as_str(), folder.to_string_lossy());
    assert!(d.ui.get_loading());
    d.click(275., 246.);
    assert!(!d.ui.get_loading());
    d.session.pause_view(&d.ui);
    d.session.refresh(&d.ui, Refresh::View);
    assert!(!d.ui.get_loading(), "resume must respect a manual stop");
    assert!(d.ui.get_detail_status().contains("Stopped"));
    d.key(platform::Key::Escape);
    assert!(inspect.get_directory().is_empty());
    assert_eq!(d.ui.get_detail_labels().row_data(0), Some(label.label));
    assert_eq!(std::fs::read(&history).ok(), before);
    inspect.invoke_pick(0, false, false);
    d.ui.invoke_toggle_mask();
    d.advance(350);
    assert!(inspect.get_directory().is_empty());
}

#[test]
fn remote_review_modes_are_read_only_mutually_exclusive_and_keep_drawer_generation() {
    let d = Desktop::new();
    d.ui.invoke_open_vps();
    let key = format!("fixture-{}", std::process::id());
    assert_eq!(
        d.ui.invoke_configure_host(
            0,
            "Example".into(),
            "127.0.0.1:1".into(),
            true,
            key.into(),
            "".into(),
            false
        ),
        ""
    );
    d.ui.invoke_select_host(1);
    d.advance(200);
    let review = d.ui.global::<HostReview>();
    let generation = d.session.workers.current();
    d.click(132., 85.);
    assert_eq!(review.get_mode(), ReviewMode::Resources);
    assert_eq!(d.ui.get_frame_height(), 516.);
    d.draw();
    d.click(95., 113.);
    assert_eq!(review.get_metric(), 1);
    d.click(263., 113.);
    assert_eq!(review.get_span(), 2);
    d.click(148., 228.);
    assert_eq!(review.get_mode(), ReviewMode::Diagnosis);
    assert!(!review.get_diagnosis().title.is_empty());
    assert_eq!(d.session.workers.current(), generation);
    d.ui.invoke_change_theme(ThemeMode::Light);
    for (scale, percent) in [(0.85, 85), (1., 100), (1.7, 85), (2., 100)] {
        let (frame, w) = d.glass_frame(scale, percent);
        assert_daylight_text(
            &frame,
            w,
            scale,
            &[
                ("diagnosis title", 41., 180., 115.),
                ("diagnosis reason", 24., 226., 147.),
                ("diagnosis action", 32., 242., 190.),
            ],
        );
    }
    d.ui.invoke_activate("memory".into());
    assert_eq!(d.ui.get_trend_host(), 0);
    assert!(d.session.watch_targets(&d.ui).is_empty());
    d.ui.global::<Inspection>().invoke_pick(0, false, false);
    d.advance(350);
    assert!(d.ui.global::<Inspection>().get_process().label.is_empty());
    d.ui.invoke_host_action(1, "resources".into());
    assert!(d.ui.get_drawer_key().is_empty());
    d.ui.invoke_host_action(1, "events".into());
    assert_eq!(d.ui.get_event_host(), 1);
    assert_eq!(d.ui.get_trend_host(), 0);
}

#[test]
fn failed_restart_rolls_back_outside_the_gui_loop_and_unblocks_input() {
    let d = Desktop::new();
    d.ui.invoke_open_settings();
    d.session.installing_update.set(true);
    let exe = d.dir.join("dummy");
    std::fs::write(&exe, "old").unwrap();
    let file = tempfile::NamedTempFile::new_in(&d.dir).unwrap();
    d.session
        .update_tx
        .send((
            d.ui.get_github_repo().to_string(),
            Ok(UpdateReply::Downloaded(
                update::Staged::Binary(file),
                exe.clone(),
            )),
        ))
        .unwrap();
    d.ui.invoke_update_ready();
    assert!(d.ui.get_installing() && d.ui.get_updating());
    d.ui.invoke_repo_change("other/repository".into());
    assert_eq!(d.ui.get_github_repo(), "1137725141/pulse_pad");
    d.draw();
    let deadline = Instant::now() + Duration::from_secs(2);
    while d.ui.get_installing() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        d.ui.invoke_update_ready();
    }
    assert!(!d.ui.get_installing() && !d.ui.get_updating());
    assert!(d.ui.get_update_status().contains("changed"));
    assert_eq!(std::fs::read(&exe).unwrap(), b"old");
}

#[cfg(windows)]
#[test]
fn windows_network_shows_interface_totals_and_week_without_app_tracking() {
    let d = Desktop::new();
    d.click(120., 270.);
    d.draw();
    assert!(d.ui.get_app_traffic().totals_only);
    d.click(53., 312.);
    d.draw();
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::Week);
    d.click(53., 312.);
    d.click(43., 340.);
    assert_eq!(d.ui.get_app_traffic().period, TrafficPeriod::Closed);
}
