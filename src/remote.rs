//! Read-only hosts. The GUI thread owns all models. Each request is bounded,
//! carries its drawer generation, and returns only plain Rust data.
use crate::i18n::tr;
mod alerts;
mod configure;
mod diagnosis;
mod history;
mod quota;
mod resources;
mod route;
#[cfg(unix)]
mod routes;
#[cfg(windows)]
use route as routes;
mod transport;
mod trend;
use crate::{
    agent::{credential, Rows},
    collectors::{
        summary::{now, Summary},
        Detail,
    },
    monitor::{self, Monitor},
    probes, update_row, AgentTraffic, App, LinkReading, LinkState, ServerRow, Session, TrafficView,
};
use configure::endpoint;
pub(crate) use configure::{guide_command, is_guide_command, LOCAL_UPGRADE};
pub(super) use configure::{HostForm, LIMIT};
pub(crate) use history::Journal;
use quota::Quota;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use slint::{ComponentHandle, Model};
use std::{
    path::PathBuf,
    sync::{mpsc, Arc, OnceLock},
    time::{Duration, Instant},
};

// Preserve extension fields in config.toml without copying them into the
// event journal, where only the typed, non-identifying quota belongs.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct HostSection<T> {
    #[serde(flatten)]
    value: T,
    #[serde(flatten)]
    extensions: toml::Table,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct HostConfig {
    pub name: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_address: Option<String>,
    #[serde(rename = "token")]
    pub inline_key: Option<String>,
    pub token_file: Option<PathBuf>,
    #[serde(default = "default_interval")]
    pub poll_interval_secs: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<HostSection<Quota>>,
    #[serde(default)]
    policy: HostSection<alerts::Policy>,
    #[serde(flatten)]
    extensions: toml::Table,
}
fn default_interval() -> u64 {
    5
}

impl HostConfig {
    fn quota(&self) -> Option<Quota> {
        self.quota.as_ref().map(|section| section.value)
    }

    fn period(&self, active: bool, background: bool) -> Option<Duration> {
        if self.paused || (!active && !(background && self.metrics())) {
            return None;
        }
        let minimum = if active { 1 } else { 30 };
        Some(Duration::from_secs(
            self.poll_interval_secs.clamp(minimum, 3600),
        ))
    }
}

const CHECK_ADDRESS: &str = "remote.address";
const CHECK_TOKEN: &str = "remote.token";
const PRIVATE_ONLY: &str = "remote.private";
const TIMEOUT: &str = "remote.timeout";
const LOCAL_DOWN: &str = "remote.local_network";
const WARMING: &str = "diagnosis.wait";
const AUTH_FAILED: &str = "remote.auth";

fn usable_address(name: &str, addr: std::net::IpAddr) -> bool {
    // Tunnel addresses can survive a Wi-Fi disconnect. Only infer a local
    // outage when the OS can enumerate interfaces and none has a usable IP.
    ![
        "utun",
        "tun",
        "tailscale",
        "veth",
        "docker",
        "br-",
        "virbr",
        "awdl",
        "llw",
        "bridge",
        "wg",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
        && !addr.is_loopback()
        && !addr.is_unspecified()
        && !addr.is_multicast()
        && match addr {
            std::net::IpAddr::V4(v) => !v.is_link_local() && !v.is_broadcast(),
            std::net::IpAddr::V6(v) => !v.is_unicast_link_local(),
        }
}
fn local_outage(target: &str) -> bool {
    let Ok((base, _)) = endpoint(target) else {
        return false;
    };
    if base.parse::<ureq::http::Uri>().ok().is_some_and(|uri| {
        uri.host().is_some_and(|name| {
            name.eq_ignore_ascii_case("localhost")
                || name
                    .trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.to_canonical().is_loopback())
        })
    }) {
        return false;
    }
    let mut connected = false;
    crate::collectors::summary::for_each_address(|name, addr| {
        connected |= usable_address(name, addr)
    }) && !connected
}
#[derive(PartialEq, Eq, Debug)]
enum Outcome {
    Ignore,
    Api,
    Online,
    Failed,
}
fn outcome(problem: &str, connected: bool) -> Outcome {
    if problem.is_empty() {
        Outcome::Online
    } else if matches!(
        problem,
        LOCAL_DOWN | CHECK_ADDRESS | CHECK_TOKEN | PRIVATE_ONLY
    ) {
        Outcome::Ignore
    } else if connected {
        Outcome::Api
    } else {
        Outcome::Failed
    }
}

struct Client {
    http: ureq::Agent,
    base: String,
    key: String,
    handshake: Arc<OnceLock<probes::Sample>>,
}
impl Client {
    fn new(cfg: &HostConfig) -> Result<Self, &'static str> {
        let (base, _) = endpoint(&cfg.url).map_err(|_| CHECK_ADDRESS)?;
        let dual = !cfg.public_input().is_empty();
        transport::validate_target(&base, dual).map_err(|_| PRIVATE_ONLY)?;
        let key = credential(cfg.token_file.as_deref(), cfg.inline_key.as_deref())
            .map_err(|_| CHECK_TOKEN)?;
        // An agent request must never follow a redirect or inherit a proxy.
        let config = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(3)))
            .timeout_connect(Some(Duration::from_millis(1500)))
            .timeout_resolve(Some(Duration::from_millis(1500)))
            .build();
        let (http, handshake) = transport::agent(config, dual);
        Ok(Self {
            http,
            base,
            key,
            handshake,
        })
    }
    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, &'static str> {
        let mut response = self
            .http
            .get(format!("{}{path}", self.base))
            .header("Authorization", format!("Bearer {}", self.key))
            .call()
            .map_err(|err| match err {
                ureq::Error::StatusCode(401 | 403) => AUTH_FAILED,
                ureq::Error::Timeout(_) => TIMEOUT,
                ureq::Error::Other(e) if e.is::<transport::PublicTarget>() => PRIVATE_ONLY,
                _ => "remote.agent",
            })?;
        match response.status().as_u16() {
            202 => Ok(None),
            200 => {
                let bytes = response
                    .body_mut()
                    .with_config()
                    .limit(128 * 1024)
                    .read_to_vec()
                    .map_err(|_| "remote.response")?;
                serde_json::from_slice(&bytes)
                    .map(Some)
                    .map_err(|_| "remote.response")
            }
            _ => Err("remote.response"),
        }
    }
    fn top(
        &self,
        kind: Detail,
        grouped: bool,
        refresh: bool,
    ) -> Result<Option<Rows>, &'static str> {
        let path = match kind {
            Detail::Cpu => format!("/v1/top/cpu?grouped={grouped}"),
            Detail::Memory => format!("/v1/top/memory?grouped={grouped}"),
            Detail::Storage if refresh => "/v1/top/storage?refresh=true".into(),
            Detail::Storage => "/v1/top/storage".into(),
        };
        let rows = self.get::<Rows>(&path)?;
        if rows.as_ref().is_some_and(|v| {
            v.len() > if kind == Detail::Storage { 5 } else { 10 }
                || v.iter().any(|(name, _)| name.len() > 512)
        }) {
            return Err("remote.response");
        }
        Ok(rows)
    }
}

