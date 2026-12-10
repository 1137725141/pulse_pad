use crate::collectors::{
    cpu,
    memory::{Memory, GIB},
    network, storage, Detail,
};
use crate::config::Config;
use crate::renderer::{gauge, sparkline::History};
use crate::{App, CardData, DetailRow, InterfaceRow, Theme};
use slint::{Color, ComponentHandle};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Monitor {
    cpu: cpu::Cpu,
    sensors: Vec<PathBuf>,
    net: network::Network,
    last_disk: Option<Instant>,
    history: [History; 2],
    net_history: HashMap<String, [History; 2]>,
    rates: Vec<network::Rate>,
    pub cards: [CardData; 4],
}

pub fn detail(key: &str) -> Option<Detail> {
    match key {
        "cpu" => Some(Detail::Cpu),
        "memory" => Some(Detail::Memory),
        "storage" => Some(Detail::Storage),
        _ => None,
    }
}

pub fn format_rows(kind: Detail, rows: Vec<(String, f64)>) -> Vec<DetailRow> {
    rows.into_iter()
        .map(|(name, value)| {
            let value = match kind {
                Detail::Cpu => format!("{value:.1}%"),
                _ if value >= GIB => format!("{:.2} GiB", value / GIB),
                _ => format!("{:.1} MiB", value / 1_048_576.),
            };
            DetailRow {
                label: name.into(),
                value: value.into(),
            }
        })
        .collect()
}

fn warning(ok: Color, amber: Color, red: Color, warn: bool, critical: bool) -> Color {
    if critical {
        red
    } else if warn {
        amber
    } else {
        ok
    }
}

impl Monitor {
    pub fn new(ui: &App) -> Self {
        let theme = ui.global::<Theme>();
        let cards = [
            ("cpu", "CPU", theme.get_cpu()),
            ("memory", "MEMORY", theme.get_memory()),
            ("storage", "STORAGE  /", theme.get_storage()),
            ("network", "NETWORK", theme.get_upload()),
        ]
        .map(|(key, title, accent)| CardData {
            key: key.into(),
            title: title.into(),
            accent,
            shown: true,
            primary: "--".into(),
            ..Default::default()
        });
        Self {
            cards,
            cpu: Default::default(),
            net: Default::default(),
            rates: Vec::new(),
            history: Default::default(),
            sensors: cpu::temperature_paths(Path::new("/sys/class/hwmon")),
            last_disk: None,
            net_history: HashMap::new(),
        }
    }

    pub fn pause(&mut self) {
        self.cpu = Default::default();
        self.net = Default::default();
        self.history = Default::default();
        self.net_history.clear();
    }

