use crate::i18n::tr;
#[macro_use]
mod i18n;
mod about;
mod agent;
mod appearance;
#[cfg(test)]
#[path = "../build_support.rs"]
mod build_support;
mod collectors;
mod config;
mod desktop;
mod desktop_session;
mod desktop_state;
mod focus;
mod insights;
mod inspection;
mod memo;
mod memo_page;
mod memo_tools;
mod monitor;
mod platform;
mod positioning;
mod power;
mod probes;
mod process_control;
mod remote;
mod renderer;
mod repository;
#[cfg_attr(windows, path = "platform/windows_instance.rs")]
mod singleton;
mod traffic_view;
mod update;
mod watch_view;
mod window_geometry;

use collectors::{Detail, Workers};
use config::{Config, CARDS};
use memo::Memo;
use monitor::{CardRows, Monitor};
use slint::winit_030::{winit, WinitWindowAccessor, WinitWindowEventResult as EventResult};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

slint::include_modules!();

enum UpdateReply {
    Progress(update::Status),
    Checked(Option<update::Available>),
    Downloaded(update::Staged, PathBuf),
    Installed,
}
type UpdateResult = (String, Result<UpdateReply, update::Status>);

const HIDDEN_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Refresh {
    Timer,
    View,
    OpenCpu,
}

struct Session {
    sampler: RefCell<collectors::summary::Sampler>,
    selected: Cell<usize>,
    hosts: RefCell<Vec<remote::Host>>,
    journal: RefCell<remote::Journal>,
    host_rows: Rc<VecModel<ServerRow>>,
    probes: RefCell<probes::Checks>,
    focus: RefCell<focus::Focus>,
    focus_clock: Timer,
    instance: RefCell<Option<singleton::Instance>>,
    desktop: RefCell<Option<desktop::Desktop>>,
    deadline_timer: Timer,
    last_day: Cell<Option<u32>>,
    locked: Cell<bool>,
    #[cfg(target_os = "macos")]
    pasteboard_timer: Timer,
    #[cfg(target_os = "macos")]
    pasteboard_fast: Cell<Option<Instant>>,
    clipboard: RefCell<desktop_state::ClipboardHistory>,
    next_due: Cell<Option<u64>>,
    undo: RefCell<Vec<(u64, memo::NoteItem)>>,
    undo_serial: Cell<u64>,
    confirmation: RefCell<desktop_state::Confirmation>,
    identities: RefCell<Vec<desktop_state::ProcessIdentity>>,
    confirm_timer: Timer,
    feedback_timer: Timer,
    alert_timer: Timer,
    alerts: RefCell<desktop_state::Alerts>,
    ui: slint::Weak<App>,
    dir: PathBuf,
    autostart_file: PathBuf,
    cfg: RefCell<Config>,
    memo: RefCell<Memo>,
    memo_history: RefCell<memo::backups::History>,
    monitor: RefCell<Monitor>,
    gpu: RefCell<platform::graphics::Monitor>,
    cards: Rc<VecModel<CardSlot>>,
    readings: Rc<CardRows<CardData>>,
    values: Rc<CardRows<CardValues>>,
    charts: Rc<CardRows<slint::Image>>,
    detail_labels: Rc<VecModel<slint::SharedString>>,
    detail_values: Rc<VecModel<slint::SharedString>>,
    detail_pids: Rc<VecModel<i32>>,
    workers: Workers,
    cpu_cache: RefCell<Option<(Vec<DetailRow>, Vec<DetailRow>)>>,
    update_tag: RefCell<Option<update::Available>>,
    update_status: RefCell<update::Status>,
    installing_update: Cell<bool>,
    cancel_update: std::sync::Arc<std::sync::atomic::AtomicBool>,
    cached_update: RefCell<Option<(update::Staged, PathBuf)>>,
    running_image: update::Image,
    update_tx: std::sync::mpsc::Sender<UpdateResult>,
    update_rx: std::sync::mpsc::Receiver<UpdateResult>,
    disk: RefCell<insights::Disk>,
    snapshots: RefCell<insights::Snapshots>,
    browser: RefCell<inspection::Browser>,
    follows: RefCell<watch_view::Follows>,
    click_timer: Timer,
    cursor: Cell<Option<(i32, f32)>>,
    busy: Cell<bool>,
    occluded: Cell<bool>,
    view_paused: Cell<bool>,
    note_index: Cell<Option<usize>>,
    note_pending: Cell<bool>,
    note_saved_here: Cell<bool>,
    copy_timer: Timer,
    dirty: Cell<bool>,
    config_dirty: Cell<bool>,
    config_saver: Timer,
    tray_value: Cell<Option<u8>>,
    position: positioning::Position,
    system_light: Cell<bool>,
    power: RefCell<power::Power>,
    clock: Timer,
    saver: Timer,
}

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(rows)).into()
}

// Keep delegate instances (and their layout/input state) across samples.
fn update_row<T: Clone + PartialEq + 'static>(model: &VecModel<T>, i: usize, value: T) {
    match model.row_data(i) {
        None => model.push(value),
        Some(old) if old != value => model.set_row_data(i, value),
        _ => {}
    }
}

fn update_rows_in_place<T: Clone + PartialEq + 'static>(
    model: &VecModel<T>,
    rows: impl ExactSizeIterator<Item = T>,
) {
    let len = rows.len();
    for (i, row) in rows.enumerate() {
        update_row(model, i, row);
    }
    while model.row_count() > len {
        model.remove(model.row_count() - 1);
    }
}

