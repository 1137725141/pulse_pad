//! Time the agent's own TCP connection, after DNS and before TLS or sampling.
use crate::probes::Handshake;
use std::{
    fmt,
    net::IpAddr,
    sync::{Arc, OnceLock},
    time::Instant,
};
use ureq::unversioned::{
    resolver::DefaultResolver,
    transport::{ConnectionDetails, Connector, RustlsConnector, TcpConnector},
};

#[derive(Debug)]
pub(super) struct PublicTarget;

impl fmt::Display for PublicTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("agent requires a private address")
    }
}

impl std::error::Error for PublicTarget {}

pub(super) fn private(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback() || v4.is_private() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local(),
    }
}

// Accept an explicitly configured HTTPS gateway for older single-link hosts.
// A dual-link card always needs a private target for its "内网" reading.
pub(super) fn validate_target(base: &str, dual: bool) -> Result<(), &'static str> {
    let target = base
        .parse::<ureq::http::Uri>()
        .map_err(|_| super::CHECK_ADDRESS)?;
    if dual || target.scheme_str() != Some("https") {
        if let Some(ip) = target
            .host()
            .and_then(|h| h.trim_matches(['[', ']']).parse().ok())
        {
            if !private(ip) {
                return Err("请填写采集端的 Tailscale 私网地址");
            }
        }
    }
    Ok(())
}

#[derive(Debug)]
struct AgentTcp {
    dual: bool,
    handshake: Arc<OnceLock<Handshake>>,
}

impl Connector for AgentTcp {
    type Out = <TcpConnector as Connector>::Out;

    fn connect(
        &self,
        details: &ConnectionDetails<'_>,
        chained: Option<()>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        // Check the addresses that will actually be dialled, not a separate
        // lookup. Reject a mixed DNS answer before opening any connection.
        if (self.dual || !details.needs_tls()) && details.addrs.iter().any(|a| !private(a.ip())) {
            return Err(ureq::Error::Other(Box::new(PublicTarget)));
        }
        let start = Instant::now();
        let stream = TcpConnector::default().connect(details, chained)?;
        if stream.is_some() {
            let ms = start.elapsed().as_millis() as u64;
            // ureq keeps the socket private. Don't guess which peer answered
            // if DNS returned distinct addresses. The timing is still valid.
            let peer = details
                .addrs
                .first()
                .map(|a| a.ip().to_canonical())
                .filter(|ip| details.addrs.iter().all(|a| a.ip().to_canonical() == *ip));
            let _ = self.handshake.set(Handshake {
                ms,
                peer,
                source: None,
                tunnel: false,
            });
        }
        Ok(stream)
    }
}

pub(super) fn agent(
    config: ureq::config::Config,
    dual: bool,
) -> (ureq::Agent, Arc<OnceLock<Handshake>>) {
    let handshake = Arc::new(OnceLock::new());
    let connector = AgentTcp {
        dual,
        handshake: handshake.clone(),
    }
    .chain(RustlsConnector::default());
    (
        ureq::Agent::with_parts(config, connector, DefaultResolver::default()),
        handshake,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
    use ureq::unversioned::{
        resolver::{ResolvedSocketAddrs, Resolver},
        transport::NextTimeout,
    };

    #[test]
    fn agent_requires_private_addresses_for_http_or_dual_link() {
        for second in [64, 127] {
            assert!(private(Ipv4Addr::new(100, second, 0, 1).into()));
        }
        for second in [63, 128] {
            assert!(!private(Ipv4Addr::new(100, second, 0, 1).into()));
        }
        assert!(private(Ipv6Addr::LOCALHOST.into()));
        assert!(private(Ipv4Addr::LOCALHOST.to_ipv6_mapped().into()));
        let outside = Ipv4Addr::new(192, 0, 2, 1);
        assert!(!private(outside.to_ipv6_mapped().into()));
        let http = format!("http://{outside}:19190");
        let https = format!("https://{outside}:443");
        assert!(validate_target(&http, false).is_err());
        assert!(validate_target(&https, true).is_err());
        assert!(validate_target(&https, false).is_ok());
        assert!(
            validate_target(&format!("http://[{}]:443", outside.to_ipv6_mapped()), true).is_err()
        );
    }

    #[test]
    fn mixed_dns_answer_is_rejected_before_connecting_to_the_first_address() {
        #[derive(Debug)]
        struct Mixed(SocketAddr);
        impl Resolver for Mixed {
            fn resolve(
                &self,
                _: &ureq::http::Uri,
                _: &ureq::config::Config,
                _: NextTimeout,
            ) -> Result<ResolvedSocketAddrs, ureq::Error> {
                let mut result = self.empty();
                result.push(self.0);
                result.push(SocketAddr::from(([192, 0, 2, 1], self.0.port())));
                Ok(result)
            }
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let config = ureq::Agent::config_builder()
            .proxy(None)
            .timeout_global(Some(std::time::Duration::from_secs(1)))
            .build();
        let connector = AgentTcp {
            dual: true,
            handshake: Arc::default(),
        };
        let http =
            ureq::Agent::with_parts(config, connector, Mixed(listener.local_addr().unwrap()));
        let err = http
            .get(format!("http://{}/", "localhost"))
            .call()
            .unwrap_err();
        assert!(matches!(err, ureq::Error::Other(e) if e.is::<PublicTarget>()));
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}