    pub fn tick(&mut self, ui: &App, cfg: &Config, editing: bool, now: Instant) {
        let show = |name: &str| editing || !cfg.hidden.iter().any(|k| k == name);
        let theme = ui.global::<Theme>();
        if show("cpu") {
            let c = &mut self.cards[0];
            let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
            let (total, peak) = self.cpu.update(&stat);
            let temp = cpu::temperature(&self.sensors);
            let heat = temp.unwrap_or(0.);
            c.accent = warning(
                theme.get_cpu(),
                theme.get_amber(),
                theme.get_red(),
                heat > 80.,
                heat > 90.,
            );
            c.primary = total
                .map(|p| format!("{p:.1}%"))
                .unwrap_or_else(|| "--".into())
                .into();
            let peak = peak
                .map(|p| format!("{p:.0}%"))
                .unwrap_or_else(|| "--".into());
            let temp = temp
                .map(|t| format!("{t:.0}"))
                .unwrap_or_else(|| "--".into());
            c.badge = temp.into();
            c.secondary = peak.into();
            if let Some(p) = total {
                self.history[0].push(now, p);
            }
            c.chart = self.history[0].percent(now, c.accent);
        }
        if show("memory") {
            let c = &mut self.cards[1];
            if let Some(m) = fs::read_to_string("/proc/meminfo")
                .ok()
                .and_then(|s| Memory::parse(&s))
            {
                c.primary = format!(
                    "{:.1} / {:.1} GiB",
                    m.used as f64 / GIB,
                    m.total as f64 / GIB
                )
                .into();
                c.secondary = format!("{:.0}%", m.percent()).into();
                c.badge = if m.warn() { "SWAP" } else { "" }.into();
                self.history[1].push(now, m.percent());
                c.chart = self.history[1].percent(now, c.accent);
            } else {
                c.primary = "--".into();
                c.secondary = Default::default();
                c.badge = Default::default();
            }
        }
        if show("storage")
            && self
                .last_disk
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(10))
        {
            self.last_disk = Some(now);
            let c = &mut self.cards[2];
            if let Some(s) = storage::capacity() {
                c.primary = format!("{:.1} GiB", s.available / GIB).into();
                c.gauge_label = format!("{:.0}%", s.used_percent).into();
                c.accent = warning(
                    theme.get_storage(),
                    theme.get_amber(),
                    theme.get_red(),
                    s.free_percent < 15.,
                    s.free_percent < 8.,
                );
                c.chart = gauge::image(s.used_percent as f32, c.accent);
            } else {
                c.primary = "--".into();
                c.secondary = Default::default();
                c.gauge_label = "--".into();
                c.chart = gauge::image(0., c.accent);
            }
        }
        if show("network") {
            let text = fs::read_to_string("/proc/net/dev").unwrap_or_default();
            self.rates = self.net.update(&text, now);
            let mut previous = std::mem::take(&mut self.net_history);
            for r in self.rates.iter().filter(|r| cfg.network.visible(&r.name)) {
                let mut history = previous.remove(&r.name).unwrap_or_default();
                history[0].push(now, r.up);
                history[1].push(now, r.down);
                self.net_history.insert(r.name.clone(), history);
            }
            let picked = Self::selected_rate(&self.rates, cfg);
            let c = &mut self.cards[3];
            if let Some(r) = picked {
                c.title = cfg.network.label(&r.name).into();
                c.primary = format!("↑ {}", network::speed(r.up)).into();
                c.secondary = format!("↓ {}", network::speed(r.down)).into();
                c.chart = History::network(
                    &self.net_history[&r.name],
                    now,
                    theme.get_upload(),
                    theme.get_download(),
                );
            } else {
                c.title = cfg
                    .network
                    .selected
                    .as_deref()
                    .map(|n| format!("{}（离线）", cfg.network.label(n)))
                    .unwrap_or_else(|| "无可见接口".into())
                    .into();
                c.primary = "↑ --".into();
                c.secondary = "↓ --".into();
                c.chart = Default::default();
            }
        }
    }

    fn selected_rate<'a>(rates: &'a [network::Rate], cfg: &Config) -> Option<&'a network::Rate> {
        rates
            .iter()
            .filter(|r| cfg.network.visible(&r.name))
            .find(|r| {
                cfg.network
                    .selected
                    .as_ref()
                    .is_none_or(|name| *name == r.name)
            })
    }

    pub fn discover_interfaces(&mut self) {
        let text = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        self.rates = self.net.update(&text, Instant::now());
    }

    pub fn interfaces(&self, cfg: &Config) -> Vec<InterfaceRow> {
        let mut rows: Vec<_> = self
            .rates
            .iter()
            .map(|r| InterfaceRow {
                name: r.name.clone().into(),
                label: cfg.network.label(&r.name).into(),
                shown: cfg.network.visible(&r.name),
            })
            .collect();
        rows.sort_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
        rows
    }

    pub fn network_rows(&self, cfg: &Config) -> Vec<DetailRow> {
        let Some(rate) = Self::selected_rate(&self.rates, cfg) else {
            return Vec::new();
        };
        let volume = |bytes: u64| {
            if bytes as f64 >= GIB {
                format!("{:.2} GiB", bytes as f64 / GIB)
            } else {
                format!("{:.2} MiB", bytes as f64 / 1_048_576.)
            }
        };
        [
            ("接口", rate.name.clone()),
            ("累计上传", volume(rate.sent)),
            ("累计下载", volume(rate.received)),
        ]
        .into_iter()
        .map(|(key, value)| DetailRow {
            label: key.into(),
            value: value.into(),
        })
        .collect()
    }
}
