use crate::collectors::{
    memory::GIB,
    network,
    summary::{self, Summary},
    Detail,
};
use crate::config::{Config, METRIC_COUNT};
use crate::i18n::tr;
use crate::renderer::{
    gauge, raster_scale,
    sparkline::{History, Plot},
};
use crate::{App, CardData, CardValues, DetailRow, InterfaceRow, Theme};
use slint::{Color, ComponentHandle, Model, ModelNotify, ModelPeer, ModelTracker};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Slint 1.12's VecModel uses one dirty flag for every indexed binding. A
/// network sample would invalidate CPU, memory and disk even with stable
/// geometry. These four indices are permanent, independent of display order.
#[derive(Default)]
pub struct CardRows<T> {
    rows: [RefCell<T>; METRIC_COUNT],
    indexed: [ModelNotify; METRIC_COUNT],
    peers: ModelNotify,
}

impl<T> ModelTracker for CardRows<T> {
    fn attach_peer(&self, peer: ModelPeer) {
        self.peers.attach_peer(peer);
    }
    fn track_row_count_changes(&self) {} // Fixed length.
    fn track_row_data_changes(&self, row: usize) {
        if let Some(index) = self.indexed.get(row) {
            index.track_row_data_changes(row);
        }
    }
}

impl<T: Clone + PartialEq + 'static> Model for CardRows<T> {
    type Data = T;
    fn row_count(&self) -> usize {
        self.rows.len()
    }
    fn row_data(&self, row: usize) -> Option<T> {
        self.rows.get(row).map(|value| value.borrow().clone())
    }
    fn set_row_data(&self, row: usize, value: T) {
        let Some(current) = self.rows.get(row) else {
            return;
        };
        if *current.borrow() != value {
            current.replace(value);
            self.indexed[row].row_changed(row);
            self.peers.row_changed(row);
        }
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        self
    }
}