impl Session {
    fn new(
        ui: &App,
        dir: PathBuf,
        autostart_file: PathBuf,
        cfg: Config,
        memo: Memo,
    ) -> io::Result<Rc<Self>> {
        let weak = ui.as_weak();
        let workers = Workers::new(move || {
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_worker_ready());
        })?;
        let (update_tx, update_rx) = std::sync::mpsc::channel();
        let mut sampler = collectors::summary::Sampler::default();
        sampler.track(Some(dir.join("traffic.json")));
        if let Some(tracker) = &mut sampler.traffic {
            tracker.start_desktop();
        }
        Ok(Rc::new(Self {
            tray_value: Default::default(),
            position: Default::default(),
            system_light: Cell::new(false),
            power: Default::default(),
            sampler: RefCell::new(sampler),
            disk: RefCell::new(insights::Disk::open(&dir)),
            snapshots: Default::default(),
            follows: RefCell::new(watch_view::Follows::new(&cfg.watched_apps)),
            selected: Cell::new(0),
            host_rows: Default::default(),
            journal: RefCell::new(remote::Journal::open(&dir, &cfg.remote_hosts)),
            hosts: RefCell::new(
                cfg.remote_hosts
                    .iter()
                    .take(remote::LIMIT)
                    .map(remote::Host::new)
                    .collect(),
            ),
            probes: Default::default(),
            focus: RefCell::new(focus::Focus::new(cfg.focus_minutes)),
            focus_clock: Timer::default(),
            instance: Default::default(),
            desktop: Default::default(),
            deadline_timer: Default::default(),
            last_day: Default::default(),
            locked: Default::default(),
            #[cfg(target_os = "macos")]
            pasteboard_timer: Default::default(),
            #[cfg(target_os = "macos")]
            pasteboard_fast: Default::default(),
            clipboard: Default::default(),
            next_due: Cell::new(None),
            undo: Default::default(),
            undo_serial: Cell::new(0),
            confirmation: Default::default(),
            identities: Default::default(),
            confirm_timer: Timer::default(),
            feedback_timer: Timer::default(),
            alert_timer: Timer::default(),
            alerts: Default::default(),
            ui: ui.as_weak(),
            dir,
            autostart_file,
            cfg: RefCell::new(cfg),
            memo: RefCell::new(memo),
            memo_history: Default::default(),
            monitor: RefCell::new(Monitor::new(ui)),
            gpu: Default::default(),
            cards: Default::default(),
            readings: Default::default(),
            values: Default::default(),
            charts: Default::default(),
            detail_labels: Default::default(),
            detail_values: Default::default(),
            detail_pids: Default::default(),
            workers,
            cpu_cache: Default::default(),
            update_tag: Default::default(),
            update_status: RefCell::new("".into()),
            installing_update: Cell::new(false),
            cancel_update: Default::default(),
            cached_update: Default::default(),
            running_image: update::identity(&std::env::current_exe()?)?,
            update_tx,
            update_rx,
            browser: Default::default(),
            click_timer: Default::default(),
            cursor: Default::default(),
            busy: Cell::new(false),
            view_paused: Cell::new(false),
            occluded: Cell::new(false),
            note_index: Cell::new(None),
            note_pending: Cell::new(false),
            note_saved_here: Cell::new(false),
            copy_timer: Timer::default(),
            dirty: Cell::new(false),
            config_dirty: Cell::new(false),
            config_saver: Timer::default(),
            clock: Timer::default(),
            saver: Timer::default(),
        }))
    }

    fn render_cards(&self, ui: &App) {
        let cfg = self.cfg.borrow();
        let local = self.monitor.borrow();
        let hosts = self.hosts.borrow();
        let monitor = if self.selected.get() == 0 || ui.get_settings() {
            &*local
        } else {
            hosts[self.selected.get() - 1].monitor.as_ref().unwrap()
        };
        self.update_cursor(ui, monitor);
        let drawer = ui.get_drawer_key();
        if matches!(drawer.as_str(), "cpu" | "memory") {
            let peak = monitor.peak(drawer == "memory");
            if ui.get_peak_label().as_str() != peak {
                ui.set_peak_label(peak.into());
            }
        }
        if drawer == "cpu" || ui.get_settings() {
            let battery = self.power.borrow();
            for (i, label) in battery.labels.iter().enumerate() {
                if i == 0 && ui.get_battery().as_str() != label {
                    ui.set_battery(label.as_str().into());
                }
                if i == 1 && ui.get_battery_health().as_str() != label {
                    ui.set_battery_health(label.as_str().into());
                }
            }
        }
        if drawer == "network" {
            ui.set_uptime(
                monitor
                    .latest
                    .uptime_secs
                    .map(collectors::traffic::uptime_label)
                    .unwrap_or_default()
                    .into(),
            );
        }
        if ui.get_memory_line().as_str() != monitor.memory_line {
            ui.set_memory_line(monitor.memory_line.as_str().into());
        }
        // Slint 1.12 keeps only three dirty rectangles. When both end cards
        // change, separate plots and labels can merge across the entire window.
        // Let each card group its own damage using its actual layout.
        let changing = |i: usize| {
            (ui.get_vps() || !cfg.hidden.iter().any(|key| key == CARDS[i]))
                && self.values.row_data(i).as_ref() != Some(&monitor.values[i])
        };
        ui.global::<Theme>()
            .set_batch_readings(changing(0) && changing(3));
        // Slot geometry depends only on card identity/order. Image updates can
        // invalidate the small plot without invalidating the card layout.
        for (i, reading) in monitor.cards.iter().enumerate() {
            let mut reading = reading.clone();
            if cfg.privacy_mask && CARDS[i] == "network" {
                reading.badge = Default::default();
            }
            self.readings.set_row_data(i, reading);
            self.values.set_row_data(i, monitor.values[i].clone());
            let chart = &monitor.charts[i];
            // Slint 1.12 compares two empty images as unequal.
            if chart.size().width != 0
                || self
                    .charts
                    .row_data(i)
                    .is_none_or(|old| old.size().width != 0)
            {
                self.charts.set_row_data(i, chart.clone());
            }
        }
        let settings = ui.get_settings();
        let remote = ui.get_vps() && !settings;
        let mut count = 0;
        let mut visible = 0;
        let mut cpu_memory_only = true;
        for name in &cfg.order {
            if name == "gpu" && (remote || !ui.get_has_discrete_gpu()) {
                continue;
            }
            let shown = remote || !cfg.hidden.contains(name);
            if !settings && !shown {
                continue;
            }
            let Some(idx) = CARDS.iter().position(|id| *id == name.as_str()) else {
                continue;
            };
            if settings && shown {
                visible += 1;
                cpu_memory_only &= matches!(name.as_str(), "cpu" | "memory");
            }
            let card = CardSlot {
                key: name.as_str().into(),
                index: idx as i32,
                shown,
            };
            update_row(&self.cards, count, card);
            count += 1;
        }
        while self.cards.row_count() > count {
            self.cards.remove(self.cards.row_count() - 1);
        }
        if settings {
            ui.set_visible_card_count(visible);
            ui.set_cpu_memory_only(visible == 2 && cpu_memory_only);
            let interfaces = if cfg.privacy_mask {
                Vec::new()
            } else {
                monitor.interfaces(&cfg)
            };
            if !ui.get_interfaces().iter().eq(interfaces.iter().cloned()) {
                ui.set_interfaces(model(interfaces));
            }
        }
        if ui.get_drawer_key().as_str() == "network" {
            let remote = self.selected.get() != 0;
            let rows = monitor.network_rows(remote, cfg.privacy_mask);
            if !remote {
                self.render_traffic(ui, monitor, ui.get_app_traffic().period);
            }
            ui.set_detail_status(if rows.is_empty() {
                tr("net.none").into()
            } else {
                "".into()
            });
            self.update_rows(rows);
        }
    }

    fn app_traffic_view(&self, period: TrafficPeriod) {
        if let Some(tracker) = &mut self.sampler.borrow_mut().traffic {
            tracker.expand_apps(period.applications(), period.live());
        }
    }

    fn update_rows(&self, rows: Vec<DetailRow>) {
        let len = rows.len();
        for (i, row) in rows.into_iter().enumerate() {
            update_row(&self.detail_labels, i, row.label);
            update_row(&self.detail_values, i, row.value);
        }
        while self.detail_labels.row_count() > len {
            self.detail_labels
                .remove(self.detail_labels.row_count() - 1);
            self.detail_values
                .remove(self.detail_values.row_count() - 1);
        }
    }

    fn render_tasks(&self, ui: &App) {
        let memo = self.memo.borrow();
        self.publish_task_clock(ui, &memo);
        let rows = memo.display_order().into_iter().map(|i| {
            let t = &memo.tasks[i];
            TaskRow {
                index_key: i as i32,
                title: t.text.clone().into(),
                minutes: t.focused_minutes.min(i32::MAX as u32) as i32,
                starred: t.starred,
                due: t
                    .deadline()
                    .map(memo::reminder::label)
                    .unwrap_or_default()
                    .into(),
                done: t.done,
            }
        });
        self.next_due.set(
            memo.tasks
                .iter()
                .filter(|t| !t.done)
                .filter_map(|t| t.deadline())
                .min(),
        );
        self.arm_deadline(ui, memo::now());
        ui.set_completed(memo.tasks.iter().filter(|t| t.done).count() as i32);
        // Only the due labels may change on a locale switch. Keep the list
        // delegates (including any in-progress rename) when rows still match.
        let current = ui.get_tasks();
        if let Some(existing) = current.as_any().downcast_ref::<VecModel<TaskRow>>() {
            update_rows_in_place(existing, rows);
        } else {
            ui.set_tasks(model(rows.collect()));
        }
    }

    fn cancel(&self, ui: &App) {
        self.workers.cancel();
        self.busy.set(false);
        ui.set_loading(false);
    }

    fn reset_drawer(&self, ui: &App) {
        let gpu_open = ui.get_drawer_key() == "gpu";
        self.clear_cursor(ui);
        self.click_timer.stop();
        self.browser.borrow_mut().reset();
        ui.global::<Inspection>().set_directory(Default::default());
        self.app_traffic_view(TrafficPeriod::Closed);
        ui.set_app_traffic(Default::default());
        self.reset_confirmation(ui);
        self.identities.borrow_mut().clear();
        self.publish_pids(ui);
        self.cancel(ui);
        self.cpu_cache.take();
        ui.set_process_query("".into());
        ui.set_peak_label("".into());
        ui.set_health(model(Vec::new()));
        ui.set_drawer_key("".into());
        if gpu_open {
            self.refresh_gpu(ui, false);
        }
        self.follows.borrow_mut().interrupt();
        self.close_watch(ui);
        self.update_rows(Vec::new());
        ui.set_detail_status("".into());
    }

    fn pause_view(&self, ui: &App) {
        self.app_traffic_view(TrafficPeriod::Closed);
        if !self.view_paused.replace(true) {
            ui.set_drag_card(Default::default());
            self.gpu.borrow_mut().refresh(ui, false, false);
            self.clear_cursor(ui);
            self.follows.borrow_mut().interrupt();
            self.click_timer.stop();
            self.cancel(ui);
            if let Some(i) = self.selected.get().checked_sub(1) {
                let mut hosts = self.hosts.borrow_mut();
                hosts[i].pause();
            }
        }
    }

    fn request(&self, ui: &App) {
        if self.view_paused.get() || self.busy.get() {
            return;
        }
        let Some(kind) = monitor::detail(ui.get_drawer_key().as_str()) else {
            return;
        };
        if self.selected.get() != 0 {
            self.poll_hosts(ui, true, false);
            return;
        }
        if kind == Detail::Storage {
            if self.browser.borrow().stopped {
                return;
            }
            let m = self.monitor.borrow();
            if let Some(disk) = m.latest.storage {
                ui.set_disk_change(
                    self.disk
                        .borrow()
                        .label(m.latest.sampled_at, disk.available)
                        .into(),
                );
            }
            if let Some(cache) = self.browser.borrow().current.rows.as_ref() {
                if ui.get_detail_labels().row_count() == 0 {
                    ui.set_detail_status(if cache.is_empty() {
                        tr("folder.empty").into()
                    } else {
                        "".into()
                    });
                    self.update_rows(cache.clone());
                }
                return;
            }
            ui.set_detail_status(tr("folder.scanning").into());
        }
        if self.workers.request(
            kind,
            self.cfg.borrow().group_processes_by_app,
            ui.get_process_query().trim(),
            if kind == Detail::Storage {
                self.browser.borrow().current.path.clone()
            } else {
                PathBuf::new()
            },
            self.watch_targets(ui),
        ) {
            self.busy.set(true);
            ui.set_loading(kind == Detail::Storage);
        }
    }

    fn deliver(&self, ui: &App) {
        for reply in self.workers.replies.try_iter() {
            if reply.generation != self.workers.current() {
                continue;
            }
            self.busy.set(false);
            ui.set_loading(false);
            if reply.detail != Detail::Storage {
                self.render_cards(ui);
                if reply.query != ui.get_process_query().trim() {
                    continue;
                }
            }
            let Some(mut rows) = reply.rows else {
                ui.set_detail_status(tr("common.unreadable").into());
                continue;
            };
            if reply.detail != Detail::Storage {
                *self.identities.borrow_mut() = reply.identities;
                self.follows.borrow_mut().groups = reply.group_names;
                if !ui.get_masked() && !self.locked.get() {
                    self.follows.borrow_mut().accept(reply.watched);
                }
                self.render_watches(ui);
                self.publish_pids(ui);
            }
            if reply.detail == Detail::Storage {
                let mut browser = self.browser.borrow_mut();
                browser.current.entries = reply.directories;
                if browser.current.path == collectors::storage::root() {
                    self.disk.borrow_mut().compare(&mut rows);
                }
            }
            let mut rows = monitor::format_rows(reply.detail, rows);
            if reply.detail == Detail::Cpu {
                let individual = monitor::format_rows(Detail::Cpu, reply.individual);
                self.cpu_cache
                    .replace(Some((rows.clone(), individual.clone())));
                if !ui.get_grouped() {
                    rows = individual;
                }
            }
            if reply.detail == Detail::Storage {
                self.browser.borrow_mut().current.rows = Some(rows.clone());
            }
            let status = match (rows.is_empty(), reply.detail) {
                (true, _) if !reply.query.is_empty() => tr("search.no_names"),
                (true, Detail::Cpu) => tr("monitor.next"),
                (true, _) => tr("monitor.empty_data"),
                _ => "",
            };
            ui.set_detail_status(status.into());
            self.update_rows(rows);
        }
    }

    fn sample_local(
        &self,
        ui: &App,
        cause: Refresh,
        now: Instant,
        hidden: bool,
        addresses: bool,
    ) -> bool {
        let previous = self.clock.interval();
        let period = if hidden {
            HIDDEN_INTERVAL
        } else {
            Duration::from_secs(self.cfg.borrow().refresh_seconds)
        };
        // Keep the timer phase on navigation. A period change or a new CPU
        // process baseline starts a full interval. Record the elapsed part
        // first so it cannot be mistaken for sleep on the following tick.
        let sample = self.monitor.borrow().age(now).is_none_or(|age| {
            age >= Duration::from_millis(500)
                && (cause != Refresh::View || previous != period || age >= previous)
        });
        if previous != period {
            self.clock.set_interval(period);
        } else if cause == Refresh::OpenCpu || (cause == Refresh::View && sample) {
            self.clock.restart();
        }
        if !sample {
            return false;
        }
        let cfg = self.cfg.borrow();
        let interval = previous.as_secs();
        let links = (!hidden && ui.get_settings()) || !cfg.hidden.iter().any(|k| k == "network");
        let summary = {
            let mut sampler = self.sampler.borrow_mut();
            let battery = self.power.borrow_mut().battery(now);
            if let Some(tracker) = &mut sampler.traffic {
                tracker.set_app_cadence(
                    ui.get_mini() || battery || ui.get_pad() || ui.get_settings() || ui.get_vps(),
                    hidden || (battery && ui.get_mini()),
                );
            }
            sampler.read(now, interval, links, addresses)
        };
        self.monitor
            .borrow_mut()
            .record(&cfg.network, now, summary, interval);
        let reading = if cfg.tray_cpu {
            self.monitor
                .borrow()
                .latest
                .cpu
                .map(|v| v.round().clamp(0., 100.) as u8)
        } else {
            None
        };
        if self.tray_value.replace(reading) != reading {
            if let Some(d) = self.desktop.borrow().as_ref() {
                d.reading(reading);
            }
        }
        self.check_alerts(ui, now);
        self.observe_insights(ui, now, hidden);
        true
    }

    fn refresh(&self, ui: &App, cause: Refresh) {
        self.refresh_at(ui, cause, collectors::summary::now());
    }

    fn local_dashboard(&self, ui: &App) -> bool {
        !self.view_paused.get()
            && self.selected.get() == 0
            && !ui.get_vps()
            && !ui.get_mini()
            && !ui.get_pad()
            && !ui.get_settings()
            && !ui.get_installing()
    }

    fn gpu_visible(&self, ui: &App) -> bool {
        ui.get_has_discrete_gpu()
            && self.local_dashboard(ui)
            && !ui.get_masked()
            && !self.cfg.borrow().hidden.iter().any(|key| key == "gpu")
    }

    fn refresh_gpu(&self, ui: &App, tick: bool) {
        self.gpu
            .borrow_mut()
            .refresh(ui, self.gpu_visible(ui), tick);
    }

    fn refresh_at(&self, ui: &App, cause: Refresh, now: Instant) {
        if ui.get_installing() {
            return;
        }
        let hidden = self.position.is_tucked()
            || self.locked.get()
            || self.occluded.get()
            || !ui.window().is_visible()
            || ui
                .window()
                .with_winit_window(|w| {
                    w.is_minimized() == Some(true) || w.is_visible() == Some(false)
                })
                .unwrap_or(false);
        if hidden {
            self.snapshots.borrow_mut().cancel();
        }
        let dashboard = !hidden && !ui.get_pad() && !ui.get_settings() && !ui.get_mini();
        let resumed = dashboard && self.view_paused.replace(false);
        if !dashboard {
            self.pause_view(ui);
        }
        let local = dashboard && !ui.get_vps();
        let network = local && ui.get_drawer_key() == "network";
        self.app_traffic_view(if network {
            ui.get_app_traffic().period
        } else {
            TrafficPeriod::Closed
        });
        let sampled = self.sample_local(ui, cause, now, hidden, network);
        if sampled && self.desktop.borrow().is_some() {
            self.housekeeping(ui);
        }
        self.poll_hosts(ui, resumed, false);
        if hidden {
            return;
        }
        if !dashboard {
            if ui.get_mini() {
                self.monitor.borrow().render_mini(ui);
            } else if ui.get_settings() {
                self.render_cards(ui);
            }
            return;
        }
        if !local {
            if resumed {
                self.repaint_remote(ui);
            }
            return;
        }
        self.refresh_gpu(ui, sampled);
        self.monitor.borrow_mut().render(ui, &self.cfg.borrow());
        if network {
            self.probes
                .borrow_mut()
                .poll(ui, &self.cfg.borrow().probes, true);
        }
        // Publish summary and process rows together when the worker completes.
        // A slow or busy worker must not stall subsequent summary samples.
        let drawer = ui.get_drawer_key();
        if (sampled || resumed || cause == Refresh::OpenCpu)
            && matches!(drawer.as_str(), "memory" | "cpu")
            && !self.busy.get()
        {
            self.request(ui);
            if self.busy.get() {
                return;
            }
        }
        self.render_cards(ui);
        if resumed && drawer == "storage" {
            self.request(ui);
        }
    }

    fn start_clock(self: &Rc<Self>, ui: &App) {
        let delay = Duration::from_secs(self.cfg.borrow().refresh_seconds);
        let weak = Rc::downgrade(self);
        self.clock.start(TimerMode::Repeated, delay, move || {
            if let Some(s) = weak.upgrade() {
                if let Some(ui) = s.ui.upgrade() {
                    s.refresh(&ui, Refresh::Timer);
                }
            }
        });
        self.refresh(ui, Refresh::Timer);
    }

    fn toggle_drawer(&self, ui: &App, key: &str) {
        if ui.get_pad()
            || ui.get_settings()
            || (ui.get_vps() && self.selected.get() == 0)
            || !CARDS.contains(&key)
            || (key == "gpu" && !self.gpu_visible(ui))
        {
            return;
        }
        let closing = ui.get_drawer_key().as_str() == key;
        self.reset_drawer(ui);
        if !closing {
            if self.selected.get() != 0 {
                self.clear_trend(ui);
                ui.set_show_traffic(false);
            }
            ui.set_drawer_key(key.into());
            self.render_watches(ui);
            ui.set_detail_status(tr("monitor.sampling").into());
            if key == "gpu" {
                self.refresh_gpu(ui, false);
            } else if key == "cpu" && self.selected.get() == 0 {
                self.refresh(ui, Refresh::OpenCpu);
            } else if key == "network" {
                if self.selected.get() == 0 {
                    self.monitor.borrow_mut().latest.addresses =
                        collectors::summary::Addresses::read();
                    self.probes
                        .borrow_mut()
                        .poll(ui, &self.cfg.borrow().probes, true);
                } else {
                    self.poll_hosts(ui, true, false);
                }
                self.render_cards(ui);
            } else {
                self.request(ui);
            }
        }
    }

    fn save_config(&self, ui: &App) -> bool {
        self.config_saver.stop();
        let result = toml::to_string_pretty(&*self.cfg.borrow())
            .map_err(config::invalid)
            .and_then(|s| config::atomic_write(&self.dir.join("config.toml"), s.as_bytes()));
        self.config_dirty.set(result.is_err());
        ui.set_config_error(result.is_err());
        if let Err(e) = result {
            eprintln!("PulsePad config: {e}");
            return false;
        }
        true
    }

    fn save_memo(&self, ui: &App) -> bool {
        if !self.dirty.get() {
            return true;
        }
        self.back_up(ui, false);
        let result = self.memo.borrow().save(&self.dir.join("memos.json"));
        self.dirty.set(result.is_err());
        if let Err(e) = result {
            eprintln!("PulsePad memos: {e}");
            ui.set_memo_error(true);
            if self.note_pending.get() {
                ui.set_note_status(tr("save.failed").into());
            }
            return false;
        }
        self.note_saved(ui);
        ui.set_memo_error(false);
        true
    }

    fn schedule_save(self: &Rc<Self>, ui: &App) {
        self.dirty.set(true);
        ui.set_memo_error(false);
        let weak = Rc::downgrade(self);
        self.saver.start(
            TimerMode::SingleShot,
            Duration::from_millis(400),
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
        self.config_saver.stop();
        let memo_ok = self.save_memo(ui);
        let config_ok = !self.config_dirty.get() || self.save_config(ui);
        memo_ok && config_ok
    }

    fn page(self: &Rc<Self>, ui: &App, pad: bool, vps: bool) {
        if ui.get_pad() == pad && ui.get_vps() == vps {
            if ui.get_settings() {
                self.toggle_settings(ui);
            }
            return;
        }
        if ui.get_pad() && !self.leave_editor(ui) {
            return;
        }
        self.close_search(ui);
        self.reset_drawer(ui);
        self.pause_view(ui);
        self.clear_trend(ui);
        self.selected.set(0);
        ui.set_active_host(0);
        ui.set_grouped(self.cfg.borrow().group_processes_by_app);
        ui.set_settings(false);
        ui.set_pad(pad);
        ui.set_vps(vps);
        self.render_tasks(ui);
        if ui.get_pad() && !ui.get_settings() && ui.get_notes_tab() {
            self.show_note_list(ui);
        }
        self.refresh(ui, Refresh::View);
    }

    fn suspend_panels(&self, ui: &App) {
        self.reset_drawer(ui);
        // Settings and Mini temporarily hide the same host. Keep its unsaved
        // quota fields alive until an explicit save, cancel or host change.
        if ui.get_traffic_mode() != TrafficView::Budget {
            self.clear_trend(ui);
        }
    }

    fn toggle_settings(self: &Rc<Self>, ui: &App) {
        let entering = !ui.get_settings();
        if entering && ui.get_pad() && !self.flush(ui) {
            return;
        }
        self.suspend_panels(ui);
        ui.set_settings(entering);
        if entering {
            ui.set_autostart(platform::autostart_enabled(&self.autostart_file));
        }
        self.render_tasks(ui);
        if ui.get_pad() && !ui.get_settings() && ui.get_notes_tab() {
            self.show_note_list(ui);
        }
        self.refresh(ui, Refresh::View);
    }

    fn toggle_mask(&self, ui: &App) {
        let masked = !ui.get_masked();
        self.cfg.borrow_mut().privacy_mask = masked;
        ui.set_masked(masked);
        if masked && ui.get_drawer_key() == "gpu" {
            self.reset_drawer(ui);
        }
        self.refresh_gpu(ui, false);
        if masked {
            if self.selected.get() == 0
                && matches!(ui.get_drawer_key().as_str(), "cpu" | "memory")
                && !self.follows.borrow().targets().is_empty()
            {
                self.cancel(ui);
            }
            self.follows.borrow_mut().interrupt();
            self.close_watch(ui);
            self.snapshots.borrow_mut().cancel();
            self.click_timer.stop();
            if self.selected.get() == 0
                && ui.get_drawer_key() == "storage"
                && !ui.global::<Inspection>().get_directory().is_empty()
            {
                self.reset_drawer(ui);
            }
        } else {
            // A language change defers private editor text until it is visible.
            self.relabel_memo(ui);
        }
        if let Some(d) = self.desktop.borrow().as_ref() {
            d.set_clipboard_paused(masked || self.locked.get() || ui.get_privacy_minutes() > 0);
        }
        ui.set_host_menu(0);
        self.clear_trend(ui);
        self.close_search(ui);
        self.reset_confirmation(ui);
        self.publish_pids(ui);
        if masked && !ui.get_process_query().is_empty() {
            ui.set_process_query("".into());
            self.cancel(ui);
            self.cpu_cache.take();
            self.update_rows(Vec::new());
        }
        ui.set_selected_interface(if masked {
            Default::default()
        } else {
            self.cfg
                .borrow()
                .network
                .selected
                .as_deref()
                .unwrap_or("")
                .into()
        });
        self.publish_task_clock(ui, &self.memo.borrow());
        self.publish_hosts();
        self.render_watches(ui);
        self.render_cards(ui);
        if ui.get_drawer_key() == "network" && !ui.get_vps() {
            self.probes
                .borrow_mut()
                .poll(ui, &self.cfg.borrow().probes, false);
        }
        self.save_config(ui);
    }

    fn apply_pin(ui: &App) {
        let level = if ui.get_pinned() {
            winit::window::WindowLevel::AlwaysOnTop
        } else {
            winit::window::WindowLevel::Normal
        };
        ui.window()
            .with_winit_window(|win| win.set_window_level(level));
    }

    fn change_opacity(self: &Rc<Self>, ui: &App, value: f32) {
        if !value.is_finite() {
            return;
        }
        let value = f64::from((value.clamp(0.50, 1.) * 100.).round()) / 100.;
        if ui.global::<Theme>().get_light() {
            self.cfg.borrow_mut().light_window_opacity = value;
        } else {
            self.cfg.borrow_mut().window_opacity = value;
        }
        ui.global::<Theme>().set_panel_opacity(value as f32);
        self.schedule_config_save();
    }

    fn schedule_config_save(self: &Rc<Self>) {
        self.config_dirty.set(true);
        let weak = Rc::downgrade(self);
        self.config_saver.start(
            TimerMode::SingleShot,
            Duration::from_millis(160),
            move || {
                if let Some(s) = weak.upgrade() {
                    if let Some(ui) = s.ui.upgrade() {
                        s.save_config(&ui);
                    }
                }
            },
        );
    }

    fn task_action(self: &Rc<Self>, ui: &App, idx: i32, action: &str) {
        if ui.get_masked() {
            return;
        }
        if action == "delete" {
            self.back_up(ui, true);
        }
        ui.set_focus_task(-1);
        let mut memo = self.memo.borrow_mut();
        let Some(task) = memo.tasks.get_mut(idx as usize) else {
            return;
        };
        match action {
            "done" => {
                task.done = !task.done;
                task.linked = false;
                task.remind_at = None;
                task.snooze_at = None;
                task.recurrence = 0;
            }
            "later10" | "later60" if !ui.get_masked() => {
                if !task.snooze(memo::now(), if action == "later10" { 10 } else { 60 }) {
                    return;
                }
            }
            "star" => task.starred = !task.starred,
            "delete" => {
                memo.tasks.remove(idx as usize);
            }
            _ => return,
        }
        drop(memo);
        self.render_tasks(ui);
        if matches!(action, "later10" | "later60") {
            self.dirty.set(true);
            if self.save_memo(ui) {
                self.feedback(ui, tr("reminder.set"));
            }
        } else {
            self.schedule_save(ui);
        }
    }

    fn group(&self, ui: &App, grouped: bool) {
        self.reset_confirmation(ui);
        if ui.get_grouped() == grouped {
            return;
        }
        self.close_watch(ui);
        ui.set_grouped(grouped);
        self.publish_pids(ui);
        if self.selected.get() != 0 {
            self.cancel(ui);
            self.update_rows(Vec::new());
            ui.set_detail_status(tr("monitor.sampling").into());
            self.request(ui);
            return;
        }
        self.cfg.borrow_mut().group_processes_by_app = grouped;
        self.save_config(ui);
        match ui.get_drawer_key().as_str() {
            "cpu" => {
                if let Some((apps, individual)) = self.cpu_cache.borrow().as_ref() {
                    let rows = if grouped { apps } else { individual };
                    ui.set_detail_status(
                        match (rows.is_empty(), ui.get_process_query().trim().is_empty()) {
                            (false, _) => "",
                            (true, false) => tr("search.no_names"),
                            (true, true) => tr("monitor.next"),
                        }
                        .into(),
                    );
                    self.update_rows(rows.clone());
                }
            }
            "memory" => {
                self.cancel(ui);
                self.update_rows(Vec::new());
                ui.set_detail_status(tr("monitor.sampling").into());
                self.request(ui);
            }
            _ => {}
        }
    }

    fn show_update(&self, ui: &App, status: impl Into<update::Status>) {
        let status = status.into();
        ui.set_update_status(status.text().into());
        self.update_status.replace(status);
    }

    fn start_update(&self, ui: &App, install: bool) {
        self.run_update(ui, install, install);
    }

    fn run_update(&self, ui: &App, download: bool, install: bool) {
        if ui.get_updating() {
            return;
        }
        let repo = self.cfg.borrow().github_repo.trim().to_owned();
        if repository::slug(&repo).is_none() {
            self.show_update(ui, "update.repo");
            return;
        }
        let tag = if download {
            let Some(tag) = self.update_tag.borrow().clone() else {
                return;
            };
            Some(tag)
        } else {
            None
        };
        self.installing_update.set(install);
        let cancel = self.cancel_update.clone();
        cancel.store(false, std::sync::atomic::Ordering::Relaxed);
        let cached = self.cached_update.take();
        ui.set_updating(true);
        self.show_update(
            ui,
            if download {
                "update.fetch"
            } else {
                "update.checking"
            },
        );
        let weak = ui.as_weak();
        let tx = self.update_tx.clone();
        let job = std::thread::Builder::new()
            .name("pulse-update".into())
            .spawn(move || {
                let result = if let Some((tmp, exe)) = cached.filter(|_| install) {
                    Ok(UpdateReply::Downloaded(tmp, exe))
                } else if let Some(tag) = tag {
                    std::env::current_exe()
                        .map_err(update::local_error)
                        .and_then(|exe| {
                            let progress = |status| {
                                if tx
                                    .send((repo.clone(), Ok(UpdateReply::Progress(status))))
                                    .is_ok()
                                {
                                    let _ =
                                        weak.upgrade_in_event_loop(|ui| ui.invoke_update_ready());
                                }
                            };
                            update::download(&repo, &tag, &cancel, &progress)
                                .map(|tmp| UpdateReply::Downloaded(tmp, exe))
                        })
                } else {
                    update::check(&repo).map(UpdateReply::Checked)
                };
                if tx.send((repo, result)).is_ok() {
                    let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_update_ready());
                }
            });
        if let Err(e) = job {
            self.installing_update.set(false);
            ui.set_updating(false);
            self.show_update(
                ui,
                update::Status::Field("update.start_error", "error", e.to_string()),
            );
        }
    }

    fn finish_update(&self, ui: &App) {
        let Ok((repo, result)) = self.update_rx.try_recv() else {
            return;
        };
        if let Ok(UpdateReply::Progress(status)) = result {
            if ui.get_updating()
                && ui.get_github_repo().trim() == repo
                && !self
                    .cancel_update
                    .load(std::sync::atomic::Ordering::Relaxed)
            {
                self.show_update(ui, status);
            }
            return;
        }
        let attempted_install = self.installing_update.replace(false) || ui.get_installing();
        ui.set_updating(false);
        ui.set_installing(false);
        if self
            .cancel_update
            .swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            self.show_update(ui, "update.cancelled");
            return;
        }
        if repo != self.cfg.borrow().github_repo.trim()
            && !matches!(result, Ok(UpdateReply::Installed))
        {
            return;
        }
        match result {
            Ok(UpdateReply::Progress(_)) => unreachable!(),
            Ok(UpdateReply::Checked(tag)) => {
                let status = tag
                    .as_ref()
                    .map(|t| update::Status::Field("update.version", "version", t.tag.clone()))
                    .unwrap_or_else(|| "update.latest".into());
                ui.set_update_available(tag.is_some());
                self.update_tag.replace(tag);
                self.show_update(ui, status);
                if ui.get_update_available() && self.cfg.borrow().auto_download_updates {
                    self.run_update(ui, true, false);
                }
            }
            Ok(UpdateReply::Downloaded(tmp, exe)) => {
                if !attempted_install || !ui.get_settings() {
                    self.cached_update.replace(Some((tmp, exe)));
                    self.show_update(ui, "update.ready");
                    return;
                }
                // Save both snapshots, including edits made during the download.
                self.config_dirty.set(true);
                self.dirty.set(true);
                if !self.flush(ui) {
                    self.show_update(ui, "update.save_error");
                    return;
                }
                // Keep the single-instance lock until the worker completes.
                // Input is blocked only while files are being exchanged. The
                // native event loop remains responsive during window preflight.
                ui.set_installing(true);
                self.refresh_gpu(ui, false);
                ui.set_updating(true);
                self.show_update(ui, "update.replacing");
                let weak = ui.as_weak();
                let tx = self.update_tx.clone();
                let running = self.running_image.clone();
                let started = std::thread::Builder::new()
                    .name("pulse-restart".into())
                    .spawn(move || {
                        let progress = |message: &str| {
                            let message = message.to_string();
                            let _ = weak.upgrade_in_event_loop(move |ui| {
                                if ui.get_installing() {
                                    ui.set_update_status(message.into());
                                }
                            });
                        };
                        let result = update::replace_and_restart(tmp, &exe, &running, &progress)
                            .map(|_| UpdateReply::Installed);
                        if tx.send((repo, result)).is_ok() {
                            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_update_ready());
                        }
                    });
                if started.is_err() {
                    ui.set_installing(false);
                    ui.set_updating(false);
                    self.show_update(ui, "update.unchanged");
                }
            }
            Ok(UpdateReply::Installed) => self.quit(),
            Err(e) => {
                self.show_update(ui, e);
                if attempted_install && !ui.get_settings() {
                    self.feedback(ui, tr("update.failure"));
                }
            }
        }
    }

    fn connect(self: &Rc<Self>, ui: &App) {
        self.connect_language(ui);
        self.connect_about(ui);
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
        self.connect_inspection(ui);
        bind!(on_folder_error, |s, w| {
            s.feedback(&w, tr("folder.open_failed"));
        });
        bind!(on_resize_frame, |s, w, height| {
            let size = window_geometry::resize(w.window(), height);
            s.fit_frame(&w, size);
        });
        bind!(on_change_scale, |s, w, percent| {
            if matches!(percent, 85 | 100) && percent != w.get_ui_scale_percent() {
                let base = w
                    .window()
                    .with_winit_window(|native| native.scale_factor())
                    .unwrap_or_else(|| {
                        f64::from(w.window().scale_factor()) * 100.
                            / f64::from(w.get_ui_scale_percent())
                    });
                s.cfg.borrow_mut().ui_scale_percent = percent;
                w.set_ui_scale_percent(percent);
                let size = window_geometry::apply_scale(&w, base);
                s.fit_frame(&w, size);
                s.save_config(&w);
            }
        });
        bind!(on_memo_history, |s, w, index| {
            s.manage_history(&w, index);
        });
        bind!(on_preference, |s, w, i| {
            let mut cfg = s.cfg.borrow_mut();
            let flag = match i {
                0 => &mut cfg.snapshots,
                1 => &mut cfg.snap,
                2 => &mut cfg.edge_hide,
                3 => &mut cfg.tray_cpu,
                4 => &mut cfg.filter_sensitive,
                5 => &mut cfg.pressure_alerts,
                _ => return,
            };
            *flag = !*flag;
            if !cfg.snapshots {
                s.snapshots.replace(Default::default());
                w.set_snapshots(Default::default());
            }
            w.set_preferences(cfg.preferences());
            let purge = i == 4 && cfg.filter_sensitive;
            drop(cfg);
            if purge {
                s.clipboard.borrow_mut().remove_sensitive();
                s.publish_clipboard(&w);
            }
            s.save_config(&w);
        });
        bind!(on_copy_reading, |s, w, text| {
            if !w.get_masked() && !s.locked.get() && !text.trim().is_empty() {
                s.copy_note(&w, &text);
                let message = w.get_copy_status();
                s.feedback(&w, &message);
            }
        });
        bind!(on_snapshot_ready, |s, w, incident| {
            if !w.get_masked() && s.cfg.borrow().snapshots {
                let mut state = s.snapshots.borrow_mut();
                state.items.insert(0, incident);
                state.items.truncate(5);
                state.display(&w);
            }
        });
        bind!(on_change_mini, |s, w, key| {
            s.cfg.borrow_mut().change_mini(key.as_str());
            w.set_mini_layout(s.cfg.borrow().mini_layout());
            s.save_config(&w);
        });
        ui.on_focus_ring(renderer::gauge::countdown);
        bind!(on_link_task, |s, w, index, minutes, replace| {
            s.link_task(&w, index, minutes, replace);
        });
        bind!(on_focus_action, |s, w, action| {
            s.focus_action(&w, action.as_str());
        });
        bind!(on_host_action, |s, w, index, action| {
            s.host_action(&w, index, action.as_str());
        });
        bind!(on_toggle_background, |s, w| {
            let enabled = !w.get_vps_background();
            w.set_vps_background(enabled);
            s.cfg.borrow_mut().vps_background = enabled;
            s.pause_host_alerts();
            s.save_config(&w);
        });
        bind!(on_select_host, |s, w, idx| {
            s.select_host(&w, idx);
        });
        bind!(on_desktop_action, |s, w, action| {
            s.desktop_action(&w, action.as_str());
        });
        bind!(on_toggle_tray, |s, w| {
            let enabled = !w.get_close_to_tray();
            w.set_close_to_tray(enabled);
            s.cfg.borrow_mut().close_to_tray = enabled;
            s.save_config(&w);
        });
        bind!(on_toggle_alerts, |s, w| {
            let enabled = !w.get_alerts_enabled();
            w.set_alerts_enabled(enabled);
            s.cfg.borrow_mut().alerts_enabled = enabled;
            s.alerts.replace(Default::default());
            s.save_config(&w);
        });
        bind!(on_toggle_mask, |s, w| {
            s.toggle_mask(&w);
        });
        bind!(on_open_search, |s, w| {
            s.open_search(&w);
        });
        bind!(on_dismiss_search, |s, w| {
            s.close_search(&w);
        });
        bind!(on_search, |s, w, text| {
            s.search(&w, &text);
        });
        bind!(on_select_result, |s, w, i| {
            s.activate_result(&w, i);
        });
        bind!(on_undo_note, |s, w| {
            s.undo_delete(&w);
        });
        let session = Rc::downgrade(self);
        ui.on_reminder_draft(move |i, day| {
            session
                .upgrade()
                .map(|s| s.reminder_draft(i, day))
                .unwrap_or_default()
        });
        let session = Rc::downgrade(self);
        ui.on_set_reminder(move |i, date, time, recurrence| {
            let Some(s) = session.upgrade() else {
                return "window.closed".into();
            };
            let Some(w) = s.ui.upgrade() else {
                return "window.closed".into();
            };
            s.change_reminder(&w, i, &date, &time, recurrence)
                .err()
                .unwrap_or_default()
                .into()
        });
        bind!(on_clip_ready, |s, w, generation| {
            s.read_clipboard(&w, generation);
        });
        bind!(on_maintenance, |s, w| {
            s.housekeeping(&w);
        });
        bind!(on_select_clipboard, |s, w| {
            if s.leave_editor(&w) {
                s.close_search(&w);
                w.set_clipboard_tab(true);
                s.publish_clipboard(&w);
            }
        });
        bind!(on_clipboard_action, |s, w, index, action| {
            s.clipboard_action(&w, index, action.as_str());
        });
        bind!(on_terminate, |s, w, row| {
            s.terminate(&w, row);
        });
        bind!(on_filter_process, |s, w, text| {
            if s.selected.get() == 0 && matches!(w.get_drawer_key().as_str(), "cpu" | "memory") {
                let query = text.chars().take(96).collect::<String>();
                if w.get_process_query().as_str() != query {
                    s.click_timer.stop();
                    w.set_process_query(query.into());
                    s.reset_confirmation(&w);
                    s.identities.borrow_mut().clear();
                    s.publish_pids(&w);
                    s.cpu_cache.take();
                    w.set_detail_status(tr("monitor.next").into());
                }
            }
        });
        bind!(on_grouping, |s, w, value| {
            s.group(&w, value);
        });
        bind!(on_repo_change, |s, w, text| {
            if w.get_installing() {
                return;
            }
            s.cfg.borrow_mut().github_repo = text.to_string();
            w.set_github_repo(text);
            s.update_tag.take();
            s.cached_update.take();
            w.set_update_available(false);
            s.show_update(&w, "");
            s.schedule_config_save();
        });
        bind!(on_toggle_auto_check, |s, w| {
            let enabled = !w.get_auto_check();
            w.set_auto_check(enabled);
            s.cfg.borrow_mut().auto_check_updates = enabled;
            s.save_config(&w);
        });
        bind!(on_toggle_auto_download, |s, w| {
            let enabled = !w.get_auto_download();
            w.set_auto_download(enabled);
            s.cfg.borrow_mut().auto_download_updates = enabled;
            s.save_config(&w);
        });
        bind!(on_manual_update, |_s, w| {
            platform::open_website(update::MANUAL, w.as_weak());
        });
        bind!(on_cancel_update, |s, w| {
            if !w.get_installing() {
                s.cancel_update
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                s.show_update(&w, "update.cancelled");
            }
        });
        bind!(on_check_updates, |s, w| {
            s.start_update(&w, false);
        });
        bind!(on_install_update, |s, w| {
            s.start_update(&w, true);
        });
        bind!(on_update_ready, |s, w| {
            s.finish_update(&w);
        });
        bind!(on_toggle_autostart, |s, w| {
            let file = &s.autostart_file;
            let result = std::env::current_exe()
                .and_then(|exe| platform::set_autostart(file, !w.get_autostart(), &exe));
            w.set_autostart(platform::autostart_enabled(file));
            w.set_desktop_status(
                result
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_default()
                    .into(),
            );
        });
        bind!(on_page, |s, w, pad| {
            s.page(&w, pad, false);
        });
        bind!(on_open_vps, |s, w| {
            s.page(&w, false, true);
        });
        bind!(on_copy_setup, |s, w| {
            s.copy_note(&w, &remote::guide_command(false));
        });
        let session = Rc::downgrade(self);
        ui.on_save_budget(move |gb, day, direction| {
            let Some(s) = session.upgrade() else {
                return "window.closed".into();
            };
            let Some(w) = s.ui.upgrade() else {
                return "window.closed".into();
            };
            s.save_budget(&w, &gb, &day, direction)
                .err()
                .unwrap_or_default()
                .into()
        });
        let session = Rc::downgrade(self);
        ui.on_configure_host(
            move |index, name, address, metrics, secret_input, public_address, delete| {
                let Some(s) = session.upgrade() else {
                    return "window.closed".into();
                };
                let Some(w) = s.ui.upgrade() else {
                    return "window.closed".into();
                };
                s.configure_host(
                    &w,
                    index,
                    remote::HostForm {
                        name: &name,
                        address: &address,
                        metrics,
                        secret_input: &secret_input,
                        public_address: &public_address,
                    },
                    delete,
                )
                .err()
                .unwrap_or_default()
                .into()
            },
        );
        bind!(on_open_settings, |s, w| {
            s.toggle_settings(&w);
        });
        bind!(on_opacity_change, |s, w, value| {
            s.change_opacity(&w, value);
        });
        bind!(on_activate, |s, w, key| {
            s.toggle_drawer(&w, key.as_str());
        });
        let weak = ui.as_weak();
        ui.on_card_at(move |mut y| {
            let Some(w) = weak.upgrade() else { return -1 };
            let cards = w.get_cards();
            for (i, card) in cards.iter().enumerate() {
                y -= w.invoke_card_pitch(card.key);
                if y < 0. {
                    return i as i32;
                }
            }
            cards.row_count() as i32 - 1
        });
        bind!(on_move_card, |s, w, from, to| {
            if s.local_dashboard(&w)
                && s.cfg
                    .borrow_mut()
                    .move_visible_card(&from, &to, w.get_has_discrete_gpu())
            {
                s.save_config(&w);
                s.render_cards(&w);
            }
        });
        bind!(on_next_gpu, |s, w| {
            let count = w.get_gpu_models().row_count() as i32;
            if count > 1 && s.gpu_visible(&w) {
                w.set_gpu_index((w.get_gpu_index() + 1) % count);
                s.refresh_gpu(&w, false);
            }
        });
        ui.on_gpu_ring(|usage, accent, track, scale| {
            renderer::gauge::image(usage as f32, accent, track, renderer::raster_scale(scale))
        });
        bind!(on_traffic_period, |s, w, period| {
            if s.selected.get() == 0
                && !s.view_paused.get()
                && !w.get_vps()
                && w.get_drawer_key() == "network"
                && !w.get_app_traffic().today_up.is_empty()
            {
                let next = if w.get_app_traffic().period == period {
                    TrafficPeriod::Closed
                } else {
                    period
                };
                s.app_traffic_view(next);
                s.render_traffic(&w, &s.monitor.borrow(), next);
            }
        });
        bind!(on_refresh, |s, w| {
            if w.get_drawer_key().as_str() == "storage" && !s.busy.get() {
                if s.selected.get() != 0 {
                    s.cancel(&w);
                    w.set_loading(true);
                    w.set_detail_status(tr("folder.root_scan").into());
                    s.poll_hosts(&w, true, true);
                    return;
                }
                s.browser.borrow_mut().refresh();
                s.update_rows(Vec::new());
                s.request(&w);
            }
        });
        bind!(on_worker_ready, |s, w| {
            #[cfg(any(target_os = "linux", windows))]
            if s.gpu.borrow_mut().finish_discovery(&w) {
                s.render_cards(&w);
                s.refresh_gpu(&w, false);
            }
            s.deliver(&w);
            s.deliver_hosts(&w);
            if !s.view_paused.get() && s.selected.get() == 0 && w.get_drawer_key() == "network" {
                s.probes
                    .borrow_mut()
                    .poll(&w, &s.cfg.borrow().probes, false);
            }
        });
        bind!(on_toggle, |s, w, key| {
            if key == "gpu" && !w.get_has_discrete_gpu() {
                return;
            }
            s.cfg.borrow_mut().toggle(key.as_str());
            s.save_config(&w);
            s.render_cards(&w);
        });
        bind!(on_card_preset, |s, w, all| {
            s.cfg
                .borrow_mut()
                .card_preset(all, w.get_has_discrete_gpu());
            s.save_config(&w);
            s.render_cards(&w);
        });
        bind!(on_move_card_to_top, |s, w, key| {
            if key == "gpu" && !w.get_has_discrete_gpu() {
                return;
            }
            s.cfg.borrow_mut().move_card_to_top(key.as_str());
            s.save_config(&w);
            s.render_cards(&w);
        });
        bind!(on_interface_toggle, |s, w, name| {
            let mut cfg = s.cfg.borrow_mut();
            let shown = cfg.network.visible(name.as_str());
            cfg.network.overrides.insert(name.to_string(), !shown);
            if shown && cfg.network.selected.as_deref() == Some(name.as_str()) {
                cfg.network.selected = None;
                w.set_selected_interface("".into());
            }
            s.monitor.borrow_mut().select_interface(&cfg.network);
            drop(cfg);
            s.save_config(&w);
            s.render_cards(&w);
        });
        bind!(on_select_interface, |s, w, name| {
            let mut cfg = s.cfg.borrow_mut();
            cfg.network.select(Some(name.to_string()));
            w.set_selected_interface(name);
            s.monitor.borrow_mut().select_interface(&cfg.network);
            drop(cfg);
            s.save_config(&w);
            s.render_cards(&w);
        });
        bind!(on_frequency, |s, w, seconds| {
            let seconds = seconds.clamp(1, 3);
            s.cfg.borrow_mut().refresh_seconds = seconds as u64;
            w.set_interval(seconds);
            s.save_config(&w);
            s.refresh(&w, Refresh::View);
        });
        bind!(on_change_theme, |s, w, mode| {
            s.cfg.borrow_mut().theme = mode;
            s.update_appearance(&w);
            s.save_config(&w);
        });
        bind!(on_change_accent, |s, w, accent| {
            s.cfg.borrow_mut().accent = accent;
            s.update_appearance(&w);
            s.save_config(&w);
        });
        bind!(on_custom_accent, |s, w, text| {
            if let Some(hex) = appearance::hex(&text) {
                s.cfg.borrow_mut().custom_accent = hex;
                w.invoke_change_accent(Accent::Custom);
            }
        });
        bind!(on_toggle_contrast, |s, w| {
            s.cfg.borrow_mut().high_contrast = !w.global::<Theme>().get_high_contrast();
            s.update_appearance(&w);
            s.save_config(&w);
        });
        bind!(on_toggle_fade, |s, w| {
            s.cfg.borrow_mut().auto_fade = !w.global::<Theme>().get_auto_fade();
            s.update_appearance(&w);
            s.save_config(&w);
        });
        bind!(on_system_theme, |s, w, light| {
            if s.system_light.replace(light) != light && s.cfg.borrow().theme == ThemeMode::System {
                s.update_appearance(&w);
            }
        });
        bind!(on_pin, |s, w| {
            let pinned = !w.get_pinned();
            s.cfg.borrow_mut().always_on_top = pinned;
            w.set_pinned(pinned);
            Self::apply_pin(&w);
            s.save_config(&w);
        });
        bind!(on_add, |s, w, text| {
            if s.memo.borrow_mut().add(text.as_str()) {
                w.set_draft("".into());
                s.render_tasks(&w);
                s.schedule_save(&w);
            }
        });
        bind!(on_move_task, |s, w, from, to| {
            if !w.get_masked()
                && w.get_pad()
                && !w.get_notes_tab()
                && !w.get_clipboard_tab()
                && !w.get_settings()
                && s.memo.borrow_mut().move_task(from as usize, to as usize)
            {
                w.set_focus_task(-1);
                s.render_tasks(&w);
                s.schedule_save(&w);
            }
        });
        bind!(on_task_action, |s, w, i, action| {
            s.task_action(&w, i, action.as_str());
        });
        bind!(on_clear_done, |s, w| {
            if !w.get_masked() && w.get_completed() > 0 {
                s.back_up(&w, true);
                s.memo.borrow_mut().tasks.retain(|t| !t.done);
                s.render_tasks(&w);
                s.schedule_save(&w);
            }
        });
        bind!(on_rename_task, |s, w, index, text| {
            if !w.get_masked()
                && !w.get_settings()
                && !w.get_mini()
                && s.memo.borrow_mut().rename(index as usize, text.as_str())
            {
                s.render_tasks(&w);
                s.schedule_save(&w);
            }
        });
        bind!(on_memo_tab, |s, w, notes| {
            s.memo_tab(&w, notes);
        });
        bind!(on_open_note, |s, w, index| {
            s.open_note(&w, index);
        });
        bind!(on_note_action, |s, w, index, action| {
            s.note_action(&w, index, action.as_str());
        });
        bind!(on_changed_text, |s, w, text| {
            s.edit_note(&w, text.as_str());
        });
        bind!(on_close_app, |s, w| {
            s.close(&w, false);
        });
        let weak = Rc::downgrade(self);
        ui.window().on_close_requested(move || {
            if let Some(s) = weak.upgrade() {
                if let Some(w) = s.ui.upgrade() {
                    s.close(&w, false);
                }
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
        let weak = Rc::downgrade(self);
        let mut ctrl = false;
        let mut shift = false;
        let mut meta = false;
        let mut pointer = None;
        let mut native_drag = false;
        let mut mini_press: Option<(f32, f32)> = None;
        let jump = Timer::default();
        let mut last_press: Option<(Instant, f32, f32)> = None;
        // Winit can defer native window creation until the event loop starts.
        let mut probe_glass = true;
        ui.window().on_winit_window_event(move |window, event| {
            use winit::{
                event::{ElementState, WindowEvent},
                keyboard::Key,
            };
            if matches!(
                event,
                WindowEvent::KeyboardInput { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::Ime(_)
                    | WindowEvent::Touch(_)
            ) && weak
                .upgrade()
                .and_then(|s| s.ui.upgrade())
                .is_some_and(|w| w.get_installing())
            {
                return EventResult::PreventDefault;
            }
            match event {
                WindowEvent::Resized(_) => {
                    if let Some(s) = weak.upgrade().filter(|s| s.position.input_changed.get()) {
                        if let Some(ui) = s.ui.upgrade() {
                            // X11 input regions have an explicit pixel extent.
                            window.with_winit_window(|w| {
                                let _ = w.set_cursor_hittest(!ui.get_passthrough());
                            });
                        }
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    let p = position.to_logical::<f32>(f64::from(window.scale_factor()));
                    pointer = Some(p);
                    if mini_press.is_some_and(|(x, y)| (x - p.x).abs() + (y - p.y).abs() > 4.) {
                        mini_press = None;
                        jump.stop();
                        last_press = None;
                        if let Some(ui) = weak.upgrade().and_then(|s| s.ui.upgrade()) {
                            ui.set_mini_pressed(false);
                        }
                        native_drag = window
                            .with_winit_window(|w| w.drag_window().is_ok())
                            .unwrap_or(false);
                    }
                }
                WindowEvent::Moved(pos) => {
                    if let Some(s) = weak.upgrade() {
                        s.remember([pos.x, pos.y]);
                    }
                }
                WindowEvent::CursorLeft { .. } => {
                    pointer = None;
                    if let Some(s) = weak.upgrade() {
                        if let Some(ui) = s.ui.upgrade() {
                            ui.set_pointer_away(true);
                        }
                        s.edge_leave();
                    }
                }
                WindowEvent::CursorEntered { .. } => {
                    if let Some(s) = weak.upgrade() {
                        if let Some(ui) = s.ui.upgrade() {
                            ui.set_pointer_away(false);
                        }
                        s.edge_enter();
                    }
                }
                WindowEvent::MouseInput {
                    state,
                    button: winit::event::MouseButton::Left,
                    ..
                } => {
                    if *state == ElementState::Pressed {
                        native_drag = false;
                        if let (Some(pos), Some(ui)) =
                            (pointer, weak.upgrade().and_then(|s| s.ui.upgrade()))
                        {
                            if ui.invoke_drag_at(pos.x, pos.y) {
                                let now = Instant::now();
                                let double = last_press.is_some_and(|(t, x, y)| {
                                    now.duration_since(t) < Duration::from_millis(450)
                                        && (pos.x - x).abs() < 6.
                                        && (pos.y - y).abs() < 6.
                                });
                                last_press = Some((now, pos.x, pos.y));
                                if double {
                                    last_press = None;
                                    jump.stop();
                                    ui.set_mini_pressed(false);
                                    mini_press = None;
                                    ui.invoke_desktop_action("mini".into());
                                    return EventResult::PreventDefault;
                                }
                                if ui.get_mini() {
                                    ui.set_mini_pressed(true);
                                    ui.set_press_x(pos.x);
                                    mini_press = Some((pos.x, pos.y));
                                    return EventResult::PreventDefault;
                                }
                                // The WM can consume the release. Start the move before Slint's
                                // TouchArea receives the press, so it cannot retain a pointer grab.
                                native_drag = window
                                    .with_winit_window(|win| win.drag_window().is_ok())
                                    .unwrap_or(false);
                                return EventResult::PreventDefault;
                            }
                            last_press = None;
                        }
                    } else if let Some((x, _)) = mini_press.take() {
                        let session = weak.clone();
                        jump.start(
                            TimerMode::SingleShot,
                            Duration::from_millis(450),
                            move || {
                                if let Some(s) = session.upgrade() {
                                    if let Some(ui) = s.ui.upgrade() {
                                        ui.set_mini_pressed(false);
                                        s.mini_jump(&ui, x);
                                    }
                                }
                            },
                        );
                        return EventResult::PreventDefault;
                    } else if std::mem::take(&mut native_drag) {
                        return EventResult::PreventDefault;
                    }
                }
                WindowEvent::ScaleFactorChanged {
                    scale_factor,
                    inner_size_writer,
                } => {
                    if let Some(ui) = weak.upgrade().and_then(|s| s.ui.upgrade()) {
                        let pixels = window_geometry::apply_scale(&ui, *scale_factor);
                        let _ = inner_size_writer.clone().request_inner_size(
                            winit::dpi::PhysicalSize::new(pixels.width, pixels.height),
                        );
                        return EventResult::PreventDefault;
                    }
                }
                #[cfg(any(windows, target_os = "macos"))]
                WindowEvent::ThemeChanged(theme) => {
                    if let Some(ui) = weak.upgrade().and_then(|s| s.ui.upgrade()) {
                        ui.invoke_system_theme(*theme == winit::window::Theme::Light);
                    }
                }
                WindowEvent::RedrawRequested if probe_glass => {
                    if let Some(alpha) = window.with_winit_window(platform::supports_alpha) {
                        probe_glass = false;
                        if let Some(ui) = weak.upgrade().and_then(|s| s.ui.upgrade()) {
                            ui.set_supports_alpha(alpha);
                            if let Some(base) =
                                window.with_winit_window(|native| native.scale_factor())
                            {
                                window_geometry::apply_scale(&ui, base);
                            }
                            #[cfg(any(windows, target_os = "macos"))]
                            window.with_winit_window(|native| {
                                if let Some(theme) = native.theme() {
                                    ui.invoke_system_theme(theme == winit::window::Theme::Light);
                                }
                            });
                        }
                    }
                }
                WindowEvent::ModifiersChanged(m) => {
                    ctrl = m.state().control_key();
                    shift = m.state().shift_key();
                    meta = cfg!(target_os = "macos") && m.state().super_key();
                }
                WindowEvent::Focused(false) => {
                    ctrl = false;
                    shift = false;
                    meta = false;
                    if let Some(ui) = weak.upgrade().and_then(|s| s.ui.upgrade()) {
                        ui.set_drag_card(Default::default());
                    }
                }
                WindowEvent::KeyboardInput { event, .. }
                    if (ctrl || meta) && event.state == ElementState::Pressed =>
                {
                    if let Key::Character(ch) = &event.logical_key {
                        if let Some(s) = weak.upgrade() {
                            if let Some(w) = s.ui.upgrade() {
                                if shift && matches!(ch.as_str(), "x" | "X") {
                                    if !event.repeat {
                                        s.set_passthrough(&w, !w.get_passthrough());
                                    }
                                    return EventResult::PreventDefault;
                                }
                                if shift && matches!(ch.as_str(), "p" | "P") {
                                    if !event.repeat {
                                        w.invoke_toggle_mask();
                                    }
                                    return EventResult::PreventDefault;
                                }
                                if matches!(ch.as_str(), "n" | "N" | "t" | "T") && !w.get_masked() {
                                    if !event.repeat && s.leave_editor(&w) {
                                        if w.get_mini() {
                                            s.desktop_action(&w, "mini");
                                        }
                                        s.page(&w, true, false);
                                        let note = matches!(ch.as_str(), "n" | "N");
                                        s.memo_tab(&w, note);
                                        if note {
                                            s.open_note(&w, -1);
                                        } else {
                                            w.set_quick_task(w.get_quick_task().wrapping_add(1));
                                        }
                                    }
                                    return EventResult::PreventDefault;
                                }
                                let action = match ch.as_str() {
                                    "f" | "F" => Some(4),
                                    _ if !ctrl => return EventResult::Propagate,
                                    "1" => Some(1),
                                    "2" => Some(2),
                                    "3" => Some(3),
                                    "w" | "W" => None,
                                    _ => return EventResult::Propagate,
                                };
                                let _ = w.as_weak().upgrade_in_event_loop(move |w| {
                                    if action == Some(4) {
                                        w.invoke_open_search();
                                    } else if action == Some(3) {
                                        w.invoke_open_vps();
                                    } else if let Some(tab) = action {
                                        w.invoke_page(tab == 2);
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
                        if s.occluded.replace(*hidden) != *hidden {
                            // Query native visibility after Winit finishes the event.
                            let session = Rc::downgrade(&s);
                            Timer::single_shot(Duration::ZERO, move || {
                                if let Some(s) = session.upgrade() {
                                    if let Some(ui) = s.ui.upgrade() {
                                        s.refresh(&ui, Refresh::View);
                                    }
                                }
                            });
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
        toml::from_str(s).map_err(|e: toml::de::Error| {
            config::invalid(format!("invalid config.toml at {:?}", e.span()))
        })
    })?;
    cfg.normalize();
    let memo = Memo::load(&dir.join("memos.json"))?;
    Ok((cfg, memo))
}

fn initialize(
    ui: &App,
    dir: PathBuf,
    autostart_file: PathBuf,
    cfg: Config,
    memo: Memo,
) -> io::Result<Rc<Session>> {
    cfg.language.initialize(ui);
    ui.global::<Theme>()
        .on_resolve_tint(|input, light, contrast| {
            appearance::readable_tint(&input, light, contrast)
        });
    appearance::apply(ui, &cfg, false);
    ui.set_ui_scale_percent(cfg.ui_scale_percent);
    ui.set_close_to_tray(cfg.close_to_tray);
    ui.set_alerts_enabled(cfg.alerts_enabled);
    ui.set_masked(cfg.privacy_mask);
    ui.set_vps_background(cfg.vps_background);
    ui.set_mini_layout(cfg.mini_layout());
    ui.set_clip_minutes(cfg.clip_minutes as i32);
    ui.set_preferences(cfg.preferences());
    ui.set_pinned(cfg.always_on_top);
    let theme = ui.global::<Theme>();
    let window = ui.as_weak();
    theme.on_group_reading(move |x, y, width, height| {
        use slint::private_unstable_api::re_exports::{LogicalRect, WindowInner};
        let Some(ui) = window.upgrade() else { return };
        let rect = LogicalRect::new((x, y).into(), (width, height).into());
        WindowInner::from_pub(ui.window())
            .window_adapter()
            .renderer()
            .mark_dirty_region(rect.into());
    });
    let ui_font = theme.get_ui_font();
    let notes_font = theme.get_notes_font();
    let reading_font = slint::SharedString::from("PulsePad Reading");
    theme.on_label_font(move |text| {
        if renderer::notes_font::ui_alphabet(&text) {
            ui_font.clone()
        } else if renderer::notes_font::common(&text) {
            reading_font.clone()
        } else {
            notes_font.clone()
        }
    });
    ui.set_interval(cfg.refresh_seconds as i32);
    if !cfg.privacy_mask {
        ui.set_selected_interface(cfg.network.selected.as_deref().unwrap_or("").into());
    }
    ui.set_frameless(cfg.frameless);
    ui.set_grouped(cfg.group_processes_by_app);
    ui.set_github_repo(cfg.github_repo.as_str().into());
    ui.set_auto_check(cfg.auto_check_updates);
    ui.set_auto_download(cfg.auto_download_updates);
    ui.set_version(format!("v{}", update::VERSION).into());
    ui.set_note_count(memo.notes.len() as i32);
    let s = Session::new(ui, dir, autostart_file, cfg, memo)?;
    if s.cfg.borrow().github_repo.is_empty() {
        s.show_update(ui, "update.repo");
    }
    ui.set_autostart(platform::autostart_enabled(&s.autostart_file));
    s.connect(ui);
    s.focus_action(ui, "init");
    ui.set_readings(s.readings.clone().into());
    ui.set_hosts(s.host_rows.clone().into());
    ui.set_values(s.values.clone().into());
    ui.set_charts(s.charts.clone().into());
    ui.set_cards(s.cards.clone().into());
    ui.set_detail_labels(s.detail_labels.clone().into());
    ui.set_detail_values(s.detail_values.clone().into());
    ui.set_detail_pids(s.detail_pids.clone().into());
    s.render_tasks(ui);
    s.publish_clipboard(ui);
    s.render_cards(ui);
    if !s.dir.join("config.toml").exists() {
        s.save_config(ui);
    }
    Ok(s)
}

#[cfg(test)]
#[path = "../.github/memory_metric.rs"]
mod memory_metric;

#[cfg(all(test, target_os = "macos"))]
#[path = "../.github/measure_macos.rs"]
mod measure_macos;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--agent")) {
        return Ok(agent::run()?);
    }
    // A verified update must initialize its native software window before the
    // running instance commits to the handoff. Never touch user data here.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--update-check")) {
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .with_winit_window_attributes_hook(platform::window_attributes)
            .select()?;
        let ui = App::new()?;
        ui.show()?;
        let weak = ui.as_weak();
        Timer::single_shot(Duration::from_millis(100), move || {
            if let Some(ui) = weak.upgrade() {
                let _ = ui.hide();
            }
            let _ = slint::quit_event_loop();
        });
        slint::run_event_loop_until_quit()?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        let mut args = std::env::args_os().skip(1);
        if args.next().as_deref() == Some(std::ffi::OsStr::new("--desktop-entry")) {
            let path = args
                .next()
                .ok_or("--desktop-entry requires an absolute executable path")?;
            print!("{}", platform::entry(Path::new(&path))?);
            return Ok(());
        }
    }
    #[cfg(all(test, target_os = "macos"))]
    let _isolated_config = measure_macos::isolate()?;
    #[cfg(unix)]
    let term = platform::block_termination(&[libc::SIGTERM])?;
    let dir = config::directory()?;
    let Some(mut instance) = singleton::Instance::acquire(&dir)? else {
        return Ok(());
    };
    #[cfg(windows)]
    update::cleanup_previous();
    let (cfg, memo) = load(&dir)?;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(platform::window_attributes)
        .select()?;
    let ui = App::new()?;
    // CoreGraphics submits a full RGB surface for each distinct drawer height.
    // On AppKit size the native window once per result set.
    #[cfg(target_os = "macos")]
    ui.set_animate_drawer(false);
    renderer::notes_font::register(ui.window());
    let s = initialize(&ui, dir, platform::autostart_path()?, cfg, memo)?;
    #[cfg(any(target_os = "linux", windows))]
    s.gpu.borrow_mut().discover(&ui);
    instance.watch(ui.as_weak())?;
    *s.instance.borrow_mut() = Some(instance);
    #[cfg(unix)]
    let window = ui.as_weak();
    #[cfg(unix)]
    platform::watch_termination(term, move || {
        window
            .upgrade_in_event_loop(|w| w.invoke_desktop_action("quit".into()))
            .is_ok()
    })?;
    ui.show()?;
    s.restore_position(&ui);
    s.start_desktop(&ui);
    Session::apply_pin(&ui);
    let weak = ui.as_weak();
    Timer::single_shot(Duration::from_millis(100), move || {
        if let Some(ui) = weak.upgrade() {
            Session::apply_pin(&ui);
        }
    });
    s.start_clock(&ui);
    if std::env::var_os("PULSE_PAD_UPDATED_FROM").is_some() {
        std::env::remove_var("PULSE_PAD_UPDATED_FROM");
        s.show_update(&ui, "update.success");
        s.feedback(&ui, tr("update.success"));
    } else if ui.get_auto_check() && !ui.get_github_repo().is_empty() {
        s.start_update(&ui, false);
    }
    #[cfg(all(test, target_os = "macos"))]
    let measurement = measure_macos::start(&ui, &s);
    slint::run_event_loop_until_quit()?;
    s.cancel(&ui);
    if !s.flush(&ui) {
        return Err(tr("save.failed").into());
    }
    #[cfg(all(test, target_os = "macos"))]
    measurement.finish()?;
    Ok(())
}

#[cfg(test)]
mod interaction_tests;

// Exercise the CoreGraphics read/write lifetime contract on Linux as well.
#[cfg(test)]
#[path = "../crates/softbuffer/src/pixels.rs"]
mod surface_pixels;

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
#[path = "../.github/x11_frames.rs"]
mod x11_frames;