struct Reply {
    generation: u64,
    ping: Option<probes::Sample>,
    route: Option<routes::Route>,
    problem: &'static str,
    summary: Option<Summary>,
    detail: Option<(Detail, Result<Option<Rows>, &'static str>)>,
}
impl Reply {
    fn read(
        cfg: &HostConfig,
        kind: Option<Detail>,
        generation: u64,
        grouped: bool,
        refresh: bool,
        paths: &routes::Batch,
    ) -> Self {
        let mut reply = Self {
            generation,
            ping: None,
            route: None,
            problem: "",
            summary: None,
            detail: None,
        };
        if let Err(problem) = reply.fetch(cfg, kind, grouped, refresh) {
            reply.problem = if outcome(problem, reply.ping.is_some()) == Outcome::Failed
                && local_outage(&cfg.url)
            {
                LOCAL_DOWN
            } else {
                problem
            };
        } else if reply.summary.is_some() {
            reply.route = reply
                .ping
                .and_then(|p| p.peer)
                .and_then(|ip| paths.lookup(ip));
        }
        reply
    }

    fn fetch(
        &mut self,
        cfg: &HostConfig,
        kind: Option<Detail>,
        grouped: bool,
        refresh: bool,
    ) -> Result<(), &'static str> {
        if !cfg.metrics() {
            let (_, address) = endpoint(&cfg.url).map_err(|_| CHECK_ADDRESS)?;
            self.ping = Some(
                probes::service(&address, transport::private).map_err(|err| match err.kind() {
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => TIMEOUT,
                    _ => "remote.failed",
                })?,
            );
            return Ok(());
        }
        let client = Client::new(cfg)?;
        let response = client.get::<Summary>("/v1/summary");
        self.ping = client.handshake.get().copied();
        let s = response?.ok_or(WARMING)?;
        if !quota::valid_days(&s.daily)
            || s.network.len() > 256
            || s.network
                .iter()
                .any(|r| r.name.len() > 128 || r.up < 0. || r.down < 0.)
        {
            return Err("remote.response");
        }
        self.summary = Some(s);
        self.detail = kind.map(|k| (k, client.top(k, grouped, refresh)));
        Ok(())
    }
}

#[derive(Default)]
pub struct Host {
    pub monitor: Option<Monitor>,
    last_attempt: Option<Instant>,
    last_seen: Option<Instant>,
    failed: Option<Instant>,
    severity: i32,
    usage: Option<[f32; 3]>,
    ping: Option<LinkReading>,
    last_latency: Option<u64>,
    latency: probes::Median,
    primary: trend::Trend,
    comparison: trend::Trend,
    primary_stats: history::Line,
    public_stats: history::Line,
    last_comparison: Option<Instant>,
    last_service_event: Option<history::Event>,
    watch: alerts::Watch,
    uptime: Option<u64>,
    traffic: Option<crate::collectors::traffic::Totals>,
    sampled: u64,
    stale_sample: bool,
    advisory: crate::collectors::summary::Advisory,
    resource_plot: Option<resources::ChartKey>,
    daily: Vec<crate::collectors::traffic::Daily>,
    key: String,
    route_event: Option<history::Event>,
    request_interval: Duration,
    timed_out: bool,
    route: Option<routes::Route>,
    public: Option<(String, probes::Check)>,
    problem: &'static str,
    pending: Option<mpsc::Receiver<Reply>>,
    refresh: bool,
}
impl Host {
    fn public_probe(cfg: &HostConfig) -> Option<(String, probes::Check)> {
        cfg.public_endpoint()
            .ok()
            .flatten()
            .map(|address| (address, probes::Check::public()))
    }

    pub(super) fn new(cfg: &HostConfig) -> Self {
        Self {
            public: Self::public_probe(cfg),
            key: Journal::key(cfg),
            ..Default::default()
        }
    }

