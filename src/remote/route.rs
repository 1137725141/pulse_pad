#[cfg_attr(windows, allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Direct,
    PeerRelay,
    Relay(String),
}
impl Route {
    pub fn code(&self) -> &str {
        match self {
            Self::Direct => "direct",
            Self::PeerRelay => "peer",
            Self::Relay(code) => code,
        }
    }
}

#[cfg(windows)]
#[derive(Default)]
pub(super) struct Batch {}
#[cfg(windows)]
impl Batch {
    // The Unix LocalAPI is unavailable. Never infer relay status from RTT.
    pub fn lookup(&self, _: std::net::IpAddr) -> Option<Route> {
        None
    }
}
