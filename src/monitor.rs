use crate::collectors::{
    memory::GIB,
    native, network,
    summary::{Addresses, Summary},
    Detail,
};
use crate::config::Config;
use crate::renderer::{
    gauge, raster_scale,
    sparkline::{History, Plot},
};
use crate::{App, CardData, CardValues, DetailRow, InterfaceRow, Theme};
use slint::{Color, ComponentHandle};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct Monitor {
    last: Option<Instant>,
    pub memory_line: String,
    pub severity: i32,
    pub addresses: Addresses,
    history: [History; 2],
    plots: [Plot; 3],
    interfaces: InterfaceTraces,
    disk_percent: u8,
    drawn_gauge: Option<(u8, Color, usize)>,
    rates: Vec<network::Rate>,
    pub alerts: (Option<f64>, Option<f64>, Option<f64>),
    pub cards: [CardData; 4],
    pub values: [CardValues; 4],
    pub charts: [slint::Image; 4],
}

#[derive(Default)]
struct InterfaceTraces {
    history: HashMap<String, [History; 2]>,
    active: Option<String>,
    challenger: Option<(String, Instant)>,
}

impl InterfaceTraces {
    fn update(&mut self, rates: &[network::Rate], cfg: &crate::config::Network, now: Instant) {
        for r in rates {
            let history = match self.history.get_mut(&r.name) {
                Some(history) => history,
                None => self.history.entry(r.name.clone()).or_default(),
            };
            for (h, value) in history.iter_mut().zip([r.up, r.down]) {
                if r.baseline {
                    h.interrupt();
                    h.prune(now);
                } else {
                    h.push(now, value);
                }
            }
        }
        if self.history.len() > rates.len() {
            self.history.retain(|name, series| {
                if rates.iter().any(|r| r.name == *name) {
                    return true;
                }
                for h in series.iter_mut() {
                    h.interrupt();
                    h.prune(now);
                }
                !series[0].is_empty()
            });
        }
        // Rates are sorted by combined throughput. Explicit selection and link
        // loss take effect immediately; short bursts on another link do not.
        let visible = || rates.iter().filter(|r| cfg.visible(&r.name));
        let best = visible().next();
        let current = visible().find(|r| Some(&r.name) == self.active.as_ref());
        let next = if let Some(name) = &cfg.selected {
            visible().find(|r| r.name == *name)
        } else if let (Some(best), Some(current)) = (best, current) {
            if best.name != current.name && best.up + best.down > (current.up + current.down) * 1.2
            {
                match &self.challenger {
                    Some((name, since)) if name == &best.name => {
                        if now.duration_since(*since) < Duration::from_secs(4) {
                            return;
                        }
                    }
                    _ => {
                        self.challenger = Some((best.name.clone(), now));
                        return;
                    }
                }
            } else {
                self.challenger = None;
                return;
            }
            Some(best)
        } else {
            best
        };
        self.challenger = None;
        if self.active.as_ref() != next.map(|r| &r.name) {
            self.active = next.map(|r| r.name.clone());
        }
    }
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
            ("CPU", theme.get_cpu()),
            ("MEMORY", theme.get_memory()),
            ("STORAGE /", theme.get_storage()),
            ("NETWORK", theme.get_upload()),
        ]
        .map(|(title, accent)| CardData {
            title: title.into(),
            accent,
            ..Default::default()
        });
        Self {
            alerts: Default::default(),
            cards,
            values: std::array::from_fn(|_| CardValues {
                primary: "--".into(),
                ..Default::default()
            }),
            charts: Default::default(),
            severity: 0,
            memory_line: Default::default(),
            addresses: Default::default(),
            rates: Vec::new(),
            history: Default::default(),
            plots: Default::default(),
            last: None,
            interfaces: Default::default(),
            disk_percent: 0,
            drawn_gauge: None,
        }
    }

    pub fn pause(&mut self) {
        self.last = None;
        self.interfaces.challenger = None;
        for history in self
            .history
            .iter_mut()
            .chain(self.interfaces.history.values_mut().flatten())
        {
            history.interrupt();
        }
    }

    pub fn apply(
        &mut self,
        ui: &App,
        cfg: &Config,
        now: Instant,
        render: bool,
        summary: Summary,
        interval: u64,
    ) {
        self.severity = summary.severity();
        // Alerts use the raw readings regardless of which cards are visible.
        self.alerts = (
            summary.temperature,
            summary.memory.map(|m| m.percent()),
            summary.storage.map(|s| s.free_percent),
        );
        if ui.get_mini() && !render {
            ui.set_mini_cpu(
                summary
                    .cpu
                    .map(|p| format!("{p:.1}").into())
                    .unwrap_or_default(),
            );
            ui.set_mini_memory(
                summary
                    .memory
                    .map(|m| format!("{:.1}", m.used as f64 / GIB).into())
                    .unwrap_or_default(),
            );
            return;
        }
        if render {
            if self
                .last
                .is_some_and(|t| now.duration_since(t) > Duration::from_millis(interval * 1700))
            {
                self.pause();
            }
            self.last = Some(now);
            for h in &mut self.history {
                h.prune(now);
            }
        }
        let scale = raster_scale(ui.window().scale_factor());
        let show = |name: &str| !cfg.hidden.iter().any(|k| k == name);
        let theme = ui.global::<Theme>();
        if show("cpu") {
            let c = &mut self.cards[0];
            let values = &mut self.values[0];
            let (total, peak, temp) = (summary.cpu, summary.peak, summary.temperature);
            let heat = temp.unwrap_or(0.);
            c.accent = warning(
                theme.get_cpu(),
                theme.get_amber(),
                theme.get_red(),
                heat > 80.,
                heat > 90.,
            );
            values.primary = total
                .map(|p| format!("{p:.1}%"))
                .unwrap_or_else(|| "--".into())
                .into();
            let peak = peak
                .map(|p| format!("{p:.0}%"))
                .unwrap_or_else(|| "--".into());
            c.badge = temp.map(|t| format!("{t:.0}")).unwrap_or_default().into();
            values.secondary = peak.into();
            if render {
                if let Some(p) = total {
                    self.history[0].push(now, p);
                } else {
                    self.history[0].interrupt();
                }
                self.plots[0].percent(&self.history[0], &mut self.charts[0], now, c.accent, scale);
            }
        }
        if show("memory") {
            let c = &mut self.cards[1];
            let values = &mut self.values[1];
            if let Some(m) = summary.memory {
                values.primary = format!(
                    "{:.1} / {:.1} GiB",
                    m.used as f64 / GIB,
                    m.total as f64 / GIB
                )
                .into();
                c.badge = m.pressure.badge().into();
                self.memory_line = m.summary();
                if render {
                    self.history[1].push(now, m.percent());
                    self.plots[1].percent(
                        &self.history[1],
                        &mut self.charts[1],
                        now,
                        c.accent,
                        scale,
                    );
                }
            } else {
                values.primary = "--".into();
                values.secondary = Default::default();
                c.badge = Default::default();
                self.memory_line = "Swap 不可用".into();
                self.history[1].interrupt();
                if render {
                    self.plots[1].percent(
                        &self.history[1],
                        &mut self.charts[1],
                        now,
                        c.accent,
                        scale,
                    );
                }
            }
        }
        if show("storage") {
            let c = &mut self.cards[2];
            let values = &mut self.values[2];
            let used = if let Some(s) = summary.storage {
                values.primary = format!("{:.1} GiB", s.available / GIB).into();
                let percent = s.used_percent.round() as u8;
                c.gauge_label = format!("{percent}%").into();
                c.accent = warning(
                    theme.get_storage(),
                    theme.get_amber(),
                    theme.get_red(),
                    s.free_percent < 15.,
                    s.free_percent < 8.,
                );
                percent
            } else {
                values.primary = "--".into();
                values.secondary = Default::default();
                c.gauge_label = "--".into();
                0
            };
            self.disk_percent = used;
        }
        if render && show("storage") {
            let accent = self.cards[2].accent;
            let key = (self.disk_percent, accent, scale);
            if self.drawn_gauge != Some(key) {
                self.charts[2] = gauge::image(f32::from(self.disk_percent), accent, scale);
                self.drawn_gauge = Some(key);
            }
        }
        if render && show("network") {
            self.addresses = summary.addresses;
            self.rates = summary.network;
            self.interfaces.update(&self.rates, &cfg.network, now);
            let picked = self
                .rates
                .iter()
                .find(|r| Some(&r.name) == self.interfaces.active.as_ref());
            let c = &mut self.cards[3];
            let values = &mut self.values[3];
            if let Some(r) = picked {
                c.badge = cfg.network.label(&r.name).into();
                values.primary = format!("↑ {}", network::speed(r.up)).into();
                values.secondary = format!("↓ {}", network::speed(r.down)).into();
                self.plots[2].network(
                    &self.interfaces.history[&r.name],
                    &mut self.charts[3],
                    now,
                    theme.get_upload(),
                    theme.get_download(),
                    scale,
                );
            } else {
                c.badge = cfg
                    .network
                    .selected
                    .as_deref()
                    .map(|n| format!("{}（离线）", cfg.network.label(n)))
                    .unwrap_or_else(|| "无可见接口".into())
                    .into();
                values.primary = "↑ --".into();
                values.secondary = "↓ --".into();
                self.charts[3] = Default::default();
            }
        }
    }

    pub fn discover_interfaces(&mut self) {
        self.rates = native::network(&mut Default::default(), Instant::now());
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

    pub fn network_rows(&self) -> Vec<DetailRow> {
        let mut rows = Vec::new();
        for (label, addr) in [
            ("LAN", self.addresses.lan_ip),
            ("Tailscale", self.addresses.tailscale),
        ] {
            if let Some(ip) = addr {
                rows.push(DetailRow {
                    label: label.into(),
                    value: ip.to_string().into(),
                });
            }
        }
        let Some(rate) = self
            .rates
            .iter()
            .find(|r| Some(&r.name) == self.interfaces.active.as_ref())
        else {
            return rows;
        };
        let volume = |bytes: u64| {
            if bytes as f64 >= GIB {
                format!("{:.2} GiB", bytes as f64 / GIB)
            } else {
                format!("{:.2} MiB", bytes as f64 / 1_048_576.)
            }
        };
        rows.extend(
            [
                ("接口", rate.name.clone()),
                ("累计上传", volume(rate.sent)),
                ("累计下载", volume(rate.received)),
            ]
            .into_iter()
            .map(|(key, value)| DetailRow {
                label: key.into(),
                value: value.into(),
            }),
        );
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(
        state: &mut InterfaceTraces,
        cfg: &crate::config::Network,
        now: Instant,
        a: f64,
        b: f64,
    ) {
        let rate = |name: &str, up| network::Rate {
            name: name.into(),
            up,
            ..Default::default()
        };
        let rates = if a >= b {
            [rate("eth0", a), rate("tun0", b)]
        } else {
            [rate("tun0", b), rate("eth0", a)]
        };
        state.update(&rates, cfg, now);
    }

    #[test]
    fn auto_interface_requires_four_continuous_seconds_above_margin() {
        let t = Instant::now();
        let mut state = InterfaceTraces::default();
        let mut config = crate::config::Network::default();
        for (secs, b, expected) in [
            (0, 2., "eth0"),
            (1, 20., "eth0"),
            (4, 11., "eth0"),
            (5, 20., "eth0"),
            (8, 20., "eth0"),
            (9, 20., "tun0"),
            (10, 2., "tun0"),
        ] {
            sample(&mut state, &config, t + Duration::from_secs(secs), 10., b);
            assert_eq!(state.active.as_deref(), Some(expected));
        }
        config.select(Some("eth0".into()));
        sample(&mut state, &config, t + Duration::from_secs(11), 10., 200.);
        assert_eq!(state.active.as_deref(), Some("eth0"));
        config.select(None);
        config.overrides.insert("eth0".into(), false);
        sample(&mut state, &config, t + Duration::from_secs(12), 100., 2.);
        assert_eq!(state.active.as_deref(), Some("tun0"));
        state.update(&[], &config, t + Duration::from_secs(13));
        assert!(state.active.is_none() && !state.history.is_empty());
        state.update(&[], &config, t + Duration::from_secs(73));
        assert!(state.active.is_none() && state.history.is_empty());
    }

    #[test]
    fn interfaces_keep_independent_bounded_traces_even_while_filtered() {
        let t = Instant::now();
        let mut state = InterfaceTraces::default();
        let mut config = crate::config::Network::default();
        config.overrides.insert("tun0".into(), false);
        for i in 0..65 {
            sample(
                &mut state,
                &config,
                t + Duration::from_secs(i),
                i as f64,
                1000. + i as f64,
            );
        }
        for (name, base) in [("eth0", 0.), ("tun0", 1000.)] {
            let traces = &state.history[name];
            assert_eq!(
                traces[0].samples(),
                (4..65).map(|i| base + f64::from(i)).collect::<Vec<_>>()
            );
            assert_eq!(traces[1].samples(), vec![0.; 61]);
        }
    }
}