    pub(super) fn pause(&mut self) {
        if let Some(m) = &mut self.monitor {
            m.pause();
        }
    }
    fn record_ping(
        &mut self,
        ping: Option<probes::Sample>,
        route: Option<routes::Route>,
        t: Instant,
        interval: Duration,
    ) {
        self.last_latency = ping.and_then(|s| s.ms);
        self.route_event = self.primary.push(t, interval, ping, route.as_ref());
        if ping.is_none() || self.route != route || !self.problem.is_empty() {
            self.latency = probes::Median::default();
        }
        self.route = route;
        self.ping = ping.map(|sample| self.latency.push(sample, t, interval));
    }
    fn budget(&self, cfg: &HostConfig) -> Option<(Quota, quota::Usage)> {
        let q = cfg.quota()?;
        Some((q, q.usage(self.traffic, &self.daily, self.sampled)?))
    }
    fn stale(&self, t: Instant) -> bool {
        self.stale_sample
            || self.last_seen.is_some_and(|seen| {
                t.saturating_duration_since(seen)
                    > self.request_interval.max(Duration::from_secs(5)) * 2 + Duration::from_secs(5)
            })
    }
    fn traffic_state(&self, cfg: &HostConfig, stale: bool) -> AgentTraffic {
        // age can be the time since a failed attempt, even with no summary.
        // Do not suggest a program update to fix a connection or login error.
        if cfg.paused
            || !cfg.metrics()
            || self.failed.is_some()
            || stale
            || !self.problem.is_empty()
        {
            AgentTraffic::Unavailable
        } else if self.usage.is_none() {
            AgentTraffic::Waiting
        } else if !self.daily.is_empty() {
            AgentTraffic::Daily
        } else if self.traffic.is_some() {
            AgentTraffic::Totals
        } else if self.uptime.is_some() {
            AgentTraffic::NoAdapter
        } else {
            AgentTraffic::Missing
        }
    }
    fn row(&self, cfg: &HostConfig, t: Instant) -> ServerRow {
        let budget = cfg
            .quota()
            .map(|q| {
                q.card(
                    self.budget(cfg).map(|(_, v)| v),
                    self.daily.is_empty() && self.traffic.is_some(),
                )
            })
            .unwrap_or_default();
        let age = |start: Instant| {
            let s = t.saturating_duration_since(start).as_secs();
            if s < 60 {
                format!("{s}s")
            } else {
                format!("{}m", s / 60)
            }
        };
        // A reachable port and a failed API request are different states.
        let stale = !cfg.paused && self.failed.is_none() && self.stale(t);
        let level = if cfg.paused {
            -1
        } else if stale || (self.failed.is_some() && self.ping.is_some()) {
            1
        } else if self.failed.is_some() || self.last_seen.is_none() {
            -1
        } else {
            // The client knows about sustained CPU load, which cannot be
            // inferred from a single summary or by an older agent.
            self.severity
                .max(i32::from(self.watch.resource_alert()))
                .max(budget.level)
        };
        let age = self
            .last_seen
            .or(self.failed.filter(|_| self.ping.is_none()))
            .map(age)
            .unwrap_or_default();
        let [cpu, memory, disk] = self.usage.unwrap_or([-1.; 3]);
        let ping = match &self.ping {
            Some(reading) => reading.clone(),
            None if matches!(self.problem, PRIVATE_ONLY | CHECK_TOKEN | CHECK_ADDRESS) => {
                LinkReading {
                    status: LinkState::Invalid,
                    ..Default::default()
                }
            }
            None if self.problem == TIMEOUT => LinkReading {
                status: LinkState::Timeout,
                ..Default::default()
            },
            None if self.failed.is_some() => LinkReading {
                status: LinkState::Offline,
                ..Default::default()
            },
            None => LinkReading::default(),
        };
        let public_ping = match &self.public {
            Some((_, check)) if self.comparison_fresh(t, cfg) => check.reading(),
            Some(_) => LinkReading::default(),
            None if !cfg.public_input().is_empty() => LinkReading {
                status: LinkState::Invalid,
                ..Default::default()
            },
            None => LinkReading::default(),
        };
        // When upgrading a TCP-only card, offer its existing service only in
        // the optional comparison field. The agent address starts empty.
        let public_address = if cfg.metrics() {
            cfg.public_input().into()
        } else {
            endpoint(&cfg.url)
                .ok()
                .map(|(_, address)| address)
                .filter(|address| !address.ends_with(":19190"))
                .unwrap_or_default()
                .into()
        };
        let problem = if outcome(self.problem, self.ping.is_some()) == Outcome::Failed {
            if self.comparison_fresh(t, cfg)
                && matches!(public_ping.status, LinkState::Connected | LinkState::Slow)
            {
                "remote.unreachable"
            } else if self.problem == TIMEOUT {
                "diagnosis.connect_timeout"
            } else {
                "diagnosis.connect_failed"
            }
        } else if stale && self.problem.is_empty() {
            "diagnosis.stale"
        } else if self.problem == TIMEOUT && self.ping.is_some() {
            "diagnosis.timeout"
        } else {
            self.problem
        };
        ServerRow {
            delay: cfg.policy.value.delay() as i32,
            recovery: cfg.policy.value.recovery,
            quiet: cfg.policy.value.quiet,
            resources: cfg.policy.value.resources,
            traffic_alerts: cfg.policy.value.traffic,
            budget,
            traffic: self.traffic_state(cfg, stale),
            name: cfg.name.as_str().into(),
            url: cfg.url.as_str().into(),
            metrics: cfg.metrics(),
            paused: cfg.paused,
            uptime: self
                .uptime
                .map(crate::collectors::traffic::uptime_label)
                .unwrap_or_default()
                .into(),
            today: self
                .traffic
                .map(|v| v.today.label())
                .unwrap_or_default()
                .into(),
            month: self
                .traffic
                .map(|v| v.month.label())
                .unwrap_or_default()
                .into(),
            saved: self.traffic.is_some_and(|v| v.persistent),
            cpu,
            memory,
            disk,
            ping,
            route: self.route.as_ref().map_or("", routes::Route::code).into(),
            public_address,
            public_ping,
            problem: tr(problem).into(),
            age: age.into(),
            level,
        }
    }
    fn record(&mut self, t: Instant, sample: Option<&Summary>) {
        if let Some(m) = sample {
            // A host clock ahead of ours cannot create negative ages.
            let wall = crate::memo::now() / 1000;
            self.stale_sample = !resources::fresh(m.sampled_at, wall);
            self.advisory = m.advisory();
            let age = wall.saturating_sub(m.sampled_at);
            self.last_seen = Some(t.checked_sub(Duration::from_secs(age)).unwrap_or(t));
            self.severity = self.advisory.severity();
            self.uptime = m.uptime_secs;
            self.traffic = m.traffic;
            self.sampled = m.sampled_at;
            self.daily.clone_from(&m.daily);
            let percent = |v: Option<f64>| v.map_or(-1., |n| n.clamp(0., 100.) as f32);
            self.usage = Some([
                percent(m.cpu),
                percent(m.memory.map(|v| v.percent())),
                percent(m.storage.map(|v| v.used_percent)),
            ]);
            self.failed = None;
        } else {
            self.failed.get_or_insert(t);
            self.route = None;
            self.latency = probes::Median::default();
            if let Some(m) = &mut self.monitor {
                m.pause();
            }
        }
    }

    fn collect_public(&mut self, t: Instant, interval: Duration, journal: &mut Journal) {
        if let Some((address, check)) = &mut self.public {
            if let Some(result) = check.measurement() {
                self.last_comparison = Some(t);
                if result.is_none() && local_outage(address) {
                    self.public_stats = Default::default();
                    self.comparison.pause();
                    return;
                }
                self.comparison.push(t, interval, result, None);
                let measurement = self
                    .public_stats
                    .sample(t, interval, result.and_then(|s| s.ms));
                journal.measure(
                    &self.key,
                    crate::memo::now() / 1000,
                    Some(address),
                    measurement,
                );
            }
        }
    }

    fn set_paused(&mut self, cfg: &HostConfig) {
        self.pause();
        self.watch.pause();
        self.last_comparison = None;
        self.primary_stats = Default::default();
        self.public_stats = Default::default();
        self.primary.pause();
        self.comparison.pause();
        self.pending = None;
        self.ping = None;
        self.route = None;
        self.failed = None;
        self.problem = "";
        self.latency = Default::default();
        self.public = Self::public_probe(cfg);
        self.last_attempt = None;
        self.refresh = false;
    }

    fn launch(
        &mut self,
        ui: &App,
        cfg: &HostConfig,
        kind: Option<Detail>,
        generation: u64,
        t: Instant,
        paths: Arc<routes::Batch>,
    ) {
        let cfg = cfg.clone();
        let weak = ui.as_weak();
        let grouped = ui.get_grouped();
        let refresh = std::mem::take(&mut self.refresh);
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.last_attempt = Some(t);
        self.timed_out = false;
        let result = std::thread::Builder::new()
            .name("pulse-host".into())
            .spawn(move || {
                let reply = Reply::read(&cfg, kind, generation, grouped, refresh, &paths);
                if tx.send(reply).is_ok() {
                    let _ = weak.upgrade_in_event_loop(|w| w.invoke_worker_ready());
                }
            });
        if result.is_err() {
            self.pending = None;
            self.problem = "remote.lost";
            self.ping = None;
            self.record(t, None);
        }
    }
}