pub struct Monitor {
    last: Option<Instant>,
    pub memory_line: String,
    pub latest: Summary,
    history: [History; 2],
    // Unix time from the actual sample (also for remote hosts). The plots
    // use the monotonic clock even when the system clock is adjusted.
    stamps: std::collections::VecDeque<(Instant, u64, Option<u64>)>,
    plots: [Plot; 3],
    interfaces: InterfaceTraces,
    drawn_gauge: Option<(u8, Color, Color, usize)>,
    pub cards: [CardData; METRIC_COUNT],
    pub values: [CardValues; METRIC_COUNT],
    pub charts: [slint::Image; METRIC_COUNT],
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
        self.select(rates, cfg, now);
    }

    fn select(&mut self, rates: &[network::Rate], cfg: &crate::config::Network, now: Instant) {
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
            (tr("card.memory"), theme.get_memory()),
            (tr("card.storage"), theme.get_storage()),
            (tr("card.network"), theme.get_upload()),
        ]
        .map(|(title, accent)| CardData {
            title: title.into(),
            accent,
            ..Default::default()
        });
        Self {
            latest: Default::default(),
            cards,
            values: std::array::from_fn(|_| CardValues {
                level: 0,
                primary: "--".into(),
                ..Default::default()
            }),
            charts: Default::default(),
            memory_line: Default::default(),
            history: Default::default(),
            stamps: Default::default(),
            plots: Default::default(),
            last: None,
            interfaces: Default::default(),
            drawn_gauge: None,
        }
    }

    pub fn relabel(&mut self) {
        for (card, key) in
            self.cards[1..]
                .iter_mut()
                .zip(["card.memory", "card.storage", "card.network"])
        {
            card.title = tr(key).into();
        }
        if let Some(memory) = self.latest.memory {
            self.cards[1].badge = memory.pressure.badge().into();
            self.memory_line = memory.summary();
        } else {
            self.memory_line = tr("swap.unknown").into();
        }
    }

    pub fn pause(&mut self) {
        // Keep the timestamp of the frozen view for offline theme/scale changes.
        // interrupt() marks the next measurement as a new segment.
        self.interfaces.challenger = None;
        for history in self
            .history
            .iter_mut()
            .chain(self.interfaces.history.values_mut().flatten())
        {
            history.interrupt();
        }
    }

    pub fn age(&self, now: Instant) -> Option<Duration> {
        self.last.map(|t| now.saturating_duration_since(t))
    }

    // Sampling owns the timeline. Navigation can present the latest readings
    // again without touching the CPU and network differential counters.
    pub fn record(
        &mut self,
        network: &crate::config::Network,
        now: Instant,
        summary: Summary,
        interval: u64,
    ) {
        if summary::interrupted(self.last, now, interval) {
            self.pause();
        }
        self.last = Some(now);
        while self.stamps.len() >= 122
            || self
                .stamps
                .front()
                .is_some_and(|s| now.saturating_duration_since(s.0) > Duration::from_secs(60))
        {
            self.stamps.pop_front();
        }
        if self.stamps.back().is_some_and(|s| s.0 == now) {
            self.stamps.pop_back();
        }
        self.stamps
            .push_back((now, summary.sampled_at, summary.memory.map(|m| m.used)));
        let values = [summary.cpu, summary.memory.map(|m| m.percent())];
        for (history, value) in self.history.iter_mut().zip(values) {
            if let Some(value) = value {
                history.push(now, value);
            } else {
                history.interrupt();
                history.prune(now);
            }
        }
        self.interfaces.update(&summary.network, network, now);
        self.latest = summary;
    }

    pub fn select_interface(&mut self, cfg: &crate::config::Network) {
        if let Some(t) = self.last {
            self.interfaces.select(&self.latest.network, cfg, t);
        }
    }

    pub(crate) fn cursor(&self, index: i32, x: f32) -> Option<crate::CurveReading> {
        let now = self.last?;
        let rates = self
            .interfaces
            .active
            .as_ref()
            .and_then(|name| self.interfaces.history.get(name));
        let selected = match index {
            0 | 1 => &self.history[index as usize],
            3 => &rates?[0],
            _ => return None,
        };
        let at = selected.nearest(now, x)?;
        let (_, unix, used) = self.stamps.iter().rev().find(|v| v.0 == at)?;
        let clock = crate::memo::local_date(unix.saturating_mul(1000))?;
        let stamp = format!(
            "{:02}:{:02}:{:02}",
            clock.tm_hour, clock.tm_min, clock.tm_sec
        );
        let mut read = crate::CurveReading {
            stamp: stamp.into(),
            cpu_x: -1.,
            memory_x: -1.,
            network_x: -1.,
            ..Default::default()
        };
        if let Some((px, value)) = self.history[0].read(now, at) {
            read.cpu_x = px;
            read.cpu = format!("{value:.1}%").into();
        }
        if let (Some((px, value)), Some(used)) = (self.history[1].read(now, at), used) {
            read.memory_x = px;
            read.memory = format!("{:.2} GiB   {value:.1}%", *used as f64 / GIB).into();
        }
        if let Some(((px, up), (_, down))) =
            rates.and_then(|h| h[0].read(now, at).zip(h[1].read(now, at)))
        {
            read.network_x = px;
            read.network = format!("↑ {}   ↓ {}", network::speed(up), network::speed(down)).into();
        }
        Some(read)
    }

    pub fn peak(&self, memory: bool) -> String {
        self.history[usize::from(memory)]
            .peak()
            .map(|p| format!("60s ↑ {p:.0}%"))
            .unwrap_or_default()
    }

    pub fn render_mini(&self, ui: &App) {
        if ui.get_task_clock().task > 0 {
            return;
        }
        let layout = ui.get_mini_layout();
        if layout.network {
            let link = self
                .latest
                .network
                .iter()
                .find(|r| Some(&r.name) == self.interfaces.active.as_ref());
            ui.set_mini_up(
                link.map(|r| network::compact_speed(r.up))
                    .unwrap_or_else(|| "--".into())
                    .into(),
            );
            ui.set_mini_down(
                link.map(|r| network::compact_speed(r.down))
                    .unwrap_or_else(|| "--".into())
                    .into(),
            );
        }
        if layout.cpu {
            ui.set_mini_cpu(
                self.latest
                    .cpu
                    .map(|p| format!("{p:.1}").into())
                    .unwrap_or_default(),
            );
        }
        if layout.memory {
            ui.set_mini_memory(
                self.latest
                    .memory
                    .map(|m| format!("{:.1}", m.used as f64 / GIB).into())
                    .unwrap_or_default(),
            );
        }
    }

    pub fn render(&mut self, ui: &App, cfg: &Config) {
        let Some(now) = self.last else { return };
        let summary = &self.latest;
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
            if let Some(percent) = total {
                values.level = percent.round() as i32;
                values.primary = format!("{percent:.1}%").into();
            } else {
                values.level = 0;
                values.primary = "--".into();
            }
            let peak = peak
                .map(|p| format!("{p:.0}%"))
                .unwrap_or_else(|| "--".into());
            c.badge = temp.map(|t| format!("{t:.0}")).unwrap_or_default().into();
            values.secondary = peak.into();
            self.plots[0].percent(&self.history[0], &mut self.charts[0], now, c.accent, scale);
        }
        if show("memory") {
            let c = &mut self.cards[1];
            c.accent = theme.get_memory();
            let values = &mut self.values[1];
            if let Some(m) = summary.memory {
                values.level = m.percent().round() as i32;
                values.primary = format!(
                    "{:.1} / {:.1} GiB",
                    m.used as f64 / GIB,
                    m.total as f64 / GIB
                )
                .into();
                c.critical = m.pressure == crate::collectors::memory::Pressure::Critical;
                c.badge = m.pressure.badge().into();
                self.memory_line = m.summary();
            } else {
                values.primary = "--".into();
                values.secondary = Default::default();
                c.critical = false;
                c.badge = Default::default();
                self.memory_line = tr("swap.unknown").into();
            }
            self.plots[1].percent(&self.history[1], &mut self.charts[1], now, c.accent, scale);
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
                c.accent = theme.get_storage();
                0
            };
            let track = theme.get_gauge_track();
            let key = (used, c.accent, track, scale);
            if self.drawn_gauge != Some(key) {
                self.charts[2] = gauge::image(f32::from(used), c.accent, track, scale);
                self.drawn_gauge = Some(key);
            }
        }
        if show("network") {
            let picked = summary
                .network
                .iter()
                .find(|r| Some(&r.name) == self.interfaces.active.as_ref());
            let c = &mut self.cards[3];
            c.accent = theme.get_upload();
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
                    .map(|n| msg!("net.offline", name = cfg.network.label(n)))
                    .unwrap_or_else(|| tr("net.none").into())
                    .into();
                values.primary = "↑ --".into();
                values.secondary = "↓ --".into();
                self.charts[3] = Default::default();
            }
        }
    }

    pub fn interfaces(&self, cfg: &Config) -> Vec<InterfaceRow> {
        let mut rows: Vec<_> = self
            .latest
            .network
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

    pub fn network_rows(&self, remote: bool, masked: bool) -> Vec<DetailRow> {
        let mut rows = Vec::new();
        for (label, addr) in [
            ("LAN", self.latest.addresses.lan_ip),
            ("Tailscale", self.latest.addresses.tailscale),
        ] {
            if let Some(ip) = addr {
                rows.push(DetailRow {
                    label: label.into(),
                    value: if masked {
                        "•••".into()
                    } else {
                        ip.to_string().into()
                    },
                });
            }
        }
        // The local desktop renders the two periods as interactive controls.
        // Leave the read-only remote rows exactly as they are.
        if let Some(totals) = self.latest.traffic.filter(|_| remote) {
            for (label, bytes) in [
                (tr("time.today"), totals.today),
                (tr("time.month"), totals.month),
            ] {
                rows.push(DetailRow {
                    label: if totals.persistent {
                        label.into()
                    } else {
                        msg!("net.unsaved", label = label).into()
                    },
                    value: bytes.label().into(),
                });
            }
        }
        let Some(rate) = self
            .latest
            .network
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
                (
                    tr("net.interface"),
                    if masked {
                        "•••".into()
                    } else {
                        rate.name.clone()
                    },
                ),
                (tr("net.sent"), volume(rate.sent)),
                (tr("net.received"), volume(rate.received)),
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
