//! Read-only hosts. The GUI thread owns all models. Each request is bounded,
//! carries its drawer generation, and returns only plain Rust data.
mod configure;
mod routes;
mod transport;
use crate::{
    agent::{credential, Rows},
    collectors::{
        summary::{now, Summary},
        Detail,
    },
    monitor::{self, Monitor},
    probes, update_row, App, LinkReading, LinkState, ServerRow, Session,
};
use configure::endpoint;
pub(super) use configure::LIMIT;
pub(crate) use configure::SETUP;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use slint::{ComponentHandle, Model};
use std::{
    path::PathBuf,
    sync::{mpsc, Arc, OnceLock},
    time::{Duration, Instant},
};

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
}
fn default_interval() -> u64 {
    5
}

const CHECK_ADDRESS: &str = "请检查采集地址";
const CHECK_TOKEN: &str = "请检查令牌";
const PRIVATE_ONLY: &str = "请用私网采集";
const TIMEOUT: &str = "请求超时";

struct Client {
    http: ureq::Agent,
    base: String,
    key: String,
    handshake: Arc<OnceLock<probes::Handshake>>,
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
                ureq::Error::StatusCode(401 | 403) => "令牌无效",
                ureq::Error::Timeout(_) => TIMEOUT,
                ureq::Error::Other(e) if e.is::<transport::PublicTarget>() => PRIVATE_ONLY,
                _ => "请检查采集端",
            })?;
        match response.status().as_u16() {
            202 => Ok(None),
            200 => {
                let bytes = response
                    .body_mut()
                    .with_config()
                    .limit(128 * 1024)
                    .read_to_vec()
                    .map_err(|_| "响应异常")?;
                serde_json::from_slice(&bytes)
                    .map(Some)
                    .map_err(|_| "响应异常")
            }
            _ => Err("响应异常"),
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
            return Err("响应异常");
        }
        Ok(rows)
    }
}

struct Reply {
    generation: u64,
    ping: Option<probes::Handshake>,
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
            reply.problem = problem;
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
            let (_, address) = endpoint(&cfg.url)?;
            let mut ping =
                probes::connect(&address, Instant::now(), Duration::from_millis(1500), true)
                    .map_err(|err| match err.kind() {
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => TIMEOUT,
                        _ => "无法连接",
                    })?;
            // A TCP-only card may intentionally time an internal service over
            // a VPN. Keep that timing just as we do for a private agent.
            if ping.peer.is_some_and(transport::private) {
                ping.tunnel = false;
            }
            self.ping = Some(ping);
            return Ok(());
        }
        let client = Client::new(cfg)?;
        let response = client.get::<Summary>("/v1/summary");
        self.ping = client.handshake.get().copied();
        let s = response?.ok_or("等待采样")?;
        if s.network.len() > 256
            || s.network
                .iter()
                .any(|r| r.name.len() > 128 || r.up < 0. || r.down < 0.)
        {
            return Err("响应异常");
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
    latency: probes::Median,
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
            ..Default::default()
        }
    }

    pub(super) fn pause(&mut self) {
        self.last_attempt = None;
        if let Some(m) = &mut self.monitor {
            m.pause();
        }
    }
    fn record_ping(
        &mut self,
        ping: Option<probes::Handshake>,
        route: Option<routes::Route>,
        t: Instant,
        interval: Duration,
    ) {
        if ping.is_none() || self.route != route || !self.problem.is_empty() {
            self.latency = probes::Median::default();
        }
        self.route = route;
        self.ping = ping.map(|sample| self.latency.push(sample, t, interval));
    }
    fn row(&self, cfg: &HostConfig, t: Instant) -> ServerRow {
        let age = |start: Instant| {
            let s = t.saturating_duration_since(start).as_secs();
            if s < 60 {
                format!("{s}s")
            } else {
                format!("{}m", s / 60)
            }
        };
        // A reachable port and a failed API request are different states.
        let level = if self.failed.is_some() && self.ping.is_some() {
            1
        } else if self.failed.is_some() || self.last_seen.is_none() {
            -1
        } else {
            self.severity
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
                    ms: 0,
                }
            }
            None if self.problem == TIMEOUT => LinkReading {
                status: LinkState::Timeout,
                ms: 0,
            },
            None if self.failed.is_some() => LinkReading {
                status: LinkState::Offline,
                ms: 0,
            },
            None => LinkReading::default(),
        };
        let public_ping = match &self.public {
            Some((_, check)) => check.reading(),
            None if !cfg.public_input().is_empty() => LinkReading {
                status: LinkState::Invalid,
                ms: 0,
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
        ServerRow {
            name: cfg.name.as_str().into(),
            url: cfg.url.as_str().into(),
            metrics: cfg.metrics(),
            cpu,
            memory,
            disk,
            ping,
            route: self.route.as_ref().map_or("", routes::Route::code).into(),
            public_address,
            public_ping,
            problem: self.problem.into(),
            age: age.into(),
            level,
        }
    }
    fn record(&mut self, t: Instant, sample: Option<&Summary>) {
        if let Some(m) = sample {
            // A host clock ahead of ours cannot create negative ages.
            let age = (crate::memo::now() / 1000).saturating_sub(m.sampled_at);
            self.last_seen = Some(t.checked_sub(Duration::from_secs(age)).unwrap_or(t));
            self.severity = m.severity();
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
            self.problem = "连接中断";
            self.ping = None;
            self.record(t, None);
        }
    }
}

