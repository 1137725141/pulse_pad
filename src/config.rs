use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

// Only the first four slots share the local and remote summary arrays.
pub const METRIC_COUNT: usize = 4;
pub const CARDS: [&str; METRIC_COUNT + 1] = ["cpu", "memory", "storage", "network", "gpu"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Network {
    pub selected: Option<String>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub aliases: BTreeMap<String, String>,
    pub overrides: BTreeMap<String, bool>,
    #[serde(flatten)]
    extensions: toml::Table,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            selected: None,
            include: vec!["*".into()],
            exclude: crate::platform::NETWORK_EXCLUDE
                .iter()
                .copied()
                .map(String::from)
                .collect(),
            aliases: BTreeMap::new(),
            overrides: BTreeMap::new(),
            extensions: toml::Table::new(),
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

// Persist the names, independent of the ordering of the Slint controls.
#[derive(Serialize, Deserialize)]
#[serde(remote = "crate::ThemeMode", rename_all = "lowercase")]
enum ModeDef {
    Dark,
    Light,
    System,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "crate::Accent", rename_all = "lowercase")]
enum AccentDef {
    Blue,
    Violet,
    Teal,
    Orange,
    Custom,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: crate::i18n::Language,
    pub focus_minutes: u64,
    pub mini_metrics: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remote_hosts: Vec<crate::remote::HostConfig>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<crate::probes::Probe>,
    pub close_to_tray: bool,
    pub privacy_mask: bool,
    pub clip_minutes: u64,
    pub snapshots: bool,
    pub edge_hide: bool,
    pub snap: bool,
    pub tray_cpu: bool,
    pub filter_sensitive: bool,
    pub displays: std::collections::BTreeMap<String, [i32; 2]>,
    pub clipboard_pause_until: Option<u64>,
    pub alerts_enabled: bool,
    pub pressure_alerts: bool,
    pub vps_background: bool,
    pub window_position: Option<[i32; 2]>,
    pub group_processes_by_app: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub watched_apps: Vec<String>,
    pub github_repo: String,
    pub auto_check_updates: bool,
    pub auto_download_updates: bool,
    pub frameless: bool,
    #[serde(with = "ModeDef")]
    pub theme: crate::ThemeMode,
    #[serde(with = "AccentDef")]
    pub accent: crate::Accent,
    pub custom_accent: String,
    pub high_contrast: bool,
    pub auto_fade: bool,
    // Keep the pre-theme field as the dark preference when upgrading.
    pub window_opacity: f64,
    pub light_window_opacity: f64,
    pub ui_scale_percent: i32,
    #[serde(alias = "pinned")]
    pub always_on_top: bool,
    pub refresh_seconds: u64,
    // A missing order, like a pre-GPU order, needs migration in normalize().
    #[serde(default)]
    pub order: Vec<String>,
    pub hidden: Vec<String>,
    pub network: Network,
    // Writing a language preference must also preserve user-defined sections
    // and settings introduced by other versions of the desktop application.
    #[serde(flatten)]
    pub(crate) extensions: toml::Table,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: Default::default(),
            focus_minutes: 25,
            mini_metrics: vec!["cpu".into(), "memory".into(), "timer".into()],
            remote_hosts: Vec::new(),
            probes: Vec::new(),
            close_to_tray: false,
            privacy_mask: false,
            clip_minutes: 0,
            snapshots: false,
            edge_hide: false,
            snap: true,
            tray_cpu: false,
            filter_sensitive: true,
            displays: Default::default(),
            clipboard_pause_until: None,
            alerts_enabled: true,
            pressure_alerts: true,
            vps_background: true,
            window_position: None,
            group_processes_by_app: true,
            watched_apps: Vec::new(),
            github_repo: "1137725141/pulse_pad".into(),
            auto_check_updates: true,
            auto_download_updates: false,
            frameless: true,
            theme: crate::ThemeMode::Dark,
            accent: crate::Accent::Blue,
            custom_accent: "#CC4884".into(),
            high_contrast: false,
            auto_fade: false,
            window_opacity: 0.90,
            light_window_opacity: 0.96,
            ui_scale_percent: 100,
            always_on_top: true,
            refresh_seconds: 1,
            order: CARDS.map(String::from).to_vec(),
            hidden: vec!["gpu".into()],
            network: Network::default(),
            extensions: toml::Table::new(),
        }
    }
}

impl Config {
    pub fn opacity(&self, light: bool) -> f64 {
        if light {
            self.light_window_opacity
        } else {
            self.window_opacity
        }
    }

