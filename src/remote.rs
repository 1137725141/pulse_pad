//! Read-only hosts. The GUI thread owns all models. Each request is bounded,
//! carries its drawer generation, and returns only plain Rust data.
use crate::{
    agent::{credential, Rows},
    collectors::{
        summary::{now, Summary},
        Detail,
    },
    monitor::{self, Monitor},
    update_row, App, HealthRow, Session,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use slint::ComponentHandle;
use std::{
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone)]
pub struct HostConfig {
    pub name: String,
    pub url: String,
    #[serde(rename = "token")]
    pub inline_key: Option<String>,
    pub token_file: Option<PathBuf>,
    #[serde(default = "default_interval")]
    pub poll_interval_secs: u64,
}
fn default_interval() -> u64 {
    5
}

struct Client {
    http: ureq::Agent,
    base: String,
    key: String,
}
impl Client {
    fn new(cfg: &HostConfig) -> Option<Self> {
        let base = cfg.url.trim_end_matches('/');
        let uri = base.parse::<ureq::http::Uri>().ok()?;
        if !matches!(uri.scheme_str(), Some("http" | "https"))
            || uri.authority()?.as_str().contains('@')
            || uri.query().is_some()
            || uri.path() != "/"
        {
            return None;
        }
        let key = credential(cfg.token_file.as_deref(), cfg.inline_key.as_deref()).ok()?;
        // An agent request must never follow a redirect or inherit a proxy.
        let http = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(3)))
            .timeout_connect(Some(Duration::from_millis(1500)))
            .timeout_resolve(Some(Duration::from_millis(1500)))
            .build()
            .into();
        Some(Self {
            http,
            base: base.into(),
            key,
        })
    }
    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, ()> {
        let mut response = self
            .http
            .get(format!("{}{path}", self.base))
            .header("Authorization", format!("Bearer {}", self.key))
            .call()
            .map_err(|_| ())?;
        match response.status().as_u16() {
            202 => Ok(None),
            200 => {
                let bytes = response
                    .body_mut()
                    .with_config()
                    .limit(128 * 1024)
                    .read_to_vec()
                    .map_err(|_| ())?;
                serde_json::from_slice(&bytes).map(Some).map_err(|_| ())
            }
            _ => Err(()),
        }
    }
    fn top(&self, kind: Detail, grouped: bool, refresh: bool) -> Result<Option<Rows>, ()> {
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
            return Err(());
        }
        Ok(rows)
    }
}

struct Reply {
    generation: u64,
    summary: Option<Summary>,
    detail: Option<(Detail, Result<Option<Rows>, ()>)>,
}
#[derive(Default)]
pub struct Host {
    pub monitor: Option<Monitor>,
    last_attempt: Option<Instant>,
    last_seen: Option<Instant>,
    failed: Option<Instant>,
    severity: i32,
    pending: Option<mpsc::Receiver<Reply>>,
    refresh: bool,
}
impl Host {
    pub(super) fn pause(&mut self) {
        self.last_attempt = None;
        if let Some(m) = &mut self.monitor {
            m.pause();
        }
    }
    fn row(&self, name: &str, t: Instant) -> HealthRow {
        let age = |start: Instant| {
            let s = t.saturating_duration_since(start).as_secs();
            if s < 60 {
                format!("{s}s")
            } else {
                format!("{}m", s / 60)
            }
        };
        let (level, text) = if let Some(failed) = self.failed {
            (
                -1,
                format!("离线 {}", age(self.last_seen.unwrap_or(failed))),
            )
        } else if let Some(at) = self.last_seen {
            (self.severity, format!("{} 前", age(at)))
        } else {
            (-1, "…".into())
        };
        HealthRow {
            name: name.into(),
            text: text.into(),
            level,
        }
    }
    fn record(&mut self, t: Instant, sample: Option<&Summary>) {
        if let Some(m) = sample {
            // A host clock ahead of ours cannot create negative ages.
            let age = (crate::memo::now() / 1000).saturating_sub(m.sampled_at);
            self.last_seen = Some(t.checked_sub(Duration::from_secs(age)).unwrap_or(t));
            self.severity = m.severity();
            self.failed = None;
        } else {
            self.failed.get_or_insert(t);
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
                let client = Client::new(&cfg);
                let summary = client
                    .as_ref()
                    .and_then(|c| c.get::<Summary>("/v1/summary").ok().flatten())
                    .filter(|s| {
                        s.network.len() <= 256
                            && s.network
                                .iter()
                                .all(|r| r.name.len() <= 128 && r.up >= 0. && r.down >= 0.)
                    });
                let detail = if summary.is_some() {
                    kind.and_then(|k| Some((k, client.as_ref()?.top(k, grouped, refresh))))
                } else {
                    None
                };
                if tx
                    .send(Reply {
                        generation,
                        summary,
                        detail,
                    })
                    .is_ok()
                {
                    let _ = weak.upgrade_in_event_loop(|w| w.invoke_worker_ready());
                }
            });
        if result.is_err() {
            self.pending = None;
            self.record(t, None);
        }
    }
}