impl Session {
    pub(super) fn publish_hosts(&self) {
        let cfg = self.cfg.borrow();
        let t = now();
        let hosts = self.hosts.borrow();
        for (i, (host, conf)) in hosts.iter().zip(&cfg.remote_hosts).enumerate() {
            let mut row = host.row(conf, t);
            if cfg.privacy_mask {
                row.name = format!("VPS {:02}", i + 1).into();
                row.url = Default::default();
                if !row.public_address.is_empty() {
                    row.public_address = "•••".into();
                }
                if row.route != "direct" && !row.route.is_empty() {
                    row.route = "relay".into();
                }
            }
            update_row(&self.host_rows, i, row);
        }
        while self.host_rows.row_count() > hosts.len() {
            self.host_rows.remove(self.host_rows.row_count() - 1);
        }
        if let Some(ui) = self.ui.upgrade() {
            self.publish_insights(&ui, &hosts);
        }
    }

    fn can_show_upgrade(&self, ui: &App, index: usize) -> bool {
        !ui.get_masked()
            && self.host_rows.row_data(index).is_some_and(|row| {
                matches!(row.traffic, AgentTraffic::Missing | AgentTraffic::Totals)
            })
    }

    fn publish_insights(&self, ui: &App, hosts: &[Host]) {
        if let Some(host) = (ui.get_event_host() as usize)
            .checked_sub(1)
            .and_then(|i| hosts.get(i))
        {
            self.journal
                .borrow_mut()
                .publish(ui, &host.key, crate::memo::now() / 1000);
        }
        let Some(i) = self
            .selected
            .get()
            .checked_sub(1)
            .filter(|_| ui.get_show_traffic())
        else {
            return;
        };
        if ui.get_traffic_mode() == TrafficView::Upgrade && !self.can_show_upgrade(ui, i) {
            // The next successful summary can already come from the upgraded
            // agent. Switch back to the data instead of leaving stale advice.
            ui.set_traffic_mode(TrafficView::Totals);
        }
        if ui.get_traffic_mode() == TrafficView::Week {
            if let Some(h) = hosts.get(i) {
                let old = ui.get_host_week();
                let week = crate::traffic_view::week(&h.daily, &old);
                if week != old {
                    ui.set_host_week(week);
                }
            }
        }
    }
    pub(super) fn select_host(&self, ui: &App, index: i32) {
        let n = index as usize;
        if !ui.get_vps()
            || ui.get_settings()
            || n == self.selected.get()
            || n > self.hosts.borrow().len()
            || (n != 0
                && (!self.cfg.borrow().remote_hosts[n - 1].metrics()
                    || self.cfg.borrow().remote_hosts[n - 1].paused))
        {
            return;
        }
        self.clear_trend(ui);
        self.reset_drawer(ui);
        self.pause_view(ui);
        self.selected.set(n);
        ui.set_active_host(index);
        ui.set_grouped(n == 0 && self.cfg.borrow().group_processes_by_app);

        if n != 0 {
            let mut hosts = self.hosts.borrow_mut();
            let h = &mut hosts[n - 1];
            h.monitor.get_or_insert_with(|| Monitor::new(ui));
            h.pause();
        }
        self.refresh(ui, crate::Refresh::View);
    }
    pub(super) fn clear_trend(&self, ui: &App) {
        ui.set_event_host(0);
        ui.set_host_events(Default::default());
        ui.set_show_traffic(false);
        ui.set_traffic_mode(TrafficView::Totals);
        ui.set_host_week(Default::default());
        let review = ui.global::<crate::HostReview>();
        review.set_mode(crate::ReviewMode::Line);
        review.set_chart(Default::default());
        review.set_cursor(Default::default());
        review.set_diagnosis(Default::default());
        ui.set_trend_host(0);
        ui.set_trend_public(false);
        ui.set_link_chart(Default::default());
    }

    pub(super) fn inspect_resource(&self, ui: &App, x: f32) {
        let panel = ui.global::<crate::HostReview>();
        let next = if x < 0. || panel.get_mode() != crate::ReviewMode::Resources || ui.get_masked()
        {
            crate::ResourceCursor::default()
        } else {
            let Some(i) = (ui.get_trend_host() as usize).checked_sub(1) else {
                return;
            };
            let hosts = self.hosts.borrow();
            let Some(host) = hosts.get(i) else { return };
            let Some(key) = &host.resource_plot else {
                return;
            };
            self.journal.borrow().resource_cursor(&host.key, key, x)
        };
        if panel.get_cursor() != next {
            panel.set_cursor(next);
        }
    }
    pub(super) fn render_trend(&self, ui: &App, force: bool) {
        let Some(i) = (ui.get_trend_host() as usize).checked_sub(1) else {
            return;
        };
        let mut hosts = self.hosts.borrow_mut();
        let Some(host) = hosts.get_mut(i) else {
            return;
        };
        let at = crate::memo::now() / 1000;
        let journal = self.journal.borrow();
        let panel = ui.global::<crate::HostReview>();
        match panel.get_mode() {
            crate::ReviewMode::Diagnosis => {
                let diagnosis = host.diagnosis(&self.cfg.borrow().remote_hosts[i], now());
                if panel.get_diagnosis() != diagnosis {
                    panel.set_diagnosis(diagnosis);
                }
                return;
            }
            crate::ReviewMode::Resources => {
                let theme = ui.global::<crate::Theme>();
                let index = panel.get_metric().clamp(0, 2) as usize;
                let key = resources::ChartKey {
                    index,
                    hours: [1, 6, 24][panel.get_span().clamp(0, 2) as usize],
                    minute: at / 60,
                    sampled: host.sampled,
                    scale: crate::renderer::raster_scale(ui.window().scale_factor()),
                    color: [theme.get_cpu(), theme.get_memory(), theme.get_storage()][index],
                };
                if force || host.resource_plot.as_ref() != Some(&key) {
                    panel.set_chart(journal.resource_chart(&host.key, at, &key));
                    let cursor = panel.get_cursor();
                    if !cursor.note.is_empty() {
                        panel.set_cursor(journal.resource_cursor(&host.key, &key, cursor.x));
                    }
                    host.resource_plot = Some(key);
                }
                return;
            }
            crate::ReviewMode::Line => {}
        }
        ui.set_quality(journal.quality(&host.key, at, false).into());
        ui.set_public_quality(if host.public.is_some() {
            journal.quality(&host.key, at, true).into()
        } else {
            Default::default()
        });
        let series = if ui.get_trend_public() {
            &mut host.comparison
        } else {
            &mut host.primary
        };
        series.render(ui, now(), force);
    }

