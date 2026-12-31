use crate::i18n::tr;
use serde::{Deserialize, Serialize};

pub const GIB: f64 = 1_073_741_824.0;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Pressure {
    #[default]
    Unknown,
    Normal,
    Elevated,
    Critical,
}

impl Pressure {
    #[cfg(any(test, target_os = "macos"))]
    pub fn darwin(level: Option<u32>) -> Self {
        // kern.memorystatus_vm_pressure_level exports dispatch flags.
        match level {
            Some(1) => Self::Normal,
            Some(2) => Self::Elevated,
            Some(4) => Self::Critical,
            _ => Self::Unknown,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Critical => tr("pressure.critical"),
            Self::Elevated => tr("pressure.high"),
            _ => "",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub swap_used: u64,
    pub swap_total: Option<u64>,
    pub psi: Option<f64>,
    pub pressure: Pressure,
}

impl Memory {
    pub fn measured_pressure(&self) -> bool {
        self.pressure != Pressure::Unknown
            && (cfg!(any(windows, target_os = "macos")) || self.psi.is_some())
    }
    pub fn warning(&self) -> bool {
        if self.measured_pressure() {
            self.pressure == Pressure::Critical
        } else {
            self.percent() > 90.
        }
    }

    pub fn percent(&self) -> f64 {
        self.used as f64 * 100.0 / self.total.max(1) as f64
    }
    pub fn summary(&self) -> String {
        let mut text = match self.swap_total {
            None => tr("swap.unknown").to_owned(),
            Some(0) => tr("swap.off").to_owned(),
            Some(total) => {
                let used = match self.swap_used {
                    0 => "0".into(),
                    1..=5_368_709 => "<0.01".into(),
                    _ => format!("{:.2}", self.swap_used as f64 / GIB),
                };
                format!("Swap {used} / {:.2} GiB", total as f64 / GIB)
            }
        };
        if let Some(psi) = self.psi {
            text.push_str(&format!("    PSI {psi:.1}%"));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dispatch_pressure_and_swap_are_independent() {
        assert_eq!(Pressure::darwin(None).badge(), "");
        assert_eq!(Pressure::darwin(Some(1)).badge(), "");
        assert_eq!(Pressure::darwin(Some(2)).badge(), "Elevated");
        assert_eq!(Pressure::darwin(Some(4)).badge(), "Critical");
        let mut m = Memory {
            total: 100,
            used: 89,
            swap_used: 0,
            swap_total: Some(0),
            psi: None,
            pressure: Pressure::Normal,
        };
        assert!(m.pressure.badge().is_empty());
        assert_eq!(m.summary(), "Swap disabled");
        m.swap_total = Some(2 << 30);
        assert_eq!(m.summary(), "Swap 0 / 2.00 GiB");
        m.swap_used = 1 << 30;
        m.psi = Some(1.2);
        assert_eq!(m.summary(), "Swap 1.00 / 2.00 GiB    PSI 1.2%");
    }
}
