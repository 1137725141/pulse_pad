use super::{percentage, Battery};
use std::{fs, path::Path};

pub(super) fn read(base: &Path) -> Option<Battery> {
    fs::read_dir(base).ok()?.flatten().find_map(|item| {
        let read = |key: &str| {
            fs::read_to_string(item.path().join(key))
                .ok()
                .map(|s| s.trim().to_owned())
        };
        if read("type")?.as_str() != "Battery"
            || read("scope").as_deref() == Some("Device")
            || read("present").as_deref() == Some("0")
        {
            return None;
        }
        let number = |key: &str| {
            read(key)?
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.)
        };
        let status = read("status")?;
        let charging = status == "Charging";
        let discharging = status == "Discharging";
        let volts = number("voltage_now").map(|v| v / 1e6);
        // Energy is reported in micro-watt-hours, charge in micro-amp-hours.
        // Compare capacities in the same units even when voltage is absent.
        let pair = |kind: &str| {
            let full = number(&format!("{kind}_full"))?;
            (full > 0.).then(|| {
                (
                    number(&format!("{kind}_now")),
                    full,
                    number(&format!("{kind}_full_design")),
                )
            })
        };
        let energy = pair("energy");
        let capacity = energy.or_else(|| pair("charge"));
        let charge = number("capacity")
            .filter(|&v| v <= 100.)
            .map(|v| v as u8)
            .or_else(|| {
                let (now, full, _) = capacity?;
                percentage(now?, full)
            })?;
        let health = capacity.and_then(|(_, full, design)| percentage(full, design?));
        let watts = number("power_now")
            .or_else(|| Some(number("current_now")? * volts?))
            .map(|v| v / 1e6);
        let minutes = number(if charging {
            "time_to_full_now"
        } else {
            "time_to_empty_now"
        })
        .filter(|&s| s > 0.)
        .map(|s| (s / 60.) as u32)
        .or_else(|| {
            let (now, full, _) = capacity?;
            let delta = if charging { full - now? } else { now? };
            let wh = delta * if energy.is_some() { 1. } else { volts? } / 1e6;
            Some((wh * 60. / watts.filter(|&p| p > 0.)?).round() as u32)
        });
        Some(Battery {
            charge,
            charging,
            discharging,
            watts,
            minutes,
            health,
            cycles: read("cycle_count").and_then(|n| n.parse().ok()),
        })
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sysfs_skips_peripherals_and_uses_consistent_charge_units() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("BAT1");
        fs::create_dir(&d).unwrap();
        for (k, v) in [
            ("type", "Battery"),
            ("scope", "Device"),
            ("status", "Discharging"),
            ("voltage_now", "12000000"),
            ("current_now", "1000000"),
            ("charge_now", "2000000"),
            ("charge_full", "4000000"),
            ("charge_full_design", "5000000"),
            ("cycle_count", "123"),
        ] {
            fs::write(d.join(k), v).unwrap();
        }
        assert!(read(dir.path()).is_none());
        fs::write(d.join("scope"), "System").unwrap();
        let b = read(dir.path()).unwrap();
        assert_eq!(
            (b.charge, b.watts, b.health, b.minutes, b.cycles),
            (50, Some(12.), Some(80), Some(120), Some(123))
        );
        assert!(b.discharging);
    }
}
