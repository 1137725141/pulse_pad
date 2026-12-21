//! Explanations use the latest observations only. No retry, additional
//! connection, private response text or latency-based route guessing.
use super::{
    routes::Route, Host, HostConfig, AUTH_FAILED, CHECK_ADDRESS, CHECK_TOKEN, LOCAL_DOWN,
    PRIVATE_ONLY, TIMEOUT, WARMING,
};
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
        "已建连，未收到首字节",
        "通过代理或隧道时，连接耗时不能代表实际响应。",
        "若服务需要先发送请求，请改选会主动响应的已有服务。",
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
                "已暂停监控",
                "暂停期间不判断主机状态。",
                "恢复监控后等待新的采样。",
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
                    "本机网络不可用",
                    "没有可用的本机网络接口，已暂停故障计时。",
                    "请先检查本机网络，恢复后再看主机状态。",
                )
            }
            CHECK_TOKEN => {
                return advice(
                    1,
                    "缺少有效凭据",
                    "无法读取主机的认证信息。",
                    "在编辑主机中重新配置令牌，或检查本地令牌文件。",
                )
            }
            PRIVATE_ONLY => {
                return advice(
                    1,
                    "需要私网采集地址",
                    "该地址不符合私网采集规则。",
                    "请填写采集端的私网地址，公网对照端口只用于测速。",
                )
            }
            CHECK_ADDRESS => {
                return advice(
                    1,
                    "采集地址无效",
                    "尚未建立到目标的连接。",
                    "请在编辑主机中检查地址和端口。",
                )
            }
            AUTH_FAILED => {
                return advice(
                    2,
                    "采集端拒绝认证",
                    "已收到服务响应，资源数据不可用。",
                    "请核对本机与采集端的令牌是否一致。",
                )
            }
            WARMING => {
                return advice(
                    0,
                    "采集端正在预热",
                    "已连接，暂时还没有完整摘要。",
                    "等待下一轮自动采样。",
                )
            }
            TIMEOUT if self.ping.is_some() => {
                return advice(
                    1,
                    "服务响应超时",
                    "TCP 已建连，未及时收到完整的采集响应。",
                    "检查采集端运行状态和负载，再查看线路趋势。",
                )
            }
            _ => {}
        }
        if !self.problem.is_empty() {
            if self.ping.is_some() {
                return advice(
                    1,
                    "采集服务异常",
                    "端口已连接，未获得可用的资源摘要。",
                    "检查服务端口、采集端版本与运行日志。",
                );
            }
            if cfg.metrics() && public.is_some_and(reachable) {
                return advice(
                    2,
                    "内网采集未连通",
                    "公网对照近期可达，采集连接失败。",
                    "请检查两端私网连接和采集服务是否在运行。",
                );
            }
            let reason = if public.is_some() {
                "两条线路均无可用结果，暂时无法定位故障。"
            } else {
                "没有有效连接，不能据此确定主机已关机。"
            };
            return advice(
                2,
                if self.problem == TIMEOUT {
                    "建连超时"
                } else {
                    "连接失败"
                },
                reason,
                if cfg.metrics() {
                    "检查本机网络、私网和采集服务，再查看最近事件。"
                } else {
                    "请确认目标地址、端口和服务状态。"
                },
            );
        }
        if self.last_seen.is_none() {
            return advice(
                0,
                "等待采样",
                "尚无可用的线路测量。",
                "首个请求完成后会自动更新。",
            );
        }
        if self.stale(t) {
            return advice(
                1,
                "数据已过期",
                "上一次采样过旧，或两端系统时间存在偏差。",
                "检查系统时间与采集服务，等待新数据再判断负载。",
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
                    "CPU 温度偏高",
                    "采集端温度超过 88°C。",
                    "核对持续负载，必要时检查主机散热。",
                );
            }
            if disk > 90. || self.advisory == Advisory::LowDisk {
                return advice(
                    2,
                    "磁盘空间偏低",
                    if disk > 90. {
                        "根分区已用超过 90%。"
                    } else {
                        "根分区可用空间不足 10%。"
                    },
                    "展开磁盘排行，核对占用较大的目录。",
                );
            }
            if self.advisory == Advisory::Pressure {
                return advice(
                    2,
                    "内存压力紧绷",
                    "采集端报告了较高的内存压力。",
                    "展开内存排行，结合 Swap 和历史趋势判断。",
                );
            }
            if self.advisory == Advisory::HighUsage {
                return advice(
                    2,
                    "内存占用偏高",
                    "采集端缺少实测压力信号，按占用率预警。",
                    "对照内存趋势与排行，单看占用率无法判断等待压力。",
                );
            }
            if cpu > 90. {
                if self.watch.cpu_alert() {
                    return advice(
                        1,
                        "CPU 持续高负载",
                        "CPU 已触发持续负载预警，当前仍高于 90%。",
                        "展开 CPU 排行，结合资源趋势定位持续占用的应用。",
                    );
                }
                return advice(
                    1,
                    "CPU 当前负载较高",
                    "本次 CPU 超过 90%，单点峰值可能是短时任务。",
                    "查看资源趋势与 CPU 排行，确认是否持续。",
                );
            }
            if self.advisory == Advisory::Elevated {
                return advice(
                    1,
                    "内存压力升高",
                    "压力已有上升，尚未达到紧绷等级。",
                    "查看内存趋势，结合可用的 PSI 和 Swap 读数判断。",
                );
            }
        }
        if public == Some(LinkState::NoResponse) {
            return silent();
        }
        if matches!(public, Some(LinkState::Offline | LinkState::Timeout)) {
            return advice(
                1,
                "公网对照连接失败",
                "资源采集正常，公网对照没有及时连通。",
                "检查已有公网服务的端口和本机网络路径。",
            );
        }
        if matches!(self.route, Some(Route::PeerRelay | Route::Relay(_))) {
            return advice(
                1,
                "当前经中继连接",
                "已确认采集路径使用中继，链路可能更长。",
                "可对照近期线路趋势。中继本身不代表主机故障。",
            );
        }
        if self
            .ping
            .as_ref()
            .is_some_and(|p| p.status == LinkState::Slow)
        {
            return advice(
                1,
                "当前延迟较高",
                "连接可用，单次延迟无法定位具体原因。",
                "查看五分钟走势与过去 24 小时的线路统计。",
            );
        }
        advice(
            0,
            "近期采样正常",
            if cfg.metrics() {
                "连接可用，已收到资源摘要。"
            } else {
                "已连接到指定服务，仅监测该端口。"
            },
            if self.public.is_some() && public.is_none() {
                "公网对照暂无近期样本，可返回概览等待更新。"
            } else {
                "可在延迟趋势中查看波动与失败记录。"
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
        assert_eq!(host.diagnosis(&cfg, now).title, "等待采样");
        host.request_interval = Duration::from_secs(30);
        host.last_comparison = Some(now);
        host.problem = TIMEOUT;
        assert!(host.comparison_fresh(now + Duration::from_secs(8), &cfg));
        assert!(!host.comparison_fresh(now + Duration::from_secs(9), &cfg));
        assert_eq!(
            host.explain(&cfg, now, Some(LinkState::Connected)).title,
            "内网采集未连通"
        );
        assert_eq!(
            host.explain(&cfg, now, Some(LinkState::NoResponse)).title,
            "建连超时"
        );
        host.ping = Some(probes::latency(12));
        assert_eq!(host.diagnosis(&cfg, now).title, "服务响应超时");
        for (problem, title) in [
            (CHECK_TOKEN, "缺少有效凭据"),
            (CHECK_ADDRESS, "采集地址无效"),
            (AUTH_FAILED, "采集端拒绝认证"),
            (WARMING, "采集端正在预热"),
            (PRIVATE_ONLY, "需要私网采集地址"),
            (LOCAL_DOWN, "本机网络不可用"),
        ] {
            host.problem = problem;
            let view = host.explain(&cfg, now, Some(LinkState::Connected));
            assert_eq!(view.title, title);
            assert!(!view.reason.contains(&cfg.url) && !view.next.contains(&cfg.url));
        }
        cfg.paused = true;
        assert_eq!(host.diagnosis(&cfg, now).title, "已暂停监控");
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
        assert_eq!(host.diagnosis(&cfg, now).title, "数据已过期");
        assert_eq!(host.row(&cfg, now).problem, "数据已过期");
        data.sampled_at = crate::memo::now() / 1000;
        host.record(now, Some(&data));
        assert_eq!(host.diagnosis(&cfg, now).title, "CPU 当前负载较高");
        data.cpu = None;
        host.record(now, Some(&data));
        host.ping = Some(probes::latency(460));
        assert_eq!(host.diagnosis(&cfg, now).title, "当前延迟较高");
        host.route = Some(Route::PeerRelay);
        assert_eq!(host.diagnosis(&cfg, now).title, "当前经中继连接");
        assert_eq!(
            host.explain(&cfg, now, Some(LinkState::NoResponse)).title,
            "已建连，未收到首字节"
        );
        assert_eq!(
            host.diagnosis(&cfg, now + Duration::from_secs(40)).title,
            "数据已过期"
        );
        assert_eq!(
            host.row(&cfg, now + Duration::from_secs(40)).problem,
            "数据已过期"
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
        assert_eq!(host.diagnosis(&cfg, now).title, "内存占用偏高");
        host.advisory = Advisory::Pressure;
        assert_eq!(host.diagnosis(&cfg, now).title, "内存压力紧绷");
        data.alerts.memory = false;
        for i in 0..=12 {
            let t = now + Duration::from_secs(5 * i);
            host.record(t, Some(&data));
            host.watch
                .sample(t, Duration::from_secs(5), true, Some(&data));
            let expected = if i < 12 {
                "CPU 当前负载较高"
            } else {
                "CPU 持续高负载"
            };
            assert_eq!(host.diagnosis(&cfg, t).title, expected);
        }
    }
}
