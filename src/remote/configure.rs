use super::{Host, HostConfig};
use crate::i18n::tr;
use crate::{agent::credential, App, Session};
use std::{
    io::{self, Write},
    net::IpAddr,
    path::Path,
};

pub(crate) const LIMIT: usize = 3;

// Borrow field values only during submission. Don't retain or log the form.
pub(crate) struct HostForm<'a> {
    pub name: &'a str,
    pub address: &'a str,
    pub metrics: bool,
    pub secret_input: &'a str,
    pub public_address: &'a str,
}

const INSTALL: &str = "bash -s -- install <<'PULSEPAD_SETUP'\n";
const UPGRADE: &str = "bash -s -- upgrade <<'PULSEPAD_SETUP'\n";
pub(crate) const LOCAL_UPGRADE: &str = "bash scripts/update_vps_agent.sh";

pub(crate) fn is_guide_command(text: &str) -> bool {
    let text = text.trim();
    text.starts_with(INSTALL) || text.starts_with(UPGRADE) || text == LOCAL_UPGRADE
}

// Only replace data in the quoted here document. Identifiers, commands,
// service definitions, endpoint and variable expansions are fixed by the script.
pub(crate) fn guide_command(upgrade: bool) -> String {
    let script = include_str!("setup.sh");
    let (before, data) = script.split_once("done <<'PULSEPAD_MESSAGES'\n").unwrap();
    let (english, after) = data.split_once("PULSEPAD_MESSAGES\n").unwrap();
    let mut command = String::with_capacity(script.len() + 512);
    command.push_str(if upgrade { UPGRADE } else { INSTALL });
    command.push_str(before);
    command.push_str("done <<'PULSEPAD_MESSAGES'\n");
    for line in english.lines() {
        let (name, _) = line.split_once('\t').unwrap();
        command.push_str(name);
        command.push('\t');
        command.push_str(tr(&format!("service.{name}")));
        command.push('\n');
    }
    command.push_str("PULSEPAD_MESSAGES\n");
    command.push_str(after);
    command.push_str("\nPULSEPAD_SETUP\n");
    command
}

pub(super) fn endpoint(value: &str) -> Result<(String, String), &'static str> {
    let raw = value.trim().trim_end_matches('/');
    let (scheme, authority) = raw.split_once("://").unwrap_or(("http", raw));
    let invalid = "host.enter_address";
    if !matches!(scheme, "http" | "https")
        || authority.is_empty()
        || authority.contains(['@', '/', '?', '#', '\\'])
    {
        return Err(invalid);
    }
    let parsed = authority
        .parse::<ureq::http::uri::Authority>()
        .map_err(|_| invalid)?;
    let host = parsed.host();
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if bare.parse::<IpAddr>().is_err()
        && (host.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            || host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            }))
    {
        return Err(invalid);
    }
    let port = match &authority[host.len()..] {
        "" if scheme == "https" => 443,
        "" if raw.contains("://") => 80,
        "" => 19190,
        suffix => suffix
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .filter(|p| *p > 0)
            .ok_or("host.port_range")?,
    };
    let address = format!("{}:{port}", host.to_ascii_lowercase());
    Ok((format!("{scheme}://{address}"), address))
}

impl HostConfig {
    pub(super) fn metrics(&self) -> bool {
        self.inline_key.is_some() || self.token_file.is_some()
    }

    pub(super) fn public_input(&self) -> &str {
        if self.metrics() {
            self.public_address.as_deref().unwrap_or("").trim()
        } else {
            ""
        }
    }