    pub(super) fn host_action(&self, ui: &App, index: i32, action: &str) {
        if !ui.get_vps() || ui.get_settings() {
            return;
        }
        if ui.get_masked() && matches!(action, "copy-public" | "copy-private" | "pause") {
            return;
        }
        let Some(i) = (index as usize).checked_sub(1) else {
            return;
        };
        if i >= self.hosts.borrow().len() {
            return;
        }
        let cfg = self.cfg.borrow().remote_hosts[i].clone();
        let selected = self.selected.get();
        if selected != 0 && index as usize != selected {
            return;
        }
        if action == "events" || (action == "traffic" && selected != 0) {
            let close = if action == "events" {
                ui.get_event_host() == index
            } else {
                ui.get_show_traffic()
            };
            self.clear_trend(ui);
            if !ui.get_drawer_key().is_empty() {
                self.reset_drawer(ui);
            }
            if !close {
                if action == "events" {
                    ui.set_event_host(index);
                    self.publish_insights(ui, &self.hosts.borrow());
                } else {
                    ui.set_show_traffic(true);
                }
            }
            return;
        }
        let review = ui.global::<crate::HostReview>();
        if matches!(action, "diagnosis" | "resources" | "line" | "hide-review") {
            if action == "resources" && !cfg.metrics() {
                return;
            }
            let mode = match action {
                "diagnosis" => crate::ReviewMode::Diagnosis,
                "resources" => crate::ReviewMode::Resources,
                _ => crate::ReviewMode::Line,
            };
            let close = action == "hide-review"
                || (ui.get_trend_host() == index && review.get_mode() == mode && action != "line");
            let public = ui.get_trend_host() == index && ui.get_trend_public();
            self.clear_trend(ui);
            if !ui.get_drawer_key().is_empty() {
                self.reset_drawer(ui);
            }
            if !close {
                ui.set_trend_host(index);
                ui.set_trend_public(public);
                review.set_mode(mode);
                self.render_trend(ui, true);
            }
            return;
        }
        if ui.get_trend_host() == index && review.get_mode() == crate::ReviewMode::Resources {
            match action {
                "cpu-trend" => review.set_metric(0),
                "memory-trend" => review.set_metric(1),
                "disk-trend" => review.set_metric(2),
                "hour" => review.set_span(0),
                "six-hours" => review.set_span(1),
                "day" => review.set_span(2),
                _ => {}
            }
            if matches!(
                action,
                "cpu-trend" | "memory-trend" | "disk-trend" | "hour" | "six-hours" | "day"
            ) {
                self.render_trend(ui, false);
                return;
            }
        }
        if matches!(action, "trend" | "comparison") {
            let public = action == "comparison" && !cfg.public_input().is_empty();
            if ui.get_trend_host() == index
                && ui.get_trend_public() == public
                && review.get_mode() == crate::ReviewMode::Line
            {
                self.clear_trend(ui);
            } else {
                self.clear_trend(ui);
                if !ui.get_drawer_key().is_empty() {
                    self.reset_drawer(ui);
                }
                ui.set_trend_host(index);
                ui.set_trend_public(public);
                self.render_trend(ui, true);
            }
            return;
        }
        if selected != 0 {
            if !ui.get_show_traffic() {
                return;
            }
            let view = match action {
                "week" => TrafficView::Week,
                "budget" => TrafficView::Budget,
                "totals" => TrafficView::Totals,
                "upgrade" if self.can_show_upgrade(ui, i) => TrafficView::Upgrade,
                "copy-upgrade" | "copy-local-upgrade" => {
                    if ui.get_traffic_mode() == TrafficView::Upgrade && self.can_show_upgrade(ui, i)
                    {
                        if action == "copy-upgrade" {
                            self.copy_note(ui, &guide_command(true));
                        } else {
                            self.copy_note(ui, LOCAL_UPGRADE);
                        }
                    }
                    return;
                }
                _ => return,
            };
            ui.set_traffic_mode(view);
            self.publish_insights(ui, &self.hosts.borrow());
            return;
        }
        match action {
            "copy-public" | "copy-private" => {
                let address = if action == "copy-public" && cfg.metrics() {
                    cfg.public_endpoint().ok().flatten()
                } else if (action == "copy-private") == cfg.metrics() {
                    endpoint(&cfg.url).ok().map(|(_, address)| address)
                } else {
                    None
                };
                if let Some(address) = address {
                    // Copy the host alone. No scheme, port or authentication data.
                    if let Ok(parsed) = address.parse::<ureq::http::uri::Authority>() {
                        self.copy_note(ui, parsed.host().trim_matches(['[', ']']));
                        self.feedback(ui, &ui.get_copy_status());
                    }
                }
            }
            "pause" => {
                self.cfg.borrow_mut().remote_hosts[i].paused = !cfg.paused;
                if !self.save_config(ui) {
                    self.cfg.borrow_mut().remote_hosts[i].paused = cfg.paused;
                    return;
                }
                self.hosts.borrow_mut()[i].set_paused(&self.cfg.borrow().remote_hosts[i]);
                self.publish_hosts();
                if cfg.paused {
                    self.poll_hosts(ui, false, false);
                }
            }
            "refresh" if !cfg.paused => {
                {
                    let mut hosts = self.hosts.borrow_mut();
                    let host = &mut hosts[i];
                    if host.pending.is_none() {
                        host.last_attempt = None;
                    }
                    if let Some((_, check)) = &mut host.public {
                        check.refresh();
                    }
                }
                self.poll_hosts(ui, false, false);
                self.feedback(ui, tr("remote.refresh"));
            }
            _ => {}
        }
    }

    fn host_alerts(
        &self,
        ui: &App,
        host: &mut Host,
        conf: &HostConfig,
        t: Instant,
        summary: Option<&Summary>,
    ) {
        let state = outcome(host.problem, host.ping.is_some());
        if state == Outcome::Ignore {
            host.watch.pause();
            host.primary_stats = Default::default();
            host.primary.pause();
            return;
        }
        let at = crate::memo::now() / 1000;
        // A replay can prove reachability but never continuous high load.
        let summary = summary.filter(|s| resources::fresh(s.sampled_at, at));
        if let Some(s) = summary {
            self.journal.borrow_mut().resource_sample(&host.key, at, s);
        }
        // The connection can be healthy during a 202 warm-up, a protocol
        // error, or a rejected credential. Preserve the measured handshake.
        let observation = host
            .primary_stats
            .sample(t, host.request_interval, host.last_latency);
        self.journal
            .borrow_mut()
            .measure(&host.key, at, None, observation);
        let mut events = if state == Outcome::Api {
            host.watch.pause();
            let event = match host.problem {
                AUTH_FAILED => Some(history::Event::Auth),
                WARMING => None,
                _ => Some(history::Event::Service),
            };
            let changed = event != host.last_service_event;
            host.last_service_event = event;
            event.filter(|_| changed).into_iter().collect()
        } else {
            host.last_service_event = None;
            host.watch
                .sample(t, host.request_interval, state == Outcome::Online, summary)
        };
        events.extend(host.route_event.take());
        let budget = summary.and_then(|_| host.budget(conf));
        self.journal.borrow_mut().observe(
            &host.key,
            crate::memo::now() / 1000,
            &mut events,
            budget,
        );
        let hour = crate::memo::local_date(crate::memo::now()).map_or(12, |t| t.tm_hour);
        let enabled = self.cfg.borrow().alerts_enabled;
        let policy = conf.policy.value;
        let connection = host.watch.connection_notice(t, enabled, policy, hour);
        if enabled && policy.enabled(hour) {
            for text in events
                .into_iter()
                .filter(|event| policy.allows(event))
                .filter_map(history::Event::notice)
                .chain(connection)
            {
                self.remind(ui, &format!("{} · {text}", conf.name), true);
            }
        }
    }

