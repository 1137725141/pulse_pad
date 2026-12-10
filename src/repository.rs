pub fn slug(value: &str) -> Option<&str> {
    let (owner, project) = value.split_once('/')?;
    let valid = |part: &str| {
        !part.is_empty()
            && !matches!(part, "." | "..")
            && part.len() <= 100
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
    };
    (valid(owner) && valid(project)).then_some(value)
}

pub fn from_origin(origin: &str) -> Option<&str> {
    let origin = origin.trim().trim_end_matches('/');
    let path = if let Some(path) = origin.strip_prefix("git@github.com:") {
        path
    } else {
        let (scheme, rest) = origin.split_once("://")?;
        if !matches!(scheme, "https" | "ssh" | "http" | "git") {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        let host = authority.rsplit('@').next()?.split(':').next()?;
        if !host.eq_ignore_ascii_case("github.com") {
            return None;
        }
        path
    };
    slug(path.strip_suffix(".git").unwrap_or(path))
}
