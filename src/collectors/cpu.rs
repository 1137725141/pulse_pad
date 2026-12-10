use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default)]
struct Ticks {
    total: u64,
    idle: u64,
}

#[derive(Default)]
pub struct Cpu(BTreeMap<String, Ticks>);

impl Cpu {
    pub fn update(&mut self, stat: &str) -> (Option<f64>, Option<f64>) {
        let mut next = BTreeMap::new();
        let (mut total, mut peak): (Option<f64>, Option<f64>) = (None, None);
        for line in stat.lines().take_while(|l| l.starts_with("cpu")) {
            let mut fields = line.split_ascii_whitespace();
            let Some(name) = fields.next() else { continue };
            // guest and guest_nice are already included in user and nice.
            let Some(values) = fields
                .take(8)
                .map(|v| v.parse::<u64>().ok())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            if values.len() < 4 {
                continue;
            }
            let ticks = Ticks {
                total: values.iter().sum(),
                idle: values[3] + values.get(4).copied().unwrap_or(0),
            };
            if let Some(old) = self.0.get(name) {
                let elapsed = ticks.total.saturating_sub(old.total);
                if elapsed > 0 {
                    let busy = elapsed.saturating_sub(ticks.idle.saturating_sub(old.idle));
                    let p = 100.0 * busy as f64 / elapsed as f64;
                    if name == "cpu" {
                        total = Some(p);
                    } else {
                        peak = Some(peak.unwrap_or(0.0).max(p));
                    }
                }
            }
            next.insert(name.into(), ticks);
        }
        self.0 = next;
        (total, peak)
    }
}

// Select package sensors, never an unrelated hwmon (e.g. a GPU).
pub fn temperature_paths(root: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return paths;
    };
    for dir in entries.flatten().map(|e| e.path()) {
        let chip = fs::read_to_string(dir.join("name")).unwrap_or_default();
        if !matches!(chip.trim(), "coretemp" | "k10temp") {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut package = Vec::new();
        let mut control = None;
        for entry in entries.flatten() {
            let file = entry.file_name();
            let Some(base) = file
                .to_str()
                .and_then(|s| s.strip_suffix("_label"))
                .filter(|s| s.starts_with("temp"))
            else {
                continue;
            };
            let label = fs::read_to_string(entry.path()).unwrap_or_default();
            let input = dir.join(format!("{base}_input"));
            if label.trim().starts_with("Package id") || label.trim() == "Tdie" {
                package.push(input);
            } else if label.trim() == "Tctl" {
                control = Some(input);
            }
        }
        if package.is_empty() && chip.trim() == "k10temp" {
            package.push(control.unwrap_or_else(|| dir.join("temp1_input")));
        }
        paths.extend(package);
    }
    paths
}

pub fn temperature(paths: &[PathBuf]) -> Option<f64> {
    paths
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok()?.trim().parse::<i32>().ok())
        .filter(|t| (-40_000..=150_000).contains(t))
        .max()
        .map(|t| t as f64 / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guest_time_is_not_counted_twice_and_hotplug_needs_baseline() {
        let mut cpu = Cpu::default();
        assert_eq!(cpu.update("cpu 10 0 0 90\ncpu0 2 0 0 98"), (None, None));
        assert_eq!(
            cpu.update("cpu 15 0 0 95 0 0 0 0 5 0\ncpu0 12 0 0 98\ncpu1 5 0 0 5"),
            (Some(50.0), Some(100.0))
        );
    }
}
