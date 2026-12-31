//! Explanations use the latest observations only. No retry, additional
//! connection, private response text or latency-based route guessing.
use super::{
    routes::Route, Host, HostConfig, AUTH_FAILED, CHECK_ADDRESS, CHECK_TOKEN, LOCAL_DOWN,
    PRIVATE_ONLY, TIMEOUT, WARMING,
};
use crate::i18n::tr;
use crate::{collectors::summary::Advisory, Diagnosis, LinkState};
use std::time::{Duration, Instant};

fn advice(level: i32, title: &str, reason: &str, next: &str) -> Diagnosis {
    Diagnosis {
        level,
        title: title.into(),
        reason: reason.into(),
        next: next.into(),
    }
}
fn reachable(status: LinkState) -> bool {
    matches!(status, LinkState::Connected | LinkState::Slow)
}
fn silent() -> Diagnosis {
    advice(
        1,
        tr("diagnosis.silent"),
        tr("diagnosis.silent_reason"),
        tr("diagnosis.silent_next"),
    )
}
impl Host {
    pub(super) fn comparison_fresh(&self, t: Instant, cfg: &HostConfig) -> bool {
        let window = Duration::from_secs(cfg.poll_interval_secs.clamp(1, 3600) + 3);
        self.last_comparison
            .is_some_and(|last| t.saturating_duration_since(last) <= window)
    }
    pub(super) fn diagnosis(&self, cfg: &HostConfig, t: Instant) -> Diagnosis {
        if cfg.paused {
            return advice(
                0,
                tr("diagnosis.paused"),
                tr("diagnosis.paused_reason"),
                tr("diagnosis.paused_next"),
            );
        }
        let public = if self.comparison_fresh(t, cfg) {
            self.public
                .as_ref()
                .map(|(_, check)| check.reading().status)
        } else {
            None
        };
        self.explain(cfg, t, public)
    }

