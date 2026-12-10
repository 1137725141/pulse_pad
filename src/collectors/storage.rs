use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::os::unix::{ffi::OsStringExt, fs::MetadataExt};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub struct Capacity {
    pub available: f64,
    pub used_percent: f64,
    pub free_percent: f64,
}

pub fn capacity() -> Option<Capacity> {
    let mut buf = std::mem::MaybeUninit::uninit();
    // SAFETY: the path is NUL-terminated and statvfs initializes buf on success.
    if unsafe { libc::statvfs(b"/\0".as_ptr().cast(), buf.as_mut_ptr()) } != 0 {
        return None;
    }
    let s = unsafe { buf.assume_init() };
    let used = s.f_blocks.saturating_sub(s.f_bfree);
    if s.f_blocks == 0 {
        return None;
    }
    Some(Capacity {
        available: s.f_bavail as f64 * s.f_frsize as f64,
        used_percent: 100.0 * used as f64 / (used as f64 + s.f_bavail as f64).max(1.),
        free_percent: 100.0 * s.f_bavail as f64 / s.f_blocks as f64,
    })
}

// mountinfo also identifies same-device bind mounts, which st_dev alone cannot detect.
fn mountpoints() -> HashSet<PathBuf> {
    let text = fs::read("/proc/self/mountinfo").unwrap_or_default();
    text.split(|&c| c == b'\n')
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
        .collect()
}

// A large package cache can contain millions of hard links. Limit the inode
// table, splitting only an overflowing bucket into two exact recounts.
fn directory_size(
    path: &Path,
    dev: u64,
    mounts: &HashSet<PathBuf>,
    cancelled: &impl Fn() -> bool,
    inode_limit: usize,
) -> Option<u64> {
    let mut pending = vec![(0u64, 0u64)]; // (low-bit mask, matching bits)
    let mut total = fs::symlink_metadata(path).ok()?.blocks() * 512;
    let mut linked = HashSet::new();

    while let Some((mask, bucket)) = pending.pop() {
        let mut iterators = vec![fs::read_dir(path).ok()?];
        let mut blocks = 0u64;
        linked.clear();

        while let Some(iter) = iterators.last_mut() {
            if cancelled() {
                return None;
            }
            let Some(entry) = iter.next() else {
                iterators.pop();
                continue;
            };
            let Ok(entry) = entry else { continue };
            let p = entry.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if m.dev() != dev || mounts.contains(&p) {
                continue;
            }
            if m.is_dir() {
                if let Ok(child) = fs::read_dir(p) {
                    iterators.push(child);
                }
            }
            if m.ino() & mask != bucket {
                continue;
            }
            if !m.is_dir() && m.nlink() > 1 {
                if !linked.insert(m.ino()) {
                    continue;
                }
                if linked.len() > inode_limit {
                    break;
                }
            }
            blocks += m.blocks();
        }
        if linked.len() > inode_limit {
            let bit = mask + 1;
            pending.push((mask | bit, bucket | bit));
            pending.push((mask | bit, bucket));
        } else {
            total += blocks * 512;
        }
    }
    Some(total)
}

pub fn largest(root: &Path, cancelled: impl Fn() -> bool) -> Option<Vec<(String, u64)>> {
    let dev = fs::metadata(root).ok()?.dev();
    let mounts = mountpoints();
    let mut top = Vec::new();
    for entry in fs::read_dir(root).ok()?.flatten() {
        if cancelled() {
            return None;
        }
        let path = entry.path();
        if ["/proc", "/sys", "/dev", "/run", "/mnt", "/media"]
            .iter()
            .any(|p| path == Path::new(p))
        {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir() || meta.dev() != dev || mounts.contains(&path) {
            continue;
        }
        let Some(size) = directory_size(&path, dev, &mounts, &cancelled, 32_768) else {
            if cancelled() {
                return None;
            }
            continue;
        };
        top.push((path.to_string_lossy().into_owned(), size));
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        top.truncate(5);
    }
    Some(top)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_ranking_keeps_five_entries() {
        let root = tempfile::tempdir().unwrap();
        for n in 1..=8 {
            let path = root.path().join(n.to_string());
            fs::create_dir(&path).unwrap();
            fs::write(path.join("data"), vec![1; n * 16_384]).unwrap();
        }
        let top = largest(root.path(), || false).unwrap();
        let names: Vec<_> = top
            .iter()
            .map(|(p, _)| Path::new(p).file_name().unwrap())
            .collect();
        assert_eq!(names, ["8", "7", "6", "5", "4"]);
    }

    #[test]
    fn traversal_counts_allocated_blocks_and_skips_links() {
        let root =
            std::env::temp_dir().join(format!("pulsepad-storage-test-{}", std::process::id()));
        let dir = root.join("sub");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a"), vec![1; 10_000]).unwrap();
        fs::hard_link(dir.join("a"), dir.join("b")).unwrap();
        std::os::unix::fs::symlink(&root, dir.join("loop")).unwrap();
        fs::write(dir.join("c"), b"also linked").unwrap();
        fs::hard_link(dir.join("c"), dir.join("d")).unwrap();
        let expected = [&dir, &dir.join("a"), &dir.join("c"), &dir.join("loop")]
            .iter()
            .map(|p| fs::symlink_metadata(p).unwrap().blocks() * 512)
            .sum::<u64>();
        assert_eq!(largest(&root, || false).unwrap()[0].1, expected);
        let dev = fs::metadata(&dir).unwrap().dev();
        assert_eq!(
            directory_size(&dir, dev, &HashSet::new(), &|| false, 1),
            Some(expected)
        );
        assert!(largest(&root, || true).is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