    // No implicit agent port, URL, or credentials on the comparison link.
    // Validate hand-written TOML by the same rules as the in-app editor.
    pub(super) fn public_endpoint(&self) -> Result<Option<String>, &'static str> {
        let input = self.public_input();
        if input.is_empty() {
            return Ok(None);
        }
        let invalid = "host.public_required";
        if input.contains('/')
            || !input
                .rsplit_once(':')
                .is_some_and(|(_, p)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid);
        }
        let (_, address) = endpoint(input).map_err(|_| invalid)?;
        if address.ends_with(":19190") || address == endpoint(&self.url)?.1 {
            return Err("host.existing_service");
        }
        Ok(Some(address))
    }

    // Only an explicit new input creates a file. Never rewrite an existing
    // inline credential or a user-managed token_file while editing other fields.
    fn stage_entered_key(&mut self, dir: &Path) -> io::Result<tempfile::TempPath> {
        let value = self
            .inline_key
            .as_ref()
            .ok_or_else(|| crate::config::invalid("missing new credential"))?;
        std::fs::create_dir_all(dir)?;
        let mut builder = tempfile::Builder::new();
        builder.prefix("host-").rand_bytes(16).suffix(".token");
        #[cfg(unix)]
        let mut file = builder.tempfile_in(dir)?;
        #[cfg(windows)]
        let mut file = builder.make_in(dir, crate::platform::create_credential)?;
        file.write_all(value.as_bytes())?;
        file.as_file().sync_all()?;
        if credential(Some(file.path()), None)? != *value {
            return Err(crate::config::invalid("credential verification failed"));
        }
        #[cfg(unix)]
        crate::config::sync_directory(&std::fs::File::open(dir)?)?;
        self.token_file = Some(file.path().to_owned());
        self.inline_key = None;
        Ok(file.into_temp_path())
    }

    fn edit(
        old: Option<&Self>,
        name: &str,
        input: &str,
        metrics: bool,
        secret_input: &str,
        public_address: &str,
    ) -> Result<Self, &'static str> {
        let (url, address) = endpoint(input)?;
        let name = name.trim();
        if name.chars().count() > 32 || name.chars().any(char::is_control) {
            return Err("host.name_length");
        }
        let mut cfg = Self {
            name: if name.is_empty() {
                address
            } else {
                name.into()
            },
            url,
            public_address: Some(public_address.into()),
            inline_key: None,
            token_file: None,
            quota: None,
            policy: Default::default(),
            paused: old.is_some_and(|c| c.paused),
            extensions: toml::Table::new(),
            poll_interval_secs: old.map_or_else(super::default_interval, |v| v.poll_interval_secs),
        };
        if let Some(previous) = old.filter(|c| {
            c.metrics() == metrics && endpoint(&c.url).is_ok_and(|(url, _)| url == cfg.url)
        }) {
            cfg.extensions.clone_from(&previous.extensions);
            if metrics {
                cfg.quota.clone_from(&previous.quota);
            }
        }
        if metrics {
            super::transport::validate_target(&cfg.url, !public_address.trim().is_empty())?;
            if !secret_input.trim().is_empty() {
                cfg.inline_key =
                    Some(credential(None, Some(secret_input)).map_err(|_| "host.token_invalid")?);
            } else if let Some(prev) = old.filter(|c| c.metrics()) {
                if !endpoint(&prev.url).is_ok_and(|(url, _)| url == cfg.url) {
                    return Err("host.token_changed");
                }
                cfg.inline_key.clone_from(&prev.inline_key);
                cfg.token_file.clone_from(&prev.token_file);
            } else {
                return Err("host.token_required");
            }
        }
        cfg.public_address = cfg.public_endpoint()?;
        Ok(cfg)
    }
}

