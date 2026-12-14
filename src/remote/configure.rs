use super::{Host, HostConfig};
use crate::{agent::credential, App, Session};
use std::net::IpAddr;

pub(crate) const LIMIT: usize = 3;
pub(crate) const SETUP: &str = include_str!("setup.sh");

pub(super) fn endpoint(value: &str) -> Result<(String, String), &'static str> {
    let raw = value.trim().trim_end_matches('/');
    let (scheme, authority) = raw.split_once("://").unwrap_or(("http", raw));
    let invalid = "请填写主机地址，可附端口";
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
            .ok_or("端口范围为 1 到 65535")?,
    };
    let address = format!("{}:{port}", host.to_ascii_lowercase());
    Ok((format!("{scheme}://{address}"), address))
}

impl HostConfig {
    pub(super) fn metrics(&self) -> bool {
        self.inline_key.is_some() || self.token_file.is_some()
    }
    fn edit(
        old: Option<&Self>,
        name: &str,
        input: &str,
        metrics: bool,
        secret_input: &str,
    ) -> Result<Self, &'static str> {
        let (url, address) = endpoint(input)?;
        let name = name.trim();
        if name.chars().count() > 32 || name.chars().any(char::is_control) {
            return Err("名称最多 32 个字符");
        }
        let mut cfg = Self {
            name: if name.is_empty() {
                address
            } else {
                name.into()
            },
            url,
            inline_key: None,
            token_file: None,
            poll_interval_secs: old.map_or_else(super::default_interval, |v| v.poll_interval_secs),
        };
        if metrics {
            if !secret_input.trim().is_empty() {
                cfg.inline_key = Some(
                    credential(None, Some(secret_input)).map_err(|_| "请检查令牌，不能包含空格")?,
                );
            } else if let Some(prev) = old.filter(|c| c.metrics()) {
                if !endpoint(&prev.url).is_ok_and(|(url, _)| url == cfg.url) {
                    return Err("地址已更改，请重新填写令牌");
                }
                cfg.inline_key.clone_from(&prev.inline_key);
                cfg.token_file.clone_from(&prev.token_file);
            } else {
                return Err("请填写令牌，或选择仅延迟");
            }
        }
        Ok(cfg)
    }
}

impl Session {
    // 0 creates a server, other indices match the one-based detail selector.
    pub(crate) fn configure_host(
        &self,
        ui: &App,
        index: i32,
        name: &str,
        address: &str,
        metrics: bool,
        secret_input: &str,
        delete: bool,
    ) -> Result<(), &'static str> {
        let i = index as usize;
        let mut next = self.cfg.borrow().remote_hosts.clone();
        if !ui.get_vps() || self.selected.get() != 0 || i > next.len().min(LIMIT) {
            return Err("请返回列表重试");
        }
        if delete {
            if i == 0 {
                return Err("请选择主机");
            }
            next.remove(i - 1);
        } else {
            if i == 0 && next.len() >= LIMIT {
                return Err("最多添加三台主机");
            }
            let old = i.checked_sub(1).and_then(|idx| next.get(idx));
            let new = HostConfig::edit(old, name, address, metrics, secret_input)?;
            if next.iter().enumerate().any(|(idx, c)| {
                idx + 1 != i && endpoint(&c.url).is_ok_and(|(url, _)| url == new.url)
            }) {
                return Err("这个地址已经添加");
            }
            if i == 0 {
                next.push(new);
            } else {
                next[i - 1] = new;
            }
        }
        let before = std::mem::replace(&mut self.cfg.borrow_mut().remote_hosts, next);
        if !self.save_config(ui) {
            self.cfg.borrow_mut().remote_hosts = before;
            return Err("保存失败，请检查目录权限");
        }
        // Drop the old receiver together with its cached readings on edits.
        let mut hosts = self.hosts.borrow_mut();
        if delete {
            hosts.remove(i - 1);
        } else if i > 0 {
            hosts[i - 1] = Host::default();
        }
        hosts.resize_with(
            self.cfg.borrow().remote_hosts.len().min(LIMIT),
            Host::default,
        );
        drop(hosts);
        if !secret_input.trim().is_empty() {
            self.clipboard
                .borrow_mut()
                .0
                .retain(|v| v.trim() != secret_input.trim());
            self.publish_clipboard(ui);
        }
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
    fn credentials_do_not_follow_a_changed_address_or_downgrade() {
        let cfg = HostConfig {
            name: "a".into(),
            url: format!("https://{}", "localhost"),
            token_file: Some("fixture".into()),
            inline_key: None,
            poll_interval_secs: 12,
        };
        let edit = |address: &str, metrics| HostConfig::edit(Some(&cfg), "b", address, metrics, "");
        assert_eq!(edit(&cfg.url, true).unwrap().token_file, cfg.token_file);
        assert!(edit("localhost:443", true).is_err());
        assert!(edit("localhost:123", true).is_err());
        assert!(!edit("localhost:443", false).unwrap().metrics());
    }
}