impl Session {
    fn publish_hosts(&self) {
        let cfg = self.cfg.borrow();
        let t = now();
        let hosts = self.hosts.borrow();
        for (i, (host, conf)) in hosts.iter().zip(&cfg.remote_hosts).enumerate() {
            update_row(&self.host_rows, i, host.row(conf, t));
        }
        while self.host_rows.row_count() > hosts.len() {
            self.host_rows.remove(self.host_rows.row_count() - 1);
        }
    }
    pub(super) fn select_host(&self, ui: &App, index: i32) {
        let n = index as usize;
        if !ui.get_vps()
            || ui.get_settings()
            || n == self.selected.get()
            || n > self.hosts.borrow().len()
            || (n != 0 && !self.cfg.borrow().remote_hosts[n - 1].metrics())
        {
            return;
        }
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
    pub(super) fn poll_hosts(&self, ui: &App, force: bool, refresh: bool) {
        if !ui.get_vps() || self.view_paused.get() || self.hosts.borrow().is_empty() {
            return;
        }
        let selected = self.selected.get();
        let cfg = self.cfg.borrow();
        let t = now();
        let mut hosts = self.hosts.borrow_mut();
        let mut paths = None;
        // One in-flight request per link, including DNS resolution. A slow or
        // failed public service never delays the agent or changes its status.
        for (i, (host, conf)) in hosts.iter_mut().zip(&cfg.remote_hosts).enumerate() {
            let active = i + 1 == selected;
            if (active || selected == 0) && force {
                host.last_attempt = None;
                host.refresh |= refresh;
            }
            let delay = conf
                .poll_interval_secs
                .clamp(1, 3600)
                .max(if active || selected == 0 { 1 } else { 30 });
            if selected == 0 && !ui.get_vps_setup() {
                if let Some((address, check)) = &mut host.public {
                    check.collect();
                    check.start(ui, address, Duration::from_secs(delay));
                }
            }
            if host.pending.is_some() {
                // System name resolution can outlive the TCP timeout. Give
                // feedback without queuing more work behind a stalled lookup.
                if host
                    .last_attempt
                    .is_some_and(|last| t.duration_since(last) > Duration::from_secs(8))
                    && host.failed.is_none()
                {
                    host.ping = None;
                    host.problem = TIMEOUT;
                    host.record(t, None);
                }
                continue;
            }
            if host.last_attempt.is_some_and(|last| {
                t.duration_since(last) + Duration::from_millis(50) < Duration::from_secs(delay)
            }) {
                continue;
            }
            let detail = if active {
                monitor::detail(ui.get_drawer_key().as_str())
            } else {
                None
            };
            let paths = paths.get_or_insert_with(Arc::<routes::Batch>::default);
            host.launch(ui, conf, detail, self.workers.current(), t, paths.clone());
        }
        drop(hosts);
        self.publish_hosts();
    }

    pub(super) fn deliver_hosts(&self, ui: &App) {
        if self.hosts.borrow().is_empty() {
            return;
        }
        let selected = self.selected.get();
        let t = now();
        let mut retry = false;
        let mut changed = false;
        for (i, h) in self.hosts.borrow_mut().iter_mut().enumerate() {
            if let Some((_, check)) = &mut h.public {
                check.collect();
            }
            let Some(rx) = &h.pending else {
                continue;
            };
            let reply = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => Reply {
                    generation: self.workers.current(),
                    ping: None,
                    route: None,
                    problem: "连接中断",
                    summary: None,
                    detail: None,
                },
                Ok(r) => r,
            };
            h.pending = None;
            if !ui.get_vps() || self.view_paused.get() {
                h.last_attempt = None;
                continue;
            }
            let active = i + 1 == selected;
            if active && reply.generation != self.workers.current() {
                h.last_attempt = None;
                retry = true;
                continue;
            }
            h.problem = reply.problem;
            let interval = self.cfg.borrow().remote_hosts[i]
                .poll_interval_secs
                .clamp(1, 3600);
            h.record_ping(reply.ping, reply.route, t, Duration::from_secs(interval));
            if reply.summary.is_none() && reply.problem.is_empty() {
                h.last_seen = Some(t);
                h.failed = None;
                h.severity = i32::from(
                    h.ping
                        .as_ref()
                        .is_some_and(|v| matches!(v.status, LinkState::Slow | LinkState::Tunnel)),
                );
            } else {
                h.record(t, reply.summary.as_ref());
            }
            if !active {
                continue;
            }
            changed = true;
            ui.set_loading(false);
            if let Some(summary) = reply.summary {
                // Local NIC preferences do not refer to the remote machine.
                let cfg = crate::Config::default();
                if let Some(m) = h.monitor.as_mut() {
                    m.record(&cfg.network, t, summary, interval);
                    m.render(ui, &cfg);
                }
            } else if monitor::detail(ui.get_drawer_key().as_str()).is_some() {
                ui.set_detail_status(reply.problem.into());
            }
            if let Some((kind, result)) = reply.detail {
                let status = match result {
                    Ok(Some(rows)) if !rows.is_empty() => {
                        self.update_rows(monitor::format_rows(kind, rows));
                        ""
                    }
                    Ok(Some(_)) => "暂无可读数据",
                    Ok(None) => {
                        ui.set_loading(true);
                        "正在统计根目录…"
                    }
                    Err(_) => "无法读取",
                };
                ui.set_detail_status(status.into());
            }
        }
        if !ui.get_vps() || self.view_paused.get() {
            return;
        }
        self.publish_hosts();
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
            poll_interval_secs: 5,
        };
        assert!(Client::new(&cfg)
            .unwrap()
            .get::<Summary>("/v1/summary")
            .is_err());
        let temp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(temp.path(), format!("{key}\n")).unwrap();
        cfg.token_file = Some(temp.path().to_owned());
        let client = Client::new(&cfg).unwrap();
        let info = client.get::<Summary>("/v1/summary").unwrap().unwrap();
        let ping = client.handshake.get().unwrap();
        assert_eq!(ping.peer, Some(endpoint.ip()));
        assert!(!ping.tunnel);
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
        assert_eq!(wrong.problem, "令牌无效");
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
            poll_interval_secs: 5,
        };
        let mut a = Host::new(&cfg);
        let mut b = Host::new(&cfg);
        let push = |host: &mut Host, ms, route| {
            let sample = probes::Handshake {
                ms,
                peer: None,
                source: None,
                tunnel: false,
            };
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