impl Session {
    pub(crate) fn save_budget(
        &self,
        ui: &App,
        gb: &str,
        day: &str,
        direction: i32,
    ) -> Result<(), &'static str> {
        let i = self
            .selected
            .get()
            .checked_sub(1)
            .ok_or("host.select_agent")?;
        if !ui.get_vps()
            || ui.get_settings()
            || ui.get_mini()
            || !ui.get_show_traffic()
            || ui.get_traffic_mode() != crate::TrafficView::Budget
        {
            return Err("host.return_usage");
        }
        let quota = super::Quota::parse(gb, day, direction)?;
        let old = {
            let mut cfg = self.cfg.borrow_mut();
            let c = cfg
                .remote_hosts
                .get_mut(i)
                .filter(|c| c.metrics() && !c.paused)
                .ok_or("host.select_agent")?;
            let updated = quota.map(|value| super::HostSection {
                value,
                extensions: c
                    .quota
                    .as_ref()
                    .map(|q| q.extensions.clone())
                    .unwrap_or_default(),
            });
            std::mem::replace(&mut c.quota, updated)
        };
        if !self.save_config(ui) {
            self.cfg.borrow_mut().remote_hosts[i].quota = old;
            return Err("host.permissions");
        }
        self.journal
            .borrow_mut()
            .reconcile(&self.cfg.borrow().remote_hosts);
        ui.set_traffic_mode(crate::TrafficView::Totals);
        self.publish_hosts();
        Ok(())
    }

    // 0 creates a server, other indices match the one-based detail selector.
    pub(crate) fn configure_host(
        &self,
        ui: &App,
        index: i32,
        form: HostForm<'_>,
        delete: bool,
    ) -> Result<(), &'static str> {
        if ui.get_masked() {
            return Err("host.unmask");
        }
        let i = index as usize;
        let mut next = self.cfg.borrow().remote_hosts.clone();
        let mut staged = None;
        if !ui.get_vps() || self.selected.get() != 0 || i > next.len().min(LIMIT) {
            return Err("host.retry");
        }
        if delete {
            if i == 0 {
                return Err("host.select");
            }
            next.remove(i - 1);
        } else {
            if i == 0 && next.len() >= LIMIT {
                return Err("host.limit");
            }
            let old = i.checked_sub(1).and_then(|idx| next.get(idx));
            let mut new = HostConfig::edit(
                old,
                form.name,
                form.address,
                form.metrics,
                form.secret_input,
                form.public_address,
            )?;
            new.policy = old.map_or_else(Default::default, |c| c.policy.clone());
            if ui.get_policy_delay() >= 0 {
                let policy = &mut new.policy.value;
                policy.minutes = ui.get_policy_delay() as u64;
                policy.recovery = ui.get_policy_recovery();
                policy.quiet = ui.get_policy_quiet();
                policy.resources = ui.get_policy_resources();
                policy.traffic = ui.get_policy_traffic();
            }
            if next.iter().enumerate().any(|(idx, c)| {
                idx + 1 != i && endpoint(&c.url).is_ok_and(|(url, _)| url == new.url)
            }) {
                return Err("host.exists");
            }
            if form.metrics && !form.secret_input.trim().is_empty() {
                staged = Some(
                    new.stage_entered_key(&self.dir)
                        .map_err(|_| "host.permissions")?,
                );
            }
            if i == 0 {
                next.push(new);
            } else {
                next[i - 1] = new;
            }
        }
        let before = std::mem::replace(&mut self.cfg.borrow_mut().remote_hosts, next);
        let saved = self.save_config(ui);
        if let Some(mut path) = staged {
            // The directory sync can fail *after* the config rename. Only
            // discard this attempt's new file if it is definitely unreferenced.
            let published = saved
                || match std::fs::read_to_string(self.dir.join("config.toml")) {
                    Ok(text) => path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_none_or(|n| text.contains(n)),
                    Err(err) => err.kind() != io::ErrorKind::NotFound,
                };
            path.disable_cleanup(published);
        }
        if !saved {
            self.cfg.borrow_mut().remote_hosts = before;
            return Err("host.permissions");
        }
        // Changing only the comparison link must not discard agent history.
        let cfg = self.cfg.borrow();
        self.journal.borrow_mut().reconcile(&cfg.remote_hosts);
        let mut hosts = self.hosts.borrow_mut();
        if delete {
            hosts.remove(i - 1);
        } else if i > 0 {
            let prev = &before[i - 1];
            let next = &cfg.remote_hosts[i - 1];
            if endpoint(&prev.url).is_ok_and(|(url, _)| url == next.url)
                && prev.inline_key == next.inline_key
                && prev.token_file == next.token_file
            {
                if prev.public_address != next.public_address {
                    hosts[i - 1].public = Host::public_probe(next);
                    hosts[i - 1].comparison = Default::default();
                    hosts[i - 1].public_stats = Default::default();
                    hosts[i - 1].last_comparison = None;
                }
            } else {
                hosts[i - 1] = Host::new(next);
            }
        }
        if hosts.len() < cfg.remote_hosts.len().min(LIMIT) {
            let host = Host::new(&cfg.remote_hosts[hosts.len()]);
            hosts.push(host);
        }
        drop(hosts);
        drop(cfg);
        let entered = form.secret_input.trim();
        if !entered.is_empty() {
            self.clipboard
                .borrow_mut()
                .0
                .retain(|v| v.0.trim() != entered);
            self.publish_clipboard(ui);
        }
        self.clear_trend(ui);
        self.publish_hosts();
        self.poll_hosts(ui, false, false);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_defaults_and_invalid_ports() {
        assert_eq!(endpoint(" localhost ").unwrap().1, "localhost:19190");
        assert_eq!(
            endpoint(&format!("https://{}/", "localhost")).unwrap().1,
            "localhost:443"
        );
        assert_eq!(endpoint("[::1]:1234").unwrap().1, "[::1]:1234");
        for addr in [
            "",
            ":",
            "a b",
            "a:0",
            "a:65536",
            "999.999.999.999",
            "a:bad",
            "a:",
            "a/path",
            "ftp://<host>",
            "a@b",
            "a?b",
            "a#b",
        ] {
            assert!(endpoint(addr).is_err(), "{addr}");
        }
    }
    #[test]
    fn explicit_new_key_is_private_and_never_replaces_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let key = format!("{}-{}", std::process::id(), super::LIMIT);
        let mut host = HostConfig::edit(None, "test", "localhost", true, &key, "").unwrap();
        let staged = host.stage_entered_key(dir.path()).unwrap();
        staged.keep().unwrap();
        let first = host.token_file.clone().unwrap();
        assert!(host.inline_key.is_none());
        assert!(!toml::to_string(&host).unwrap().contains(&key));
        assert!(credential(Some(&first), None).unwrap() == key);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(first.metadata().unwrap().mode() & 0o777, 0o600);
        }
        let mut next = HostConfig::edit(Some(&host), "test", &host.url, true, &key, "").unwrap();
        let cancelled = next.stage_entered_key(dir.path()).unwrap();
        assert_ne!(next.token_file.as_ref(), Some(&first));
        drop(cancelled);
        assert!(!next.token_file.unwrap().exists());
        assert!(credential(Some(&first), None).unwrap() == key);
        let legacy = HostConfig::edit(None, "test", "localhost", true, &key, "").unwrap();
        let unchanged =
            HostConfig::edit(Some(&legacy), "edited", &legacy.url, true, "", "").unwrap();
        assert!(unchanged.inline_key == legacy.inline_key && unchanged.token_file.is_none());
    }

    #[test]
    fn credentials_do_not_follow_a_changed_address_or_downgrade() {
        let cfg = HostConfig {
            name: "a".into(),
            url: format!("https://{}", "localhost"),
            public_address: None,
            token_file: Some("fixture".into()),
            inline_key: None,
            extensions: toml::Table::new(),
            paused: false,
            quota: None,
            policy: Default::default(),
            poll_interval_secs: 12,
        };
        let edit =
            |address: &str, metrics| HostConfig::edit(Some(&cfg), "b", address, metrics, "", "");
        assert_eq!(edit(&cfg.url, true).unwrap().token_file, cfg.token_file);
        assert!(edit("localhost:443", true).is_err());
        assert!(edit("localhost:123", true).is_err());
        assert!(!edit("localhost:443", false).unwrap().metrics());
    }

    #[test]
    fn optional_comparison_requires_an_explicit_non_agent_service() {
        let old: HostConfig = toml::from_str(
            r#"
            name = "test"
            url = "127.0.0.1:9000"
            token_file = "fixture"
            poll_interval_secs = 12
        "#,
        )
        .unwrap();
        assert!(old.public_address.is_none());
        assert!(!toml::to_string(&old).unwrap().contains("public_address"));
        let edit = |input: &str| HostConfig::edit(Some(&old), "test", &old.url, true, "", input);
        for input in [
            "127.0.0.1:9000",
            "localhost:19190",
            "localhost",
            "localhost:0",
            "localhost:65536",
            "localhost:443/",
            "localhost:443/path",
            "localhost:443?arg",
            "user@localhost:443",
            "[::1]",
            "localhost:+443",
        ] {
            assert!(edit(input).is_err(), "{input}");
        }
        assert!(edit(&format!("https://{}:443", "localhost")).is_err());
        let edited = edit("  LOCALHOST:443  ").unwrap();
        assert_eq!(edited.public_input(), "localhost:443");
        assert_eq!(edited.token_file, old.token_file);
        assert_eq!(edited.poll_interval_secs, 12);
        let saved: HostConfig = toml::from_str(&toml::to_string(&edited).unwrap()).unwrap();
        assert_eq!(
            saved.public_endpoint().unwrap().as_deref(),
            Some("localhost:443")
        );
        assert_eq!(edit("[::1]:443").unwrap().public_input(), "[::1]:443");
        assert!(HostConfig::edit(Some(&saved), "", &old.url, true, "", " ")
            .unwrap()
            .public_address
            .is_none());
        let plain =
            HostConfig::edit(Some(&saved), "", &old.url, false, "", "localhost:443").unwrap();
        assert!(plain.public_address.is_none() && !plain.metrics());
    }
}
