use std::{collections::HashSet, ffi::OsString, fs, os::unix::ffi::OsStringExt, path::PathBuf};
// mountinfo also identifies same-device bind mounts, which st_dev alone cannot detect.
pub fn mountpoints() -> HashSet<PathBuf> {
    let text = fs::read("/proc/self/mountinfo").unwrap_or_default();
    let mut mounts: HashSet<PathBuf> = text
        .split(|&c| c == b'\n')
        .filter_map(|l| l.split(|&c| c == b' ').nth(4))
        .map(|s| {
            let mut out = Vec::with_capacity(s.len());
            let mut i = 0;
            while i < s.len() {
                if s[i] == b'\\'
                    && s.get(i + 1..i + 4).is_some_and(|v| {
                        v[0] <= b'3' && v.iter().all(|b| (b'0'..=b'7').contains(b))
                    })
                {
                    out.push((s[i + 1] - b'0') * 64 + (s[i + 2] - b'0') * 8 + (s[i + 3] - b'0'));
                    i += 4;
                } else {
                    out.push(s[i]);
                    i += 1;
                }
            }
            PathBuf::from(OsString::from_vec(out))
        })
        .collect();
    mounts.extend(["/proc", "/sys", "/dev", "/run", "/mnt", "/media"].map(PathBuf::from));
    mounts
}