impl Session {
    fn publish_hosts(&self) {
        let cfg = self.cfg.borrow();
        if cfg.remote_hosts.is_empty() {
            return;
        }
        let t = now();
        let mut rows = vec![HealthRow {
            name: "本机".into(),
            level: self.monitor.borrow().severity,
            text: "".into(),
        }];
        rows.extend(
            self.hosts
                .borrow()
                .iter()
                .zip(&cfg.remote_hosts)
                .map(|(h, c)| h.row(&c.name, t)),
        );
        for (i, row) in rows.into_iter().enumerate() {
            update_row(&self.host_rows, i, row);
        }
    }
    pub(super) fn select_host(&self, ui: &App, index: i32) {
        let n = index as usize;
        if n == self.selected.get() || n > self.hosts.borrow().len() {
            return;
        }
        self.reset_drawer(ui);
        self.pause(ui);
        self.selected.set(n);
        ui.set_active_host(index);

        if n != 0 {
            let mut hosts = self.hosts.borrow_mut();
            let h = &mut hosts[n - 1];
            h.monitor.get_or_insert_with(|| Monitor::new(ui));
            h.pause();
        }
        self.tick(ui);
    }
    pub(super) fn poll_hosts(&self, ui: &App, force: bool, refresh: bool) {
        if self.paused.get() || self.hosts.borrow().is_empty() {
            return;
        }
        let selected = self.selected.get();
        let cfg = self.cfg.borrow();
        let t = now();
        let mut hosts = self.hosts.borrow_mut();
        let mut busy = hosts.iter().filter(|h| h.pending.is_some()).count();
        // Reserve one slot for the visible host, even with many offline agents.
        for (i, (host, conf)) in hosts.iter_mut().zip(&cfg.remote_hosts).enumerate() {
            let active = i + 1 == selected;
            if active && force {
                host.last_attempt = None;
                host.refresh |= refresh;
            }
            let delay = conf
                .poll_interval_secs
                .clamp(1, 3600)
                .max(if active { 1 } else { 30 });
            if host.pending.is_some()
                || busy >= if active { 4 } else { 3 }
                || host.last_attempt.is_some_and(|last| {
                    t.duration_since(last) + Duration::from_millis(50) < Duration::from_secs(delay)
                })
            {
                continue;
            }
            let detail = if active {
                monitor::detail(ui.get_drawer_key().as_str())
            } else {
                None
            };
            host.launch(ui, conf, detail, self.workers.current(), t);
            busy += 1;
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
            let Some(rx) = &h.pending else {
                continue;
            };
            let reply = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => Reply {
                    generation: self.workers.current(),
                    summary: None,
                    detail: None,
                },
                Ok(r) => r,
            };
            h.pending = None;
            if self.paused.get() {
                h.last_attempt = None;
                continue;
            }
            let active = i + 1 == selected;
            if active && reply.generation != self.workers.current() {
                h.last_attempt = None;
                retry = true;
                continue;
            }
            h.record(t, reply.summary.as_ref());
            if !active {
                continue;
            }
            changed = true;
            ui.set_loading(false);
            if let Some(summary) = reply.summary {
                let interval = self.cfg.borrow().remote_hosts[i]
                    .poll_interval_secs
                    .clamp(1, 3600);
                // Local NIC preferences do not refer to the remote machine.
                let cfg = crate::Config::default();
                if let Some(m) = h.monitor.as_mut() {
                    m.apply(ui, &cfg, t, true, summary, interval);
                }
            } else if monitor::detail(ui.get_drawer_key().as_str()).is_some() {
                ui.set_detail_status("主机离线".into());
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
        if self.paused.get() {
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
        assert_eq!(h.row("example", t + Duration::from_secs(2)).text, "2s 前");
        h.record(t + Duration::from_secs(10), None);
        let row = h.row("example", t + Duration::from_secs(180));
        assert_eq!(row.level, -1);
        assert_eq!(row.text, "离线 3m");
        sample.alerts.low_disk = true;
        h.record(t, Some(&sample));
        assert_eq!(h.row("example", t).level, 2);
    }
}