    pub fn preferences(&self) -> slint::ModelRc<bool> {
        crate::model(vec![
            self.snapshots,
            self.snap,
            self.edge_hide,
            self.tray_cpu,
            self.filter_sensitive,
            self.pressure_alerts,
        ])
    }
    pub fn normalize(&mut self) {
        if let Some(repo) = crate::repository::from_origin(&self.github_repo) {
            self.github_repo = repo.to_owned();
        }
        self.window_opacity = if self.window_opacity.is_finite() {
            self.window_opacity.clamp(0.50, 1.)
        } else {
            Self::default().window_opacity
        };
        self.light_window_opacity = if self.light_window_opacity.is_finite() {
            self.light_window_opacity.clamp(0.50, 1.)
        } else {
            Self::default().light_window_opacity
        };
        self.custom_accent = crate::appearance::hex(&self.custom_accent)
            .unwrap_or_else(|| Self::default().custom_accent);
        if self.ui_scale_percent != 85 {
            self.ui_scale_percent = 100;
        }
        if !(1..=99).contains(&self.focus_minutes) {
            self.focus_minutes = 25;
        }
        self.mini_metrics
            .retain(|v| matches!(v.as_str(), "cpu" | "memory" | "network" | "timer"));
        self.mini_metrics.sort();
        self.mini_metrics.dedup();
        if self.mini_metrics.is_empty() {
            self.mini_metrics = Self::default().mini_metrics;
        }
        self.refresh_seconds = self.refresh_seconds.clamp(1, 3);
        let mut watched = HashSet::new();
        self.watched_apps.retain(|name| {
            !name.trim().is_empty()
                && name.len() <= 4096
                && !name.contains(char::is_control)
                && watched.insert(name.clone())
        });
        self.watched_apps.truncate(3);
        let selected = self.network.selected.take();
        self.network.select(selected);
        let mut seen = HashSet::new();
        self.order
            .retain(|s| CARDS.contains(&s.as_str()) && seen.insert(s.clone()));
        if !seen.contains("gpu") {
            self.hidden.push("gpu".into());
        }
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

    pub fn mini_layout(&self) -> crate::MiniLayout {
        let has = |id: &str| self.mini_metrics.iter().any(|key| key == id);
        crate::MiniLayout {
            cpu: has("cpu"),
            memory: has("memory"),
            network: has("network"),
            timer: has("timer"),
        }
    }

    pub fn change_mini(&mut self, key: &str) {
        match key {
            "focus" => self.mini_metrics = Self::default().mini_metrics,
            "speed" => self.mini_metrics = vec!["cpu".into(), "memory".into(), "network".into()],
            "cpu" | "memory" | "network" | "timer" => {
                if let Some(i) = self.mini_metrics.iter().position(|v| v == key) {
                    if self.mini_metrics.len() > 1 {
                        self.mini_metrics.remove(i);
                    }
                } else {
                    self.mini_metrics.push(key.into());
                }
            }
            _ => {}
        }
    }

    pub fn toggle(&mut self, id: &str) {
        if let Some(i) = self.hidden.iter().position(|s| s == id) {
            self.hidden.remove(i);
        } else if CARDS.contains(&id) {
            self.hidden.push(id.into());
        }
    }

    pub fn card_preset(&mut self, all: bool, has_gpu: bool) {
        // A missing adapter must not overwrite its saved visibility preference.
        self.hidden.retain(|id| !has_gpu && id == "gpu");
        if !all {
            self.hidden.extend(
                CARDS
                    .into_iter()
                    .filter(|id| has_gpu || *id != "gpu")
                    .filter(|id| !matches!(*id, "cpu" | "memory"))
                    .map(String::from),
            );
        }
    }

    pub fn move_card_to_top(&mut self, id: &str) {
        if let Some(i) = self.order.iter().position(|s| s == id) {
            self.order[..=i].rotate_right(1);
        }
    }

    pub fn move_visible_card(&mut self, from: &str, to: &str, has_gpu: bool) -> bool {
        // Rotate only the slots on the dashboard. Hidden cards and an absent
        // adapter keep their exact positions when they become visible again.
        let slots: Vec<_> = self
            .order
            .iter()
            .enumerate()
            .filter(|(_, key)| (has_gpu || *key != "gpu") && !self.hidden.contains(key))
            .map(|(i, _)| i)
            .collect();
        let row = |key: &str| slots.iter().position(|&i| self.order[i] == key);
        let (Some(from), Some(to)) = (row(from), row(to)) else {
            return false;
        };
        if from < to {
            for i in from..to {
                self.order.swap(slots[i], slots[i + 1]);
            }
        } else {
            for i in (to..from).rev() {
                self.order.swap(slots[i], slots[i + 1]);
            }
        }
        from != to
    }
}

pub fn directory() -> io::Result<PathBuf> {
    data_dir(
        std::env::var_os("PULSE_PAD_CONFIG_DIR").map(PathBuf::from),
        crate::platform::default_dir,
    )
}

fn data_dir(
    override_dir: Option<PathBuf>,
    default: impl FnOnce() -> io::Result<PathBuf>,
) -> io::Result<PathBuf> {
    if let Some(path) = override_dir {
        if !path.is_absolute() {
            return Err(invalid(
                "PULSE_PAD_CONFIG_DIR requires an absolute directory",
            ));
        }
        return Ok(path);
    }
    default()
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

// Rust uses F_FULLFSYNC for File::sync_all on Apple. Use the directory
// fsync operation after renaming an already-synced regular file.
#[cfg(unix)]
pub fn sync_directory(dir: &fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    loop {
        if unsafe { libc::fsync(dir.as_raw_fd()) } == 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.kind() != io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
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
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        options.mode(0o600);
        match options.write(true).create_new(true).open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        {
            fs::rename(&tmp, path)?;
            sync_directory(&fs::File::open(dir)?)
        }
        #[cfg(windows)]
        crate::platform::commit_file(&tmp, path)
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
    fn config_directory_override_is_exact_and_isolated() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(
            data_dir(Some(temp.path().into()), || panic!("unexpected default")).unwrap(),
            temp.path()
        );
        assert!(data_dir(Some("relative".into()), || panic!("unexpected default")).is_err());
        assert_eq!(
            data_dir(None, || Ok("/platform/default".into())).unwrap(),
            Path::new("/platform/default")
        );
    }

    #[test]
    fn defaults_and_partial_config_preserve_all_cards() {
        let mut c: Config =
            toml::from_str("order = ['memory', 'bad', 'memory']\nrefresh_seconds = 99").unwrap();
        c.normalize();
        assert_eq!(c.order, ["memory", "cpu", "storage", "network", "gpu"]);
        assert_eq!(c.hidden, ["gpu"]);
        assert_eq!(c.refresh_seconds, 3);
        c.move_card_to_top("network");
        c.move_card_to_top("network");
        c.move_card_to_top("unknown");
        assert_eq!(c.order, ["network", "memory", "cpu", "storage", "gpu"]);
        assert_eq!(c.hidden, ["gpu"]);
    }

    #[test]
    fn moving_visible_cards_preserves_hidden_and_unavailable_slots() {
        let mut cfg = Config {
            order: ["network", "gpu", "memory", "storage", "cpu"]
                .map(String::from)
                .to_vec(),
            hidden: vec!["storage".into()],
            ..Config::default()
        };
        for (a, b) in [
            ("gpu", "cpu"),
            ("cpu", "storage"),
            ("cpu", "unknown"),
            ("memory", "memory"),
        ] {
            assert!(!cfg.move_visible_card(a, b, false));
        }
        assert!(cfg.move_visible_card("cpu", "network", false));
        assert_eq!(cfg.order, ["cpu", "gpu", "network", "storage", "memory"]);
        assert!(cfg.move_visible_card("cpu", "memory", false));
        assert_eq!(cfg.order, ["network", "gpu", "memory", "storage", "cpu"]);
        assert!(cfg.move_visible_card("gpu", "cpu", true));
        assert_eq!(cfg.order, ["network", "memory", "cpu", "storage", "gpu"]);
        assert_eq!(cfg.hidden, ["storage"]);
    }

    #[test]
    fn old_layouts_keep_their_visible_cards_and_gpu_opt_in_survives_reload() {
        for old in [
            "hidden = ['storage', 'network']",
            "order = ['memory', 'cpu', 'network', 'storage']\nhidden = ['storage', 'network']",
        ] {
            let mut c: Config = toml::from_str(old).unwrap();
            c.normalize();
            assert_eq!(c.hidden, ["gpu", "network", "storage"]);
            c.toggle("gpu");
            c.move_card_to_top("gpu");
            let order = c.order.clone();
            let mut restored: Config = toml::from_str(&toml::to_string(&c).unwrap()).unwrap();
            restored.normalize();
            assert_eq!(restored.hidden, ["network", "storage"]);
            assert_eq!(restored.order[0], "gpu");
            restored.card_preset(false, true);
            restored.normalize();
            assert_eq!(restored.hidden, ["gpu", "network", "storage"]);
            restored.card_preset(true, true);
            assert!(restored.hidden.is_empty());
            assert_eq!(restored.order, order);
        }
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
        assert!(!n.visible(if cfg!(target_os = "macos") {
            "bridge0"
        } else {
            "br-test"
        }));
        assert!(n.visible("docker0"));
        n.include = vec!["tun*".into(), "lo".into()];
        assert!(n.visible("tun0"));
        assert!(!n.visible("eth0"));
        assert!(!n.visible("lo"));
        n.overrides.insert("lo".into(), true);
        assert!(n.visible("lo"));
    }
}