    pub(super) fn pause_host_alerts(&self) {
        for host in self.hosts.borrow_mut().iter_mut() {
            host.watch.pause();
        }
    }

    pub(super) fn poll_hosts(&self, ui: &App, force: bool, refresh: bool) {
        if self.hosts.borrow().is_empty() {
            return;
        }
        self.journal.borrow_mut().expire(crate::memo::now() / 1000);
        let foreground = ui.get_vps() && !self.view_paused.get() && !ui.get_vps_setup();
        let selected = self.selected.get();
        let cfg = self.cfg.borrow();
        let t = now();
        let mut hosts = self.hosts.borrow_mut();
        let mut paths = None;
        for (i, (host, conf)) in hosts.iter_mut().zip(&cfg.remote_hosts).enumerate() {
            let active = foreground && i + 1 == selected;
            let fast = foreground && (active || selected == 0);
            if !foreground || selected != 0 {
                if let Some((_, check)) = &mut host.public {
                    check.pause();
                }
                host.public_stats = Default::default();
                host.comparison.pause();
            }
            let Some(delay) = conf.period(fast, cfg.vps_background) else {
                host.primary_stats = Default::default();
                host.primary.pause();
                host.watch.pause();
                continue;
            };
            if fast && force && host.pending.is_none() {
                host.last_attempt = None;
            }
            if active {
                host.refresh |= refresh;
            }
            // Background checks never dial the comparison port or request a ranking.
            if foreground && selected == 0 {
                host.collect_public(t, delay, &mut self.journal.borrow_mut());
                if let Some((address, check)) = &mut host.public {
                    check.start(ui, address, delay);
                }
            }
            if host.pending.is_some() {
                if !host.timed_out
                    && host
                        .last_attempt
                        .is_some_and(|start| t.duration_since(start) > Duration::from_secs(8))
                {
                    host.timed_out = true;
                    host.problem = if local_outage(&conf.url) {
                        LOCAL_DOWN
                    } else {
                        TIMEOUT
                    };
                    host.record_ping(None, None, t, host.request_interval);
                    host.record(t, None);
                    self.host_alerts(ui, host, conf, t, None);
                }
                continue;
            }
            if host
                .last_attempt
                .is_some_and(|last| t.duration_since(last) + Duration::from_millis(50) < delay)
            {
                continue;
            }
            let detail = if active {
                monitor::detail(ui.get_drawer_key().as_str())
            } else {
                None
            };
            let paths = paths.get_or_insert_with(Arc::<routes::Batch>::default);
            host.request_interval = delay;
            host.launch(ui, conf, detail, self.workers.current(), t, paths.clone());
        }
        drop(hosts);
        if foreground {
            self.publish_hosts();
            self.render_trend(ui, false);
        }
    }

    pub(super) fn deliver_hosts(&self, ui: &App) {
        if self.hosts.borrow().is_empty() {
            return;
        }
        let selected = self.selected.get();
        let foreground = ui.get_vps() && !self.view_paused.get() && !ui.get_vps_setup();
        let t = now();
        let mut retry = false;
        let mut changed = false;
        let cfg = self.cfg.borrow();
        for (i, h) in self.hosts.borrow_mut().iter_mut().enumerate() {
            let conf = &cfg.remote_hosts[i];
            if conf.paused {
                continue;
            }
            let interval = conf.poll_interval_secs.clamp(1, 3600);
            if foreground && selected == 0 {
                h.collect_public(
                    t,
                    Duration::from_secs(interval),
                    &mut self.journal.borrow_mut(),
                );
            }
            let Some(rx) = &h.pending else {
                continue;
            };
            let mut reply = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => Reply {
                    generation: self.workers.current(),
                    ping: None,
                    route: None,
                    problem: "remote.lost",
                    summary: None,
                    detail: None,
                },
                Ok(r) => r,
            };
            h.pending = None;
            if h.timed_out {
                continue;
            }
            if !foreground && (!cfg.vps_background || !conf.metrics()) {
                continue;
            }
            let active = foreground && i + 1 == selected;
            // A drawer change invalidates a ranking, not the summary or
            // connection time. Opening a trend must never trigger a retry.
            if active && reply.generation != self.workers.current() {
                reply.detail = None;
                if monitor::detail(ui.get_drawer_key().as_str()).is_some() {
                    h.last_attempt = None;
                    retry = true;
                }
            }
            h.problem = reply.problem;
            if outcome(reply.problem, reply.ping.is_some()) == Outcome::Ignore {
                h.ping = None;
                h.last_latency = None;
                h.route_event = None;
            } else {
                h.record_ping(reply.ping, reply.route, t, h.request_interval);
            }
            if reply.summary.is_none() && reply.problem.is_empty() {
                h.last_seen = Some(t);
                h.failed = None;
                h.severity =
                    i32::from(h.ping.as_ref().is_some_and(|v| {
                        matches!(v.status, LinkState::Slow | LinkState::NoResponse)
                    }));
            } else {
                h.record(t, reply.summary.as_ref());
            }
            self.host_alerts(ui, h, conf, t, reply.summary.as_ref());
            if !active {
                continue;
            }
            changed = true;
            ui.set_loading(false);
            if let Some(summary) = reply.summary {
                if let Some(m) = h.monitor.as_mut() {
                    if h.stale_sample {
                        m.pause();
                    } else if summary.sampled_at != m.latest.sampled_at {
                        let cfg = crate::Config::default();
                        m.record(&cfg.network, t, summary, interval);
                        m.render(ui, &cfg);
                    }
                }
            } else if monitor::detail(ui.get_drawer_key().as_str()).is_some() {
                ui.set_detail_status(tr(reply.problem).into());
            }
            if let Some((kind, result)) = reply.detail {
                let status = match result {
                    Ok(Some(rows)) if !rows.is_empty() => {
                        self.update_rows(monitor::format_rows(kind, rows));
                        ""
                    }
                    Ok(Some(_)) => tr("monitor.empty_data"),
                    Ok(None) => {
                        ui.set_loading(true);
                        tr("folder.root_scan")
                    }
                    Err(_) => tr("common.unreadable"),
                };
                ui.set_detail_status(status.into());
            }
        }
        if !foreground {
            return;
        }
        self.publish_hosts();
        self.render_trend(ui, false);
        if changed {
            self.render_cards(ui);
        }
        if retry {
            self.poll_hosts(ui, false, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_addresses_and_api_errors_do_not_count_as_link_failures() {
        use std::net::Ipv4Addr;
        let ip = Ipv4Addr::new(192, 0, 2, 1).into();
        assert!(usable_address("en0", ip));
        assert!(!usable_address("utun1", ip) && !usable_address("tailscale0", ip));
        assert!(!usable_address("lo", Ipv4Addr::LOCALHOST.into()));
        assert!(!local_outage("localhost:42"));
        assert_eq!(outcome(LOCAL_DOWN, false), Outcome::Ignore);
        assert_eq!(outcome(CHECK_TOKEN, false), Outcome::Ignore);
        assert_eq!(outcome(TIMEOUT, false), Outcome::Failed);
        assert_eq!(outcome(TIMEOUT, true), Outcome::Api);
        assert_eq!(outcome(AUTH_FAILED, true), Outcome::Api);
        assert_eq!(outcome(WARMING, true), Outcome::Api);
    }
    #[test]
    fn accepted_summary_is_a_warmup_with_a_successful_handshake() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let mut cfg: HostConfig = toml::from_str("name='test'\nurl='localhost'").unwrap();
        cfg.url = addr.to_string();
        cfg.inline_key = Some(format!("test-{}", addr.port()));
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let _ = stream.read(&mut [0; 1024]).unwrap();
            stream
                .write_all(
                    b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        });
        let reply = Reply::read(&cfg, None, 1, false, false, &routes::Batch::default());
        server.join().unwrap();
        assert_eq!(reply.problem, WARMING);
        assert_eq!(outcome(reply.problem, reply.ping.is_some()), Outcome::Api);
    }
    #[test]
    fn traffic_help_only_describes_missing_data_on_a_successful_summary() {
        use crate::collectors::traffic::{Daily, Totals};
        let cfg: HostConfig =
            toml::from_str("name = 'test'\nurl = '127.0.0.1'\ntoken_file = 'fixture'").unwrap();
        let t = now();
        let mut host = Host::new(&cfg);
        assert_eq!(host.row(&cfg, t).traffic, AgentTraffic::Waiting);
        host.record(t, None);
        assert!(!host.row(&cfg, t).age.is_empty());
        assert_eq!(host.row(&cfg, t).traffic, AgentTraffic::Unavailable);
        let mut summary = Summary {
            sampled_at: crate::memo::now() / 1000,
            cpu: Some(1.),
            ..Default::default()
        };
        host.record(t, Some(&summary));
        assert_eq!(host.row(&cfg, t).traffic, AgentTraffic::Missing);
        host.problem = CHECK_TOKEN;
        assert_eq!(host.row(&cfg, t).traffic, AgentTraffic::Unavailable);
        host.problem = "";
        summary.uptime_secs = Some(0);
        host.record(t, Some(&summary));
        assert_eq!(host.row(&cfg, t).traffic, AgentTraffic::NoAdapter);
        summary.traffic = Some(Totals::default());
        host.record(t, Some(&summary));
        assert_eq!(host.row(&cfg, t).traffic, AgentTraffic::Totals);
        summary.daily = vec![Daily {
            date: 20250102,
            bytes: None,
        }];
        host.record(t, Some(&summary));
        let current = host.row(&cfg, t);
        assert_eq!(current.traffic, AgentTraffic::Daily);
        host.record(t, None);
        let stale = host.row(&cfg, t);
        assert_eq!(stale.traffic, AgentTraffic::Unavailable);
        assert_eq!(stale.today, current.today);
        assert!(!stale.today.is_empty());
    }

