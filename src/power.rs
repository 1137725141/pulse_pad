//! Laptop-only, local readings. Never part of a VPS summary.
use crate::i18n::tr;
use std::time::{Duration, Instant};
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[derive(Default)]
struct Battery {
    charge: u8,
    discharging: bool,
    charging: bool,
    watts: Option<f64>,
    minutes: Option<u32>,
    health: Option<u8>,
    cycles: Option<u32>,
}
fn percentage(value: f64, capacity: f64) -> Option<u8> {
    (value.is_finite() && capacity.is_finite() && value >= 0. && capacity > 0.)
        .then(|| ((value / capacity * 100.).round().min(100.)) as u8)
}
impl Battery {
    fn labels(&self) -> [String; 2] {
        let status = if self.discharging {
            tr("battery.discharging")
        } else if self.charging {
            tr("battery.charging")
        } else {
            tr("battery.ac")
        };
        let mut first = format!("{}%  ·  {status}", self.charge);
        if let Some(m) = self
            .minutes
            .filter(|&m| m > 0 && m < 6000 && (self.charging || self.discharging))
        {
            let suffix = if self.discharging {
                tr("battery.left")
            } else {
                tr("battery.until")
            };
            first.push_str(&format!(
                "  ·  {}",
                msg!(
                    "battery.estimate",
                    hours = m / 60,
                    minutes = format_args!("{:02}", m % 60),
                    state = suffix
                )
            ));
        }
        let mut details = vec![];
        if let Some(power) = self.watts.filter(|&p| p > 0.05 && p < 500.) {
            details.push(msg!("battery.watts", power = format_args!("{power:.1}")));
        }
        if let Some(health) = self.health.filter(|&n| n > 0) {
            details.push(msg!("battery.health", health = health));
        }
        if let Some(c) = self.cycles {
            details.push(msg!("battery.cycles", c = c));
        }
        [first, details.join("  ·  ")]
    }
}
#[derive(Default)]
pub struct Power {
    last: Option<Instant>,
    reading: Option<Battery>,
    pub labels: [String; 2],
}
impl Power {
    pub fn relabel(&mut self) {
        self.labels = self
            .reading
            .as_ref()
            .map(Battery::labels)
            .unwrap_or_default();
    }

    pub fn battery(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_none_or(|at| now.duration_since(at) >= Duration::from_secs(60))
        {
            #[cfg(target_os = "linux")]
            let reading = linux::read(std::path::Path::new("/sys/class/power_supply"));
            #[cfg(target_os = "macos")]
            let reading = macos::read();
            #[cfg(windows)]
            let reading = {
                use windows_sys::Win32::System::Power::*;
                let mut s = SYSTEM_POWER_STATUS::default();
                (unsafe { GetSystemPowerStatus(&mut s) } != 0
                    && s.BatteryFlag & 128 == 0
                    && s.BatteryLifePercent <= 100)
                    .then(|| Battery {
                        charge: percentage(s.BatteryLifePercent as f64, 100.).unwrap_or_default(),
                        discharging: s.ACLineStatus == 0,
                        charging: s.BatteryFlag & 8 != 0,
                        minutes: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
                        ..Default::default()
                    })
            };
            self.last = Some(now);
            self.reading = reading;
            self.relabel();
        }
        self.reading.as_ref().is_some_and(|r| r.discharging)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_data_does_not_become_fictional_battery_health() {
        assert_eq!(percentage(200., 0.), None);
        assert_eq!(percentage(303., 300.), Some(100));
        let b = Battery {
            charge: 45,
            minutes: Some(100),
            ..Default::default()
        };
        let [line, detail] = b.labels();
        assert_eq!(line, "45%  ·  Plugged in");
        assert!(detail.is_empty());
    }
}
