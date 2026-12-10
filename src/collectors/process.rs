use std::collections::HashMap;
use std::{fs, path::Path, time::Instant};

#[derive(Debug, PartialEq)]
struct Stat<'a> {
    name: &'a str,
    ticks: u64,
    start: u64,
    pages: u64,
}

fn parse(text: &str) -> Option<Stat<'_>> {
    let open = text.find('(')?;
    let end = text.rfind(')')?;
    let name = text.get(open + 1..end)?;
    let mut fields = text[end + 1..].split_ascii_whitespace(); // starts at field 3 (state)
    let user = fields.nth(11)?.parse::<u64>().ok()?;
    let system = fields.next()?.parse::<u64>().ok()?;
    let start = fields.nth(6)?.parse().ok()?;
    let pages = fields.nth(1)?.parse::<i64>().ok()?.max(0) as u64;
    Some(Stat {
        name,
        ticks: user.saturating_add(system),
        start,
        pages,
    })
}

#[derive(Default)]
pub struct Processes {
    ticks: HashMap<(u32, u64), u64>,
    time: Option<Instant>,
}

impl Processes {
    // CPU is normalized to one logical CPU, as in top's default Linux mode.
    pub fn sample(
        &mut self,
        cpu: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Vec<(String, f64)>> {
        if cancelled() {
            return None;
        }
        let now = Instant::now();
        let elapsed = self
            .time
            .map(|t| now.duration_since(t).as_secs_f64())
            .unwrap_or(0.);
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if (cpu && hz <= 0) || (!cpu && page <= 0) {
            return None;
        }
        let mut next = HashMap::new();
        let mut top = Vec::with_capacity(6);
        for entry in fs::read_dir(Path::new("/proc")).ok()?.flatten() {
            if cancelled() {
                return None;
            }
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            let Ok(bytes) = fs::read(entry.path().join("stat")) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            let Some(stat) = parse(&text) else { continue };
            let value = if cpu {
                let key = (pid, stat.start);
                next.insert(key, stat.ticks);
                let Some(old) = self.ticks.get(&key).filter(|_| elapsed > 0.) else {
                    continue;
                };
                stat.ticks.saturating_sub(*old) as f64 * 100. / (hz as f64 * elapsed)
            } else {
                stat.pages as f64 * page as f64
            };
            if top.len() < 5 || top.last().is_some_and(|r: &(String, f64)| value > r.1) {
                let name = stat.name.replace(['\n', '\r', '\t'], " ");
                top.push((name, value));
                top.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                top.truncate(5);
            }
        }
        self.ticks = next;
        self.time = Some(now);
        Some(top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_name_can_contain_spaces_and_closing_parens() {
        let line = "12 (a) b) S 1 2 3 4 5 6 7 8 9 10 100 25 0 0 20 0 1 0 4532 8192 19";
        assert_eq!(
            parse(line),
            Some(Stat {
                name: "a) b",
                ticks: 125,
                start: 4532,
                pages: 19
            })
        );
        assert!(parse("42 (truncated)").is_none());
    }
}
