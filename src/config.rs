use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const CARDS: [&str; 4] = ["cpu", "memory", "storage", "network"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Network {
    pub selected: Option<String>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub aliases: BTreeMap<String, String>,
    pub overrides: BTreeMap<String, bool>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            selected: None,
            include: vec!["*".into()],
            exclude: ["lo", "veth*", "br-*"].map(String::from).to_vec(),
            aliases: BTreeMap::new(),
            overrides: BTreeMap::new(),
        }
    }
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

impl Network {
    pub fn visible(&self, name: &str) -> bool {
        self.overrides.get(name).copied().unwrap_or_else(|| {
            self.include.iter().any(|p| matches(p, name))
                && !self.exclude.iter().any(|p| matches(p, name))
        })
    }

    pub fn select(&mut self, name: Option<String>) {
        self.selected = name.filter(|n| !n.is_empty());
        if let Some(n) = &self.selected {
            if !self.visible(n) {
                self.overrides.insert(n.clone(), true);
            }
        }
    }

    pub fn label<'a>(&'a self, name: &'a str) -> &'a str {
        self.aliases
            .get(name)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(name)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub group_processes_by_app: bool,
    pub github_repo: String,
    pub auto_check_updates: bool,
    pub frameless: bool,
    pub window_opacity: f64,
    #[serde(alias = "pinned")]
    pub always_on_top: bool,
    pub refresh_seconds: u64,
    pub order: Vec<String>,
    pub hidden: Vec<String>,
    pub network: Network,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            group_processes_by_app: true,
            github_repo: env!("PULSE_PAD_REPO").to_owned(),
            auto_check_updates: true,
            frameless: true,
            window_opacity: 0.90,
            always_on_top: true,
            refresh_seconds: 1,
            order: CARDS.map(String::from).to_vec(),
            hidden: Vec::new(),
            network: Network::default(),
        }
    }
}

impl Config {
    pub fn normalize(&mut self) {
        if let Some(repo) = crate::repository::from_origin(&self.github_repo) {
            self.github_repo = repo.to_owned();
        }
        self.window_opacity = if self.window_opacity.is_finite() {
            self.window_opacity.clamp(0.50, 1.)
        } else {
            Self::default().window_opacity
        };
        self.refresh_seconds = self.refresh_seconds.clamp(1, 3);
        let selected = self.network.selected.take();
        self.network.select(selected);
        let mut seen = HashSet::new();
        self.order
            .retain(|s| CARDS.contains(&s.as_str()) && seen.insert(s.clone()));
        self.order.extend(
            CARDS
                .iter()
                .filter(|s| !seen.contains(**s))
                .map(|s| s.to_string()),
        );
        self.hidden.retain(|s| CARDS.contains(&s.as_str()));
        self.hidden.sort();
        self.hidden.dedup();
    }

    pub fn toggle(&mut self, id: &str) {
        if let Some(i) = self.hidden.iter().position(|s| s == id) {
            self.hidden.remove(i);
        } else if CARDS.contains(&id) {
            self.hidden.push(id.into());
        }
    }

    pub fn shift(&mut self, id: &str, direction: i32) {
        if let Some(i) = self.order.iter().position(|s| s == id) {
            let j = i as i32 + direction.signum();
            if (0..self.order.len() as i32).contains(&j) {
                self.order.swap(i, j as usize);
            }
        }
    }
}

pub fn directory() -> io::Result<PathBuf> {
    if let Some(base) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(base.join("pulse_pad"));
    }
    std::env::var_os("HOME")
        .map(|p| PathBuf::from(p).join(".config/pulse_pad"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is unset"))
}

// Only absence initializes defaults. A malformed file must survive startup intact.
pub fn read<T: Default>(path: &Path, parse: impl FnOnce(&str) -> io::Result<T>) -> io::Result<T> {
    match fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}

pub fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = path
        .parent()
        .ok_or_else(|| invalid("missing parent directory"))?;
    fs::create_dir_all(dir)?;
    let (tmp, mut file) = loop {
        let name = format!(
            ".pulse_pad-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let tmp = dir.join(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
        {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        fs::File::open(dir)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_partial_config_preserve_all_cards() {
        let mut c: Config =
            toml::from_str("order = ['memory', 'bad', 'memory']\nrefresh_seconds = 99").unwrap();
        c.normalize();
        assert_eq!(c.order, ["memory", "cpu", "storage", "network"]);
        assert_eq!(c.refresh_seconds, 3);
        c.shift("cpu", -1);
        c.shift("cpu", -1);
        assert_eq!(c.order[0], "cpu");
    }

    #[test]
    fn opacity_bounds_and_blank_alias() {
        for (input, expected) in [(0.2, 0.50), (2., 1.), (f64::NAN, 0.90), (0.78, 0.78)] {
            let mut cfg = Config {
                window_opacity: input,
                ..Config::default()
            };
            cfg.normalize();
            assert_eq!(cfg.window_opacity, expected);
        }
        let mut network = Network::default();
        network.aliases.insert("enp2s0".into(), "  ".into());
        assert_eq!(network.label("enp2s0"), "enp2s0");
    }

    #[test]
    fn network_patterns_and_explicit_switches() {
        let mut n = Network::default();
        assert!(!n.visible("br-test"));
        assert!(n.visible("docker0"));
        n.include = vec!["tun*".into(), "lo".into()];
        assert!(n.visible("tun0"));
        assert!(!n.visible("eth0"));
        assert!(!n.visible("lo"));
        n.overrides.insert("lo".into(), true);
        assert!(n.visible("lo"));
    }
}