    fn explain(&self, cfg: &HostConfig, t: Instant, public: Option<LinkState>) -> Diagnosis {
        match self.problem {
            LOCAL_DOWN => {
                return advice(
                    1,
                    tr("diagnosis.local_network"),
                    tr("diagnosis.local_reason"),
                    tr("diagnosis.local_next"),
                )
            }
            CHECK_TOKEN => {
                return advice(
                    1,
                    tr("diagnosis.credentials"),
                    tr("diagnosis.credentials_reason"),
                    tr("diagnosis.credentials_next"),
                )
            }
            PRIVATE_ONLY => {
                return advice(
                    1,
                    tr("diagnosis.private"),
                    tr("diagnosis.private_reason"),
                    tr("diagnosis.private_next"),
                )
            }
            CHECK_ADDRESS => {
                return advice(
                    1,
                    tr("diagnosis.address"),
                    tr("diagnosis.address_reason"),
                    tr("diagnosis.address_next"),
                )
            }
            AUTH_FAILED => {
                return advice(
                    2,
                    tr("diagnosis.auth"),
                    tr("diagnosis.auth_reason"),
                    tr("diagnosis.auth_next"),
                )
            }
            WARMING => {
                return advice(
                    0,
                    tr("diagnosis.warm"),
                    tr("diagnosis.warm_reason"),
                    tr("diagnosis.warm_next"),
                )
            }
            TIMEOUT if self.ping.is_some() => {
                return advice(
                    1,
                    tr("diagnosis.timeout"),
                    tr("diagnosis.timeout_reason"),
                    tr("diagnosis.timeout_next"),
                )
            }
            _ => {}
        }
        if !self.problem.is_empty() {
            if self.ping.is_some() {
                return advice(
                    1,
                    tr("diagnosis.service"),
                    tr("diagnosis.service_reason"),
                    tr("diagnosis.service_next"),
                );
            }
            if cfg.metrics() && public.is_some_and(reachable) {
                return advice(
                    2,
                    tr("diagnosis.unreachable"),
                    tr("diagnosis.unreachable_reason"),
                    tr("diagnosis.unreachable_next"),
                );
            }
            let reason = if public.is_some() {
                tr("diagnosis.both_failed")
            } else {
                tr("diagnosis.no_connection")
            };
            return advice(
                2,
                if self.problem == TIMEOUT {
                    tr("diagnosis.connect_timeout")
                } else {
                    tr("diagnosis.connect_failed")
                },
                reason,
                if cfg.metrics() {
                    tr("diagnosis.check_agent")
                } else {
                    tr("diagnosis.check_host")
                },
            );
        }
        if self.last_seen.is_none() {
            return advice(
                0,
                tr("diagnosis.wait"),
                tr("diagnosis.wait_reason"),
                tr("diagnosis.wait_next"),
            );
        }
        if self.stale(t) {
            return advice(
                1,
                tr("diagnosis.stale"),
                tr("diagnosis.stale_reason"),
                tr("diagnosis.stale_next"),
            );
        }
        if self
            .ping
            .as_ref()
            .is_some_and(|p| p.status == LinkState::NoResponse)
        {
            return silent();
        }
        if let Some([cpu, _, disk]) = self.usage {
            if self.advisory == Advisory::Hot {
                return advice(
                    2,
                    tr("diagnosis.hot"),
                    tr("diagnosis.hot_reason"),
                    tr("diagnosis.hot_next"),
                );
            }
            if disk > 90. || self.advisory == Advisory::LowDisk {
                return advice(
                    2,
                    tr("diagnosis.disk"),
                    if disk > 90. {
                        tr("diagnosis.disk_used")
                    } else {
                        tr("diagnosis.disk_free")
                    },
                    tr("diagnosis.disk_next"),
                );
            }
            if self.advisory == Advisory::Pressure {
                return advice(
                    2,
                    tr("diagnosis.pressure"),
                    tr("diagnosis.pressure_reason"),
                    tr("diagnosis.pressure_next"),
                );
            }
            if self.advisory == Advisory::HighUsage {
                return advice(
                    2,
                    tr("diagnosis.ram"),
                    tr("diagnosis.ram_reason"),
                    tr("diagnosis.ram_next"),
                );
            }
            if cpu > 90. {
                if self.watch.cpu_alert() {
                    return advice(
                        1,
                        tr("diagnosis.load"),
                        tr("diagnosis.load_reason"),
                        tr("diagnosis.load_next"),
                    );
                }
                return advice(
                    1,
                    tr("diagnosis.cpu"),
                    tr("diagnosis.cpu_reason"),
                    tr("diagnosis.cpu_next"),
                );
            }
            if self.advisory == Advisory::Elevated {
                return advice(
                    1,
                    tr("diagnosis.elevated"),
                    tr("diagnosis.elevated_reason"),
                    tr("diagnosis.elevated_next"),
                );
            }
        }
        if public == Some(LinkState::NoResponse) {
            return silent();
        }
        if matches!(public, Some(LinkState::Offline | LinkState::Timeout)) {
            return advice(
                1,
                tr("diagnosis.public"),
                tr("diagnosis.public_reason"),
                tr("diagnosis.public_next"),
            );
        }
        if matches!(self.route, Some(Route::PeerRelay | Route::Relay(_))) {
            return advice(
                1,
                tr("diagnosis.relay"),
                tr("diagnosis.relay_reason"),
                tr("diagnosis.relay_next"),
            );
        }
        if self
            .ping
            .as_ref()
            .is_some_and(|p| p.status == LinkState::Slow)
        {
            return advice(
                1,
                tr("diagnosis.slow"),
                tr("diagnosis.slow_reason"),
                tr("diagnosis.slow_next"),
            );
        }
        advice(
            0,
            tr("diagnosis.healthy"),
            if cfg.metrics() {
                tr("diagnosis.healthy_agent")
            } else {
                tr("diagnosis.healthy_port")
            },
            if self.public.is_some() && public.is_none() {
                tr("diagnosis.wait_public")
            } else {
                tr("diagnosis.review")
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{collectors::summary::Summary, probes};

    fn config() -> HostConfig {
        let mut cfg: HostConfig = toml::from_str("name='Example'\nurl='127.0.0.1:1'").unwrap();
        cfg.inline_key = Some(format!("fixture-{}", std::process::id()));
        cfg
    }

    #[test]
    fn reachability_is_not_authentication_and_a_comparison_expires_independently() {
        let mut cfg = config();
        let now = Instant::now();
        let mut host = Host::new(&cfg);
        assert_eq!(host.diagnosis(&cfg, now).title, "Waiting for data");
        host.request_interval = Duration::from_secs(30);
        host.last_comparison = Some(now);
        host.problem = TIMEOUT;
        assert!(host.comparison_fresh(now + Duration::from_secs(8), &cfg));
        assert!(!host.comparison_fresh(now + Duration::from_secs(9), &cfg));
        assert_eq!(
            host.explain(&cfg, now, Some(LinkState::Connected)).title,
            "Private link unavailable"
        );
        assert_eq!(
            host.explain(&cfg, now, Some(LinkState::NoResponse)).title,
            "Connection timed out"
        );
        host.ping = Some(probes::latency(12));
        assert_eq!(host.diagnosis(&cfg, now).title, "Response timed out");
        for (problem, title) in [
            (CHECK_TOKEN, "Missing credentials"),
            (CHECK_ADDRESS, "Invalid agent address"),
            (AUTH_FAILED, "Agent rejected credentials"),
            (WARMING, "Agent starting up"),
            (PRIVATE_ONLY, "Private address required"),
            (LOCAL_DOWN, "Local network unavailable"),
        ] {
            host.problem = problem;
            let view = host.explain(&cfg, now, Some(LinkState::Connected));
            assert_eq!(view.title, title);
            assert!(!view.reason.contains(&cfg.url) && !view.next.contains(&cfg.url));
        }
        cfg.paused = true;
        assert_eq!(host.diagnosis(&cfg, now).title, "Monitoring paused");
    }

    #[test]
    fn never_infer_relay_or_current_load_from_stale_or_slow_samples() {
        let cfg = config();
        let now = Instant::now();
        let mut host = Host::new(&cfg);
        let mut data = Summary {
            sampled_at: crate::memo::now() / 1000 - 75,
            cpu: Some(99.),
            ..Default::default()
        };
        host.record(now, Some(&data));
        assert_eq!(host.diagnosis(&cfg, now).title, "Stale data");
        assert_eq!(host.row(&cfg, now).problem, "Stale data");
        data.sampled_at = crate::memo::now() / 1000;
        host.record(now, Some(&data));
        assert_eq!(host.diagnosis(&cfg, now).title, "High CPU usage now");
        data.cpu = None;
        host.record(now, Some(&data));
        host.ping = Some(probes::latency(460));
        assert_eq!(host.diagnosis(&cfg, now).title, "High latency now");
        host.route = Some(Route::PeerRelay);
        assert_eq!(host.diagnosis(&cfg, now).title, "Connected via relay");
        assert_eq!(
            host.explain(&cfg, now, Some(LinkState::NoResponse)).title,
            "Connected, no first byte"
        );
        assert_eq!(
            host.diagnosis(&cfg, now + Duration::from_secs(40)).title,
            "Stale data"
        );
        assert_eq!(
            host.row(&cfg, now + Duration::from_secs(40)).problem,
            "Stale data"
        );
    }

    #[test]
    fn diagnostics_distinguish_occupancy_pressure_and_sustained_cpu_load() {
        let cfg = config();
        let now = Instant::now();
        let mut host = Host::new(&cfg);
        let mut data = Summary {
            sampled_at: crate::memo::now() / 1000,
            cpu: Some(97.),
            ..Default::default()
        };
        data.alerts.memory = true;
        data.alerts.pressure_measured = Some(false);
        host.record(now, Some(&data));
        assert_eq!(host.diagnosis(&cfg, now).title, "High memory usage");
        host.advisory = Advisory::Pressure;
        assert_eq!(host.diagnosis(&cfg, now).title, "Critical memory pressure");
        data.alerts.memory = false;
        for i in 0..=12 {
            let t = now + Duration::from_secs(5 * i);
            host.record(t, Some(&data));
            host.watch
                .sample(t, Duration::from_secs(5), true, Some(&data));
            let expected = if i < 12 {
                "High CPU usage now"
            } else {
                "Sustained CPU load"
            };
            assert_eq!(host.diagnosis(&cfg, t).title, expected);
        }
    }
}