    #[test]
    fn background_checks_only_visit_enabled_resource_hosts_and_respect_slower_intervals() {
        let mut cfg: HostConfig = toml::from_str("name = 'test'\nurl = '127.0.0.1'").unwrap();
        assert_eq!(cfg.period(true, false), Some(Duration::from_secs(5)));
        assert_eq!(cfg.period(false, true), None);
        cfg.token_file = Some("fixture".into());
        assert_eq!(cfg.period(false, false), None);
        assert_eq!(cfg.period(false, true), Some(Duration::from_secs(30)));
        cfg.poll_interval_secs = 90;
        assert_eq!(cfg.period(false, true), Some(Duration::from_secs(90)));
        cfg.paused = true;
        assert!(cfg.period(false, true).is_none() && cfg.period(true, true).is_none());
    }

    #[test]
    fn loopback_rejects_invalid_auth_and_returns_summary_and_rankings() {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let endpoint = listener.local_addr().unwrap();
        let key = format!("{}-{}", std::process::id(), endpoint.port());
        let server_key = key.clone();
        let worker = std::thread::spawn(move || {
            let mut service = crate::agent::Service::new(&server_key);
            for stream in listener.incoming().take(6) {
                service.handle(stream.unwrap()).unwrap();
            }
        });
        let mut cfg = HostConfig {
            name: "loopback".into(),
            url: format!("http://{endpoint}"),
            public_address: None,
            token_file: None,
            inline_key: Some(format!("{key}-other")),
            extensions: toml::Table::new(),
            paused: false,
            quota: None,
            policy: Default::default(),
            poll_interval_secs: 5,
        };
        assert!(Client::new(&cfg)
            .unwrap()
            .get::<Summary>("/v1/summary")
            .is_err());
        #[cfg(unix)]
        let temp = tempfile::NamedTempFile::new().unwrap();
        #[cfg(windows)]
        let temp = tempfile::Builder::new()
            .make(crate::platform::create_credential)
            .unwrap();
        std::fs::write(temp.path(), format!("{key}\n")).unwrap();
        cfg.token_file = Some(temp.path().to_owned());
        let client = Client::new(&cfg).unwrap();
        let info = client.get::<Summary>("/v1/summary").unwrap().unwrap();
        let ping = client.handshake.get().unwrap();
        assert_eq!(ping.peer, Some(endpoint.ip()));
        assert_eq!(ping.timing, crate::LinkTiming::Tcp);
        assert!(info.sampled_at > 0 && info.cpu.is_some() && info.storage.is_some());
        assert!(info.memory.unwrap().total > 0);
        for kind in [Detail::Memory, Detail::Cpu] {
            for grouped in [false, true] {
                let rows = client.top(kind, grouped, false).unwrap().unwrap();
                assert!((1..=10).contains(&rows.len()));
                assert!(rows.windows(2).all(|v| v[0].1 >= v[1].1));
            }
        }
        worker.join().unwrap();
    }

