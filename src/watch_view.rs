//! Detail and pinned rows for the local CPU/Memory drawers.
//! Only explicit app pins survive a restart. Samples and process IDs never do.
use crate::i18n::tr;
use crate::{
    collectors::{
        memory::GIB,
        summary,
        watch::{Target, Usage},
    },
    renderer::{
        raster_scale,
        sparkline::{History, Plot},
    },
    App, DetailRow, Inspection, ProcessPanel, Session, Theme,
};
use slint::{ComponentHandle, Model, TimerMode};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

struct Follow {
    target: Target,
    pinned: bool,
    last: Option<Instant>,
    usage: Option<Usage>,
    history: [History; 2],
    charts: [slint::Image; 2],
    plots: [Plot; 2],
}

fn bytes(n: u64) -> String {
    if n as f64 >= GIB {
        format!("{:.2} GiB", n as f64 / GIB)
    } else {
        format!("{:.1} MiB", n as f64 / 1_048_576.)
    }
}

impl Follow {
    fn new(target: Target, pinned: bool) -> Self {
        Self {
            target,
            pinned,
            last: None,
            usage: None,
            history: Default::default(),
            charts: Default::default(),
            plots: Default::default(),
        }
    }
    fn sample(&mut self, at: Instant, usage: Usage) {
        let gap = self
            .last
            .replace(at)
            .is_some_and(|prev| at.saturating_duration_since(prev) > Duration::from_secs(6));
        for (series, value) in self
            .history
            .iter_mut()
            .zip([usage.cpu, usage.bytes().map(|n| n as f64)])
        {
            if gap || value.is_none() {
                series.interrupt();
            }
            if let Some(v) = value {
                series.push(at, v);
            } else {
                series.prune(at);
            }
        }
        self.usage = Some(usage);
    }
    fn values(&self) -> (String, String) {
        let Some(usage) = &self.usage else {
            return ("—".into(), tr("diagnosis.wait").into());
        };
        if usage.count == 0 {
            return ("—".into(), tr("watch.stopped").into());
        }
        (
            usage.cpu.map_or_else(|| "—".into(), |v| format!("{v:.1}%")),
            usage.bytes().map_or_else(|| "—".into(), bytes),
        )
    }
    fn panel(&mut self, ui: &App) -> ProcessPanel {
        let theme = ui.global::<Theme>();
        let scale = raster_scale(ui.window().scale_factor());
        let (cpu, memory) = self.values();
        let usage = self.usage.as_ref();
        let count = usage.map_or(0, |v| v.count);
        let identity = if let Some(id) = self.target.process {
            format!("PID {}", id.pid)
        } else {
            crate::i18n::plural("watch.processes", count)
        };
        let life = usage.and_then(|u| u.age).map_or_else(
            || "—".into(),
            |v| {
                if v < 60 {
                    msg!("time.seconds", seconds = v)
                } else if v < 3600 {
                    msg!("time.min_sec", minutes = v / 60, seconds = v % 60)
                } else {
                    crate::collectors::traffic::uptime_label(v)
                }
            },
        );
        let info = if count == 0 {
            if self.target.process.is_some() {
                format!("{identity}  ·  {memory}")
            } else {
                memory.clone()
            }
        } else if self.target.process.is_none() && count > 1 {
            msg!("watch.oldest", identity = identity, life = life)
        } else {
            msg!("watch.runtime", identity = identity, life = life)
        };
        let peak_cpu = self.history[0]
            .peak()
            .map_or_else(|| "—".into(), |p| format!("{p:.1}%"));
        let peak_mem = self.history[1]
            .peak()
            .map_or_else(|| "—".into(), |p| bytes(p as u64));
        if let Some(at) = self.last {
            for (i, color) in [theme.get_cpu(), theme.get_memory()]
                .into_iter()
                .enumerate()
            {
                self.plots[i].relative(&self.history[i], &mut self.charts[i], at, color, scale);
            }
        }
        ProcessPanel {
            label: self.target.name.as_str().into(),
            pinned: self.pinned,
            info: info.into(),
            cpu: cpu.into(),
            memory: if count == 0 {
                "—".into()
            } else {
                memory.into()
            },
            cpu_chart: self.charts[0].clone(),
            memory_chart: self.charts[1].clone(),
            peak_cpu: peak_cpu.into(),
            peak_memory: peak_mem.into(),
            hint: if self.target.process.is_some() {
                tr("watch.session")
            } else {
                tr("watch.persist")
            }
            .into(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Follows {
    pub rows: Rc<slint::VecModel<DetailRow>>,
    items: Vec<Follow>,
    selected: Option<Target>,
    pub groups: Vec<String>,
}
impl Follows {
    pub fn new(apps: &[String]) -> Self {
        Self {
            items: apps
                .iter()
                .map(|name| {
                    Follow::new(
                        Target {
                            name: name.clone(),
                            process: None,
                        },
                        true,
                    )
                })
                .collect(),
            ..Default::default()
        }
    }
    pub fn targets(&self) -> Vec<Target> {
        self.items.iter().map(|v| v.target.clone()).collect()
    }
    fn select(&mut self, key: Target) {
        self.items.retain(|v| v.pinned || v.target == key);
        if !self.items.iter().any(|v| v.target == key) {
            self.items.push(Follow::new(key.clone(), false));
        }
        self.selected = Some(key);
    }
    fn close(&mut self) {
        self.selected = None;
        self.items.retain(|v| v.pinned);
    }
    fn toggle(&mut self) -> bool {
        let full = self.items.iter().filter(|v| v.pinned).count() >= 3;
        let Some(item) = self
            .items
            .iter_mut()
            .find(|v| Some(&v.target) == self.selected.as_ref())
        else {
            return false;
        };
        if full && !item.pinned {
            return false;
        }
        item.pinned = !item.pinned;
        true
    }
    pub fn interrupt(&mut self) {
        for v in &mut self.items {
            for h in &mut v.history {
                h.interrupt();
            }
            v.usage = None;
        }
    }
    pub fn accept(&mut self, data: Vec<(Target, Usage)>) {
        if data.is_empty() {
            return;
        }
        let now = summary::now();
        for (target, usage) in data {
            if let Some(v) = self.items.iter_mut().find(|v| v.target == target) {
                v.sample(now, usage);
            }
        }
    }
    pub fn visible(&self) -> bool {
        self.selected.is_some()
    }
}

impl Session {
    fn watch_allowed(&self, ui: &App) -> bool {
        self.selected.get() == 0
            && !ui.get_vps()
            && !ui.get_masked()
            && !self.locked.get()
            && !self.view_paused.get()
            && matches!(ui.get_drawer_key().as_str(), "cpu" | "memory")
    }
    pub fn watch_targets(&self, ui: &App) -> Vec<Target> {
        if self.watch_allowed(ui) {
            self.follows.borrow().targets()
        } else {
            Vec::new()
        }
    }
    pub fn render_watches(&self, ui: &App) {
        let global = ui.global::<Inspection>();
        if !self.watch_allowed(ui) {
            if !global.get_process().label.is_empty() {
                global.set_process(Default::default());
            }
            if global.get_pins().row_count() > 0 {
                self.follows.borrow().rows.clear();
            }
            return;
        }
        let mut state = self.follows.borrow_mut();
        let active = state.selected.clone();
        if let Some(item) = state
            .items
            .iter_mut()
            .find(|v| Some(&v.target) == active.as_ref())
        {
            let panel = item.panel(ui);
            if global.get_process() != panel {
                global.set_process(panel);
            }
        } else if !global.get_process().label.is_empty() {
            global.set_process(Default::default());
        }
        let mut count = 0;
        for item in state.items.iter().filter(|v| v.pinned) {
            let (cpu, mem) = item.values();
            let label = if let Some(id) = item.target.process {
                format!("{} · {}", item.target.name, id.pid)
            } else {
                item.target.name.clone()
            };
            crate::update_row(
                &state.rows,
                count,
                DetailRow {
                    label: label.into(),
                    value: format!("{cpu}   {mem}").into(),
                },
            );
            count += 1;
        }
        while state.rows.row_count() > count {
            state.rows.remove(state.rows.row_count() - 1);
        }
    }
    pub fn close_watch(&self, ui: &App) {
        self.click_timer.stop();
        self.follows.borrow_mut().close();
        self.render_watches(ui);
    }
    pub fn inspect_rank(self: &Rc<Self>, ui: &App, row: usize, double: bool, value: bool) {
        if !self.watch_allowed(ui)
            || self.follows.borrow().visible()
            || !ui.get_detail_status().is_empty()
        {
            return;
        }
        if double {
            if let Some(text) = if value {
                self.detail_values.row_data(row)
            } else {
                self.detail_labels.row_data(row)
            } {
                ui.invoke_copy_reading(text);
            }
            return;
        }
        if value {
            return;
        }
        let key = if ui.get_grouped() {
            let Some(name) = self.follows.borrow().groups.get(row).cloned() else {
                return;
            };
            Target {
                name,
                process: None,
            }
        } else {
            let Some(id) = self
                .identities
                .borrow()
                .get(row)
                .copied()
                .filter(|id| id.born != 0)
            else {
                return;
            };
            let Some(name) = self.detail_labels.row_data(row) else {
                return;
            };
            Target {
                name: name.to_string(),
                process: Some(id),
            }
        };
        let weak = Rc::downgrade(self);
        self.click_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(300),
            move || {
                let Some(s) = weak.upgrade() else {
                    return;
                };
                let Some(ui) = s.ui.upgrade() else {
                    return;
                };
                if s.watch_allowed(&ui) {
                    s.reset_confirmation(&ui);
                    s.follows.borrow_mut().select(key.clone());
                    s.render_watches(&ui);
                }
            },
        );
    }
    pub fn manage_watch(&self, ui: &App, action: &str, index: i32) {
        if !self.watch_allowed(ui) {
            return;
        }
        self.click_timer.stop();
        let mut watches = self.follows.borrow_mut();
        match action {
            "back" => watches.close(),
            "select" => {
                let Some(key) = watches
                    .items
                    .iter()
                    .filter(|v| v.pinned)
                    .nth(index as usize)
                    .map(|v| v.target.clone())
                else {
                    return;
                };
                watches.select(key);
                self.reset_confirmation(ui);
            }
            "copy" => {
                let Some(key) = &watches.selected else {
                    return;
                };
                let name = key.name.as_str().into();
                drop(watches);
                ui.invoke_copy_reading(name);
                return;
            }
            "pin" => {
                if !watches.toggle() {
                    self.feedback(ui, tr("watch.limit"));
                    return;
                }
                let apps: Vec<_> = watches
                    .items
                    .iter()
                    .filter(|v| v.pinned && v.target.process.is_none())
                    .map(|v| v.target.name.clone())
                    .collect();
                if apps != self.cfg.borrow().watched_apps {
                    self.cfg.borrow_mut().watched_apps = apps;
                    self.save_config(ui);
                }
            }
            _ => return,
        }
        drop(watches);
        self.render_watches(ui);
    }
}
