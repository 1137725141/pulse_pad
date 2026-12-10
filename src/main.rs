mod collectors;
mod config;
mod memo;
mod monitor;
mod renderer;

use collectors::{Detail, Workers};
use config::{Config, CARDS};
use memo::Memo;
use monitor::Monitor;
use slint::winit_030::{winit, WinitWindowAccessor, WinitWindowEventResult as EventResult};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

slint::include_modules!();

struct Session {
    ui: slint::Weak<App>,
    dir: PathBuf,
    cfg: RefCell<Config>,
    memo: RefCell<Memo>,
    monitor: RefCell<Monitor>,
    cards: Rc<VecModel<CardData>>,
    workers: Workers,
    disk_cache: RefCell<Option<Vec<DetailRow>>>,
    busy: Cell<bool>,
    occluded: Cell<bool>,
    paused: Cell<bool>,
    dirty: Cell<bool>,
    config_dirty: Cell<bool>,
    clock: Timer,
    saver: Timer,
}

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(rows)).into()
}

impl Session {
    fn new(ui: &App, dir: PathBuf, cfg: Config, memo: Memo) -> io::Result<Rc<Self>> {
        let weak = ui.as_weak();
        let workers = Workers::new(move || {
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_worker_ready());
        })?;
        Ok(Rc::new(Self {
            ui: ui.as_weak(),
            dir,
            cfg: RefCell::new(cfg),
            memo: RefCell::new(memo),
            monitor: RefCell::new(Monitor::new(ui)),
            cards: Default::default(),
            workers,
            disk_cache: Default::default(),
            busy: Cell::new(false),
            paused: Cell::new(false),
            occluded: Cell::new(false),
            dirty: Cell::new(false),
            config_dirty: Cell::new(false),
            clock: Timer::default(),
            saver: Timer::default(),
        }))
    }

    fn render_cards(&self, ui: &App) {
        let cfg = self.cfg.borrow();
        let monitor = self.monitor.borrow();
        let mut count = 0;
        for name in &cfg.order {
            let shown = !cfg.hidden.contains(name);
            if !ui.get_editing() && !shown {
                continue;
            }
            let Some(idx) = CARDS.iter().position(|id| *id == name.as_str()) else {
                continue;
            };
            let mut card = monitor.cards[idx].clone();
            card.shown = shown;
            if count < self.cards.row_count() {
                self.cards.set_row_data(count, card);
            } else {
                self.cards.push(card);
            }
            count += 1;
        }
        while self.cards.row_count() > count {
            self.cards.remove(self.cards.row_count() - 1);
        }
        if ui.get_editing() {
            ui.set_interfaces(model(monitor.interfaces(&cfg)));
        }
        if ui.get_drawer_key().as_str() == "network" {
            let rows = monitor.network_rows(&cfg);
            ui.set_detail_status(if rows.is_empty() {
                "无可见接口".into()
            } else {
                "".into()
            });
            ui.set_rows(model(rows));
        }
    }

    fn render_tasks(&self, ui: &App) {
        let memo = self.memo.borrow();
        let rows = memo
            .display_order()
            .into_iter()
            .map(|i| {
                let t = &memo.tasks[i];
                TaskRow {
                    index_key: i as i32,
                    title: t.text.clone().into(),
                    starred: t.starred,
                    done: t.done,
                }
            })
            .collect();
        ui.set_tasks(model(rows));
    }

    fn cancel(&self, ui: &App) {
        self.workers.cancel();
        self.busy.set(false);
        ui.set_loading(false);
    }

    fn reset_drawer(&self, ui: &App) {
        self.cancel(ui);
        ui.set_drawer_key("".into());
        ui.set_rows(Default::default());
        ui.set_detail_status("".into());
    }

    fn pause(&self, ui: &App) {
        if !self.paused.replace(true) {
            self.cancel(ui);
            self.monitor.borrow_mut().pause();
        }
    }

    fn request(&self, ui: &App) {
        if self.paused.get() || self.busy.get() {
            return;
        }
        let Some(kind) = monitor::detail(ui.get_drawer_key().as_str()) else {
            return;
        };
        if kind == Detail::Storage {
            if let Some(cache) = self.disk_cache.borrow().as_ref() {
                if ui.get_rows().row_count() == 0 {
                    ui.set_detail_status(if cache.is_empty() {
                        "无可读目录".into()
                    } else {
                        "".into()
                    });
                    ui.set_rows(model(cache.clone()));
                }
                return;
            }
            ui.set_detail_status("正在统计根目录…".into());
        }
        if self.workers.request(kind) {
            self.busy.set(true);
            ui.set_loading(true);
        }
    }

    fn deliver(&self, ui: &App) {
        for reply in self.workers.replies.try_iter() {
            if reply.generation != self.workers.current() {
                continue;
            }
            self.busy.set(false);
            ui.set_loading(false);
            let Some(rows) = reply.rows else {
                ui.set_detail_status("无法读取".into());
                continue;
            };
            let rows = monitor::format_rows(reply.detail, rows);
            if reply.detail == Detail::Storage {
                self.disk_cache.replace(Some(rows.clone()));
            }
            let status = match (rows.is_empty(), reply.detail) {
                (true, Detail::Cpu) => "等待下一次采样…",
                (true, _) => "暂无可读数据",
                _ => "",
            };
            ui.set_detail_status(status.into());
            ui.set_rows(model(rows));
        }
    }

    fn tick(&self, ui: &App) {
        let invisible = ui
            .window()
            .with_winit_window(|w| w.is_minimized() == Some(true) || w.is_visible() == Some(false))
            .unwrap_or(false);
        if ui.get_pad() || self.occluded.get() || invisible {
            self.pause(ui);
            return;
        }
        let resumed = self.paused.replace(false);
        self.monitor
            .borrow_mut()
            .tick(ui, &self.cfg.borrow(), ui.get_editing(), Instant::now());
        self.render_cards(ui);
        if resumed || ui.get_drawer_key().as_str() != "storage" {
            self.request(ui);
        }
    }

    fn start_clock(self: &Rc<Self>, ui: &App) {
        self.clock.stop();
        if ui.get_pad() {
            self.pause(ui);
            return;
        }
        let delay = Duration::from_secs(self.cfg.borrow().refresh_seconds);
        let weak = Rc::downgrade(self);
        self.clock.start(TimerMode::Repeated, delay, move || {
            if let Some(s) = weak.upgrade() {
                if let Some(ui) = s.ui.upgrade() {
                    s.tick(&ui);
                }
            }
        });
        self.tick(ui);
    }

    fn toggle_drawer(&self, ui: &App, key: &str) {
        if ui.get_pad() || ui.get_editing() {
            return;
        }
        let closing = ui.get_drawer_key().as_str() == key;
        self.reset_drawer(ui);
        if !closing {
            ui.set_drawer_key(key.into());
            ui.set_detail_status("正在采样…".into());
            if key == "network" {
                self.render_cards(ui);
            } else {
                self.request(ui);
            }
        }
    }

    fn save_config(&self, ui: &App) -> bool {
        let result = toml::to_string_pretty(&*self.cfg.borrow())
            .map_err(config::invalid)
            .and_then(|s| config::atomic_write(&self.dir.join("config.toml"), s.as_bytes()));
        self.config_dirty.set(result.is_err());
        self.report(ui, result, "配置已保存")
    }

    fn report(&self, ui: &App, result: io::Result<()>, success: &str) -> bool {
        match result {
            Ok(()) => {
                ui.set_status(success.into());
                true
            }
            Err(e) => {
                eprintln!("PulsePad: {e}");
                ui.set_status("保存失败".into());
                false
            }
        }
    }

    fn save_memo(&self, ui: &App) -> bool {
        if !self.dirty.get() {
            return true;
        }
        let result = self.memo.borrow().save(&self.dir.join("memos.json"));
        self.dirty.set(result.is_err());
        self.report(ui, result, "已保存")
    }

    fn schedule_save(self: &Rc<Self>, ui: &App) {
        self.dirty.set(true);
        ui.set_status("保存中…".into());
        let weak = Rc::downgrade(self);
        self.saver.start(
            TimerMode::SingleShot,
            Duration::from_millis(500),
            move || {
                if let Some(s) = weak.upgrade() {
                    if let Some(ui) = s.ui.upgrade() {
                        s.save_memo(&ui);
                    }
                }
            },
        );
    }

    fn flush(&self, ui: &App) -> bool {
        self.saver.stop();
        let memo_ok = self.save_memo(ui);
        let config_ok = !self.config_dirty.get() || self.save_config(ui);
        memo_ok && config_ok
    }

    fn page(self: &Rc<Self>, ui: &App, pad: bool) {
        if ui.get_pad() == pad {
            return;
        }
        if self.config_dirty.get() && !self.save_config(ui) {
            return;
        }
        self.reset_drawer(ui);
        ui.set_editing(false);
        ui.set_pad(pad);
        ui.set_status("".into());
        self.start_clock(ui);
    }

    fn edit(&self, ui: &App) {
        let entering = !ui.get_editing();
        if !ui.get_pad() && !entering && self.config_dirty.get() && !self.save_config(ui) {
            return;
        }
        self.reset_drawer(ui);
        ui.set_editing(entering);
        if !ui.get_pad() {
            self.tick(ui);
        }
    }

    fn set_interval(&self, ui: &App) {
        ui.set_interval(format!("{}s", self.cfg.borrow().refresh_seconds).into());
    }

    fn task_action(self: &Rc<Self>, ui: &App, idx: i32, action: &str) {
        let mut memo = self.memo.borrow_mut();
        let Some(task) = memo.tasks.get_mut(idx as usize) else {
            return;
        };
        match action {
            "done" => task.done = !task.done,
            "star" => task.starred = !task.starred,
            "delete" if ui.get_editing() => {
                memo.tasks.remove(idx as usize);
            }
            _ => return,
        }
        drop(memo);
        self.render_tasks(ui);
        self.schedule_save(ui);
    }

    fn connect(self: &Rc<Self>, ui: &App) {
        // Each callback only holds a weak reference to the session. A closed
        // window can consequently release its timers, models and worker queues.
        macro_rules! bind {
            ($method:ident, |$s:ident, $w:ident $(, $arg:ident)*| $body:block) => {{
                let weak = Rc::downgrade(self);
                ui.$method(move |$($arg),*| {
                    if let Some($s) = weak.upgrade() {
                        if let Some($w) = $s.ui.upgrade() { $body }
                    }
                });
            }};
        }
        let window = ui.as_weak();
        ui.on_resize_frame(move |height| {
            if let Some(ui) = window.upgrade() {
                ui.window().set_size(slint::LogicalSize::new(320., height));
            }
        });
        bind!(on_page, |s, w, pad| {
            s.page(&w, pad);
        });
        bind!(on_edit, |s, w| {
            s.edit(&w);
        });
        bind!(on_activate, |s, w, key| {
            s.toggle_drawer(&w, key.as_str());
        });
        bind!(on_refresh, |s, w| {
            if w.get_drawer_key().as_str() == "storage" && !s.busy.get() {
                s.disk_cache.replace(None);
                w.set_rows(Default::default());
                s.request(&w);
            }
        });
        bind!(on_worker_ready, |s, w| {
            s.deliver(&w);
        });
        bind!(on_toggle, |s, w, key| {
            s.cfg.borrow_mut().toggle(key.as_str());
            s.config_dirty.set(true);
            s.render_cards(&w);
        });
        bind!(on_shift, |s, w, key, dir| {
            s.cfg.borrow_mut().shift(key.as_str(), dir);
            s.config_dirty.set(true);
            s.render_cards(&w);
        });
        bind!(on_interface_toggle, |s, w, name| {
            let mut cfg = s.cfg.borrow_mut();
            let shown = cfg.network.visible(name.as_str());
            cfg.network.overrides.insert(name.to_string(), !shown);
            drop(cfg);
            s.config_dirty.set(true);
            s.render_cards(&w);
        });
        bind!(on_frequency, |s, w| {
            let current = s.cfg.borrow().refresh_seconds;
            s.cfg.borrow_mut().refresh_seconds = if current == 1 { 2 } else { 1 };
            s.set_interval(&w);
            s.save_config(&w);
            s.start_clock(&w);
        });
        bind!(on_pin, |s, w| {
            s.cfg.borrow_mut().pinned = !w.get_pinned();
            w.set_pinned(s.cfg.borrow().pinned);
            s.save_config(&w);
        });
        bind!(on_drag, |s, w| {
            if s.cfg.borrow().frameless {
                w.window().with_winit_window(|win| {
                    let _ = win.drag_window();
                });
            }
        });
        bind!(on_add, |s, w, text| {
            if s.memo.borrow_mut().add(text.as_str()) {
                w.set_draft("".into());
                s.render_tasks(&w);
                s.schedule_save(&w);
            }
        });
        bind!(on_task_action, |s, w, i, action| {
            s.task_action(&w, i, action.as_str());
        });
        bind!(on_clear_done, |s, w| {
            if w.get_editing() {
                s.memo.borrow_mut().tasks.retain(|t| !t.done);
                s.render_tasks(&w);
                s.schedule_save(&w);
            }
        });
        bind!(on_changed_text, |s, w, text| {
            s.memo.borrow_mut().scratch = text.to_string();
            s.schedule_save(&w);
        });
        bind!(on_close_app, |s, w| {
            if s.flush(&w) {
                let _ = slint::quit_event_loop();
            }
        });
        let weak = Rc::downgrade(self);
        ui.window().on_close_requested(move || {
            if let Some(s) = weak.upgrade() {
                if let Some(w) = s.ui.upgrade() {
                    if !s.flush(&w) {
                        return slint::CloseRequestResponse::KeepWindowShown;
                    }
                }
            }
            slint::CloseRequestResponse::HideWindow
        });
        let weak = Rc::downgrade(self);
        let mut ctrl = false;
        // Winit can defer native window creation until the event loop starts.
        let mut probe_glass = true;
        ui.window().on_winit_window_event(move |window, event| {
            use winit::{
                event::{ElementState, WindowEvent},
                keyboard::Key,
            };
            match event {
                WindowEvent::RedrawRequested if probe_glass => {
                    if let Some(alpha) = window.with_winit_window(renderer::supports_alpha) {
                        probe_glass = false;
                        if let Some(ui) = weak.upgrade().and_then(|s| s.ui.upgrade()) {
                            ui.set_supports_alpha(alpha);
                        }
                    }
                }
                WindowEvent::ModifiersChanged(m) => ctrl = m.state().control_key(),
                WindowEvent::Focused(false) => ctrl = false,
                WindowEvent::KeyboardInput { event, .. }
                    if ctrl && event.state == ElementState::Pressed =>
                {
                    if let Key::Character(ch) = &event.logical_key {
                        if let Some(s) = weak.upgrade() {
                            if let Some(w) = s.ui.upgrade() {
                                let action = match ch.as_str() {
                                    "1" => Some(false),
                                    "2" => Some(true),
                                    "w" | "W" => None,
                                    _ => return EventResult::Propagate,
                                };
                                let _ = w.as_weak().upgrade_in_event_loop(move |w| {
                                    if let Some(pad) = action {
                                        w.invoke_page(pad);
                                    } else {
                                        w.invoke_close_app();
                                    }
                                });
                                return EventResult::PreventDefault;
                            }
                        }
                    }
                }
                WindowEvent::Occluded(hidden) => {
                    if let Some(s) = weak.upgrade() {
                        s.occluded.set(*hidden);
                        if *hidden {
                            if let Some(w) = s.ui.upgrade() {
                                s.pause(&w);
                            }
                        }
                    }
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }
}

fn load(dir: &Path) -> io::Result<(Config, Memo)> {
    let mut cfg: Config = config::read(&dir.join("config.toml"), |s| {
        toml::from_str(s).map_err(config::invalid)
    })?;
    cfg.normalize();
    let memo = config::read(&dir.join("memos.json"), |s| {
        serde_json::from_str(s).map_err(config::invalid)
    })?;
    Ok((cfg, memo))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = config::directory()?;
    let (cfg, memo) = load(&dir)?;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let ui = App::new()?;
    renderer::notes_font::register(ui.window());
    ui.set_window_opacity(cfg.window_opacity);
    ui.set_pinned(cfg.pinned);
    ui.set_frameless(cfg.frameless);
    ui.set_scratch(memo.scratch.as_str().into());
    let s = Session::new(&ui, dir, cfg, memo)?;
    ui.set_cards(s.cards.clone().into());
    s.set_interval(&ui);
    s.render_tasks(&ui);
    s.render_cards(&ui);
    if !s.dir.join("config.toml").exists() && s.save_config(&ui) {
        ui.set_status("".into());
    }
    ui.show()?;
    s.connect(&ui);
    s.start_clock(&ui);
    slint::run_event_loop()?;
    s.cancel(&ui);
    if !s.flush(&ui) {
        return Err("PulsePad could not save changes".into());
    }
    Ok(())
}
