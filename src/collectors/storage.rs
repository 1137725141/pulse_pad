use super::native::mountpoints;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub struct Capacity {
    pub available: f64,
    pub used_percent: f64,
    pub free_percent: f64,
}

pub fn capacity() -> Option<Capacity> {
    let mut buf = std::mem::MaybeUninit::uninit();
    // SAFETY: the path is NUL-terminated and statvfs initializes buf on success.
    if unsafe { libc::statvfs(c"/".as_ptr(), buf.as_mut_ptr()) } != 0 {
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
    Some(
        children(root, cancelled)?
            .into_iter()
            .map(|(path, bytes)| (path.to_string_lossy().into_owned(), bytes))
            .collect(),
    )
}

// The desktop navigates by the actual directory entry, never by a possibly
// elided, annotated or lossy display name. Recheck ancestors on each scan:
// a cached directory may have been replaced with a symlink or a mount.
fn checked_device(root: &Path, mounts: &HashSet<PathBuf>) -> Option<u64> {
    if !root.is_absolute() {
        return None;
    }
    let mut p = PathBuf::from("/");
    let dev = fs::symlink_metadata(&p).ok()?.dev();
    for component in root.components().skip(1) {
        let std::path::Component::Normal(name) = component else {
            return None;
        };
        p.push(name);
        if mounts.contains(&p) {
            return None;
        }
        let m = fs::symlink_metadata(&p).ok()?;
        if !m.is_dir() || m.dev() != dev {
            return None;
        }
    }
    Some(dev)
}

pub fn browsable(path: &Path) -> bool {
    checked_device(path, &mountpoints()).is_some()
}

pub fn desktop_children(root: &Path, cancelled: impl Fn() -> bool) -> Option<Vec<(PathBuf, u64)>> {
    let mounts = mountpoints();
    let dev = checked_device(root, &mounts)?;
    scan(root, dev, &mounts, cancelled)
}

fn children(root: &Path, cancelled: impl Fn() -> bool) -> Option<Vec<(PathBuf, u64)>> {
    // Temporary test trees may live on another volume. Enforce root-volume
    // boundaries for the desktop walk without assuming how /tmp is mounted.
    let mounts = mountpoints();
    let m = fs::symlink_metadata(root).ok()?;
    if !m.is_dir() {
        return None;
    }
    scan(root, m.dev(), &mounts, cancelled)
}

fn scan(
    root: &Path,
    dev: u64,
    mounts: &HashSet<PathBuf>,
    cancelled: impl Fn() -> bool,
) -> Option<Vec<(PathBuf, u64)>> {
    let mut top = Vec::new();
    for entry in fs::read_dir(root).ok()?.flatten() {
        if cancelled() {
            return None;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir() || meta.dev() != dev || mounts.contains(&path) {
            continue;
        }
        let Some(size) = directory_size(&path, dev, mounts, &cancelled, 32_768) else {
            if cancelled() {
                return None;
            }
            continue;
        };
        top.push((path, size));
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
    fn cached_children_cannot_cross_a_new_mount_or_link() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let a = root.join("a");
        fs::create_dir_all(a.join("b")).unwrap();
        std::os::unix::fs::symlink(&a, root.join("alias")).unwrap();
        let mounts = HashSet::from([a.clone()]);
        assert!(checked_device(&a.join("b"), &mounts).is_none());
        assert!(checked_device(&root.join("alias/b"), &HashSet::new()).is_none());
        assert!(checked_device(Path::new("relative"), &HashSet::new()).is_none());
        assert!(checked_device(Path::new("/../"), &HashSet::new()).is_none());
        assert!(browsable(Path::new("/")));
        assert_eq!(children(&a, || false).unwrap()[0].0, a.join("b"));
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
