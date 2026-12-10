use std::{fs, path::Path};

fn unescape(unit: &str) -> Option<String> {
    let mut out = Vec::with_capacity(unit.len());
    let mut bytes = unit.bytes();
    while let Some(b) = bytes.next() {
        if b == b'\\' {
            if bytes.next()? != b'x' {
                return None;
            }
            let hi = char::from(bytes.next()?).to_digit(16)?;
            let lo = char::from(bytes.next()?).to_digit(16)?;
            out.push((hi * 16 + lo) as u8);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out)
        .ok()
        .filter(|s| !s.chars().any(char::is_control))
}

fn scope(cgroups: &str) -> Option<String> {
    cgroups
        .lines()
        .filter_map(|line| line.splitn(3, ':').nth(2))
        .flat_map(|path| path.rsplit('/'))
        .find_map(|part| {
            let scope = part.strip_suffix(".scope")?.strip_prefix("app-")?;
            let (id, instance) = scope
                .strip_prefix("gnome-")
                .unwrap_or(scope)
                .rsplit_once('-')?;
            if id.is_empty() || instance.is_empty() {
                return None;
            }
            unescape(id)
        })
}

fn display(raw: &str) -> String {
    let name = raw
        .trim()
        .trim_end_matches(" (deleted)")
        .trim_end_matches(".desktop");
    let lower = name.to_ascii_lowercase();
    let known = match lower.as_str() {
        "chrome" | "google-chrome" | "google-chrome-stable" | "com.google.chrome" => "Chrome",
        "firefox" | "firefox-esr" | "org.mozilla.firefox" | "firefox_firefox" => "Firefox",
        "feishu" | "bytedance-feishu" | "com.bytedance.feishu" => "Feishu",
        "code" | "visual-studio-code" | "com.visualstudio.code" => "VS Code",
        "cursor" | "cursor-cursor" => "Cursor",
        _ => {
            let mut chars = name.chars();
            return match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str())
                    .replace(char::is_control, " "),
                None => "?".into(),
            };
        }
    };
    known.into()
}

pub fn identify(dir: &Path, comm: &[u8]) -> String {
    if let Some(id) = fs::read_to_string(dir.join("cgroup"))
        .ok()
        .and_then(|s| scope(&s))
    {
        return display(&id);
    }
    if let Ok(path) = fs::read_link(dir.join("exe")) {
        if let Some(name) = path.file_name() {
            return display(&name.to_string_lossy());
        }
    }
    // stat field 2 is the same comm as /proc/<pid>/comm.
    if !comm.is_empty() {
        return display(&String::from_utf8_lossy(comm));
    }
    display(&fs::read_to_string(dir.join("comm")).unwrap_or_default())
}

#[derive(Clone, Copy, Default)]
pub struct Usage {
    pub count: usize,
    pub ticks: u64,
    private: u64,
    shared: u64,
}

impl Usage {
    pub fn add_memory(&mut self, resident: u64, shared: u64) {
        self.private += resident.saturating_sub(shared);
        self.shared = self.shared.max(shared);
    }
    pub fn pages(&self) -> u64 {
        self.private + self.shared
    }
    pub fn label(&self, name: &str) -> String {
        if self.count > 1 {
            format!("{name} ({})", self.count)
        } else {
            name.into()
        }
    }
}

pub fn statm(bytes: &[u8]) -> Option<(u64, u64)> {
    let mut fields = std::str::from_utf8(bytes)
        .ok()?
        .split_ascii_whitespace()
        .skip(1);
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_executable_comm_precedence() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        fs::write(p.join("comm"), "Isolated Web Co\n").unwrap();
        std::os::unix::fs::symlink("/usr/lib/firefox/firefox", p.join("exe")).unwrap();
        assert_eq!(identify(p, b""), "Firefox");
        fs::write(
            p.join("cgroup"),
            "0::/user.slice/app-gnome-google\\x2dchrome-1234.scope/leaf\n",
        )
        .unwrap();
        assert_eq!(identify(p, b""), "Chrome");
        assert_eq!(
            scope("7:name=systemd:/app-code-1122.scope").as_deref(),
            Some("code")
        );
        fs::remove_file(p.join("exe")).unwrap();
        fs::remove_file(p.join("cgroup")).unwrap();
        assert_eq!(identify(p, b""), "Isolated Web Co");
        for (name, expected) in [
            ("code", "VS Code"),
            ("cursor", "Cursor"),
            ("feishu", "Feishu"),
            ("worker", "Worker"),
        ] {
            assert_eq!(display(name), expected);
        }
    }
    #[test]
    fn shared_pages_counted_once_and_titles_include_count() {
        let mut u = Usage {
            count: 18,
            ..Default::default()
        };
        for line in [b"900 120 40" as &[u8], b"700 80 30", b"99 10 20"] {
            let (rss, shared) = statm(line).unwrap();
            u.add_memory(rss, shared);
        }
        assert_eq!(u.pages(), 170);
        assert_eq!(u.label("Chrome"), "Chrome (18)");
        assert!(statm(b"42 19").is_none());
    }
}