    #[test]
    fn tcp_only_never_sends_http_and_wrong_key_is_actionable() {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let endpoint = listener.local_addr().unwrap();
        let mut cfg = HostConfig {
            name: "fixture".into(),
            url: format!("http://{endpoint}"),
            public_address: None,
            token_file: None,
            inline_key: None,
            paused: false,
            quota: None,
            extensions: toml::Table::new(),
            policy: Default::default(),
            poll_interval_secs: 5,
        };
        let worker = std::thread::spawn(move || {
            use std::io::Read;
            let (mut stream, _) = listener.accept().unwrap();
            assert_eq!(stream.read(&mut [0; 1]).unwrap(), 0);
            let mut service = crate::agent::Service::new(&std::process::id().to_string());
            service.handle(listener.accept().unwrap().0).unwrap();
        });
        let ping = Reply::read(
            &cfg,
            Some(Detail::Cpu),
            1,
            false,
            false,
            &routes::Batch::default(),
        );
        assert!(ping.ping.is_some() && ping.summary.is_none() && ping.detail.is_none());
        cfg.inline_key = Some(format!("test-{}", endpoint.port()));
        let wrong = Reply::read(&cfg, None, 2, false, false, &routes::Batch::default());
        assert!(wrong.ping.is_some() && wrong.summary.is_none());
        assert_eq!(wrong.problem, AUTH_FAILED);
        worker.join().unwrap();
    }

    #[test]
    fn manually_configured_public_agent_cannot_bypass_private_policy() {
        let mut cfg = HostConfig {
            name: "fixture".into(),
            url: format!("http://{}:19190", std::net::Ipv4Addr::new(192, 0, 2, 1)),
            public_address: None,
            token_file: None,
            inline_key: Some(std::process::id().to_string()),
            paused: false,
            extensions: toml::Table::new(),
            quota: None,
            policy: Default::default(),
            poll_interval_secs: 5,
        };
        for dual in [false, true] {
            if dual {
                cfg.url = cfg.url.replace("http:", "https:");
                cfg.public_address = Some("localhost:443".into());
            }
            let reply = Reply::read(
                &cfg,
                Some(Detail::Cpu),
                1,
                false,
                false,
                &routes::Batch::default(),
            );
            assert_eq!(reply.problem, PRIVATE_ONLY);
            assert!(reply.ping.is_none() && reply.summary.is_none() && reply.detail.is_none());
            let host = Host {
                problem: reply.problem,
                failed: Some(now()),
                ..Default::default()
            };
            assert_eq!(host.row(&cfg, now()).ping.status, LinkState::Invalid);
        }
    }

    #[test]
    fn agent_medians_are_per_host_and_never_cross_a_route_change_or_disconnect() {
        let t = now();
        let cfg = HostConfig {
            name: "test".into(),
            url: "localhost".into(),
            public_address: None,
            inline_key: Some(std::process::id().to_string()),
            token_file: None,
            extensions: toml::Table::new(),
            paused: false,
            quota: None,
            policy: Default::default(),
            poll_interval_secs: 5,
        };
        let mut a = Host::new(&cfg);
        let mut b = Host::new(&cfg);
        let push = |host: &mut Host, ms, route| {
            let sample = probes::Sample::tcp(ms, None);
            host.record_ping(Some(sample), route, t, Duration::from_secs(5));
            host.record(
                t,
                Some(&Summary {
                    sampled_at: crate::memo::now() / 1000,
                    ..Default::default()
                }),
            );
        };
        for ms in [305, 360, 349] {
            push(&mut a, ms, Some(routes::Route::Relay("SIN".into())));
            push(&mut b, 18, Some(routes::Route::Direct));
        }
        assert_eq!(a.row(&cfg, t).ping, probes::latency(349));
        assert_eq!(a.row(&cfg, t).route, "SIN");
        push(&mut a, 31, Some(routes::Route::Direct));
        assert_eq!(a.row(&cfg, t).ping, probes::latency(31));
        assert_eq!(a.row(&cfg, t).route, "direct");
        push(&mut a, 37, Some(routes::Route::Direct));
        assert_eq!(a.row(&cfg, t).ping, probes::latency(34));
        push(&mut a, 330, Some(routes::Route::Relay("SIN".into())));
        push(&mut a, 23, Some(routes::Route::Relay("HZ".into())));
        assert_eq!(a.row(&cfg, t).ping, probes::latency(23));
        a.record_ping(None, None, t, Duration::from_secs(5));
        a.record(t, None);
        assert_eq!(a.row(&cfg, t).ping.status, LinkState::Offline);
        assert!(a.row(&cfg, t).route.is_empty());
        push(&mut a, 81, None);
        assert_eq!(a.row(&cfg, t).ping, probes::latency(81));
        assert_eq!(b.row(&cfg, t).ping, probes::latency(18));
    }

    #[test]
    fn sustained_cpu_alert_tints_the_row_without_overriding_an_outage_or_critical_flag() {
        let cfg: HostConfig = toml::from_str("name = 'test'\nurl = '127.0.0.1'").unwrap();
        let mut h = Host::default();
        let start = now();
        let step = Duration::from_secs(30);
        let mut summary = Summary {
            sampled_at: crate::memo::now() / 1000,
            cpu: Some(97.),
            ..Default::default()
        };
        for i in 0..=2 {
            let t = start + step * i;
            h.record(t, Some(&summary));
            h.watch.sample(t, step, true, Some(&summary));
            assert_eq!(h.row(&cfg, t).level, i32::from(i == 2));
        }
        let t = start + 3 * step;
        h.record(t, None);
        assert_eq!(h.row(&cfg, t).level, -1);
        summary.alerts.low_disk = true;
        h.record(t, Some(&summary));
        assert_eq!(h.row(&cfg, t).level, 2);
        summary.alerts.low_disk = false;
        summary.cpu = Some(70.);
        h.record(t, Some(&summary));
        h.watch.sample(t, step, true, Some(&summary));
        assert_eq!(h.row(&cfg, t).level, 0);
    }

    #[test]
    fn defaults_and_age_survive_disconnect() {
        let cfg: crate::Config = toml::from_str(
            r#"
            [[remote_hosts]]
            name="test"
            url="http://<host>:19190"
            token_file="fixture"
            [[probes]]
            name="test"
            address="127.0.0.1:0"
        "#,
        )
        .unwrap();
        assert_eq!(cfg.remote_hosts[0].poll_interval_secs, 5);
        assert_eq!(cfg.probes[0].interval_secs, 20);
        let mut h = Host::default();
        let t = now();
        let mut sample = Summary {
            sampled_at: crate::memo::now() / 1000 + 1,
            ..Default::default()
        };
        h.record(t, Some(&sample));
        assert_eq!(
            h.row(&cfg.remote_hosts[0], t + Duration::from_secs(2)).age,
            "2s"
        );
        h.record(t + Duration::from_secs(10), None);
        let row = h.row(&cfg.remote_hosts[0], t + Duration::from_secs(180));
        assert_eq!(row.level, -1);
        assert_eq!(row.age, "3m");
        assert_eq!(row.ping.status, LinkState::Offline);
        sample.alerts.low_disk = true;
        h.record(t, Some(&sample));
        assert_eq!(h.row(&cfg.remote_hosts[0], t).level, 2);
    }
}
