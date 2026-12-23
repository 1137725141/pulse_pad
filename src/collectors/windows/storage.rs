//! Top directories by logical file size. Never traverse junctions or cloud placeholders.
pub use super::capacity::Capacity;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Storage::FileSystem::*, System::SystemInformation::GetSystemWindowsDirectoryW,
};

pub fn root() -> PathBuf {
    static DRIVE: OnceLock<PathBuf> = OnceLock::new();
    DRIVE
        .get_or_init(|| {
            let mut path = [0; 260];
            let len = unsafe { GetSystemWindowsDirectoryW(path.as_mut_ptr(), path.len() as u32) };
            if len >= 3 && path[1] == b':' as u16 && path[2] == b'\\' as u16 {
                PathBuf::from(String::from_utf16_lossy(&path[..3]))
            } else {
                PathBuf::new()
            }
        })
        .clone()
}

pub fn capacity() -> Option<Capacity> {
    let drive = root();
    if !drive.is_absolute() {
        return None;
    }
    let name = crate::platform::wide(&drive);
    let (mut free, mut total, mut available) = (0, 0, 0);
    if unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut available, &mut total, &mut free) } == 0
        || total == 0
    {
        return None;
    }
    let free_percent = 100. * (available.min(total) as f64) / total as f64;
    Some(Capacity {
        available: available as f64,
        free_percent,
        used_percent: 100. - free_percent,
    })
}

fn ordinary(m: &fs::Metadata) -> bool {
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}
fn valid(base: &Path, path: &Path) -> bool {
    if !base.is_absolute() {
        return false;
    }
    let Ok(rest) = path.strip_prefix(base) else {
        return false;
    };
    let mut parent = base.to_owned();
    for part in rest.components() {
        let Component::Normal(name) = part else {
            return false;
        };
        parent.push(name);
        if !fs::symlink_metadata(&parent).is_ok_and(|m| ordinary(&m) && m.is_dir()) {
            return false;
        }
    }
    true
}
pub fn browsable(path: &Path) -> bool {
    valid(&root(), path)
}
fn size(path: &Path, stop: &impl Fn() -> bool) -> Option<u64> {
    let mut stack = vec![fs::read_dir(path).ok()?];
    let mut total = 0u64;
    while let Some(it) = stack.last_mut() {
        if stop() {
            return None;
        }
        let Some(next) = it.next() else {
            stack.pop();
            continue;
        };
        let Ok(entry) = next else {
            continue;
        };
        let Ok(m) = entry.metadata() else {
            continue;
        };
        if !ordinary(&m) {
            continue;
        }
        if m.is_dir() {
            if let Ok(dir) = fs::read_dir(entry.path()) {
                stack.push(dir);
            }
        } else {
            total = total.saturating_add(m.len());
        }
    }
    Some(total)
}
fn scan(path: &Path, stop: impl Fn() -> bool) -> Option<Vec<(PathBuf, u64)>> {
    let mut rows = Vec::new();
    for entry in fs::read_dir(path).ok()?.flatten() {
        if stop() {
            return None;
        }
        if !entry.metadata().is_ok_and(|m| m.is_dir() && ordinary(&m)) {
            continue;
        }
        let child = entry.path();
        if let Some(bytes) = size(&child, &stop) {
            rows.push((child, bytes));
            rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            rows.truncate(5);
        }
    }
    (!stop()).then_some(rows)
}
pub fn desktop_children(path: &Path, stop: impl Fn() -> bool) -> Option<Vec<(PathBuf, u64)>> {
    if !browsable(path) {
        return None;
    }
    scan(path, stop)
}
pub fn largest(path: &Path, stop: impl Fn() -> bool) -> Option<Vec<(String, u64)>> {
    Some(
        desktop_children(path, stop)?
            .into_iter()
            .map(|(p, n)| (p.to_string_lossy().into_owned(), n))
            .collect(),
    )
}
#[test]
fn directory_top_five_and_parent_boundary() {
    let t = tempfile::tempdir().unwrap();
    for n in 1..9 {
        let child = t.path().join(n.to_string());
        fs::create_dir(&child).unwrap();
        fs::write(child.join("file"), vec![0; n]).unwrap();
        assert!(valid(t.path(), &child));
    }
    assert!(!valid(t.path(), &t.path().join("..")));
    assert!(scan(t.path(), || true).is_none());
    assert_eq!(
        scan(t.path(), || false)
            .unwrap()
            .iter()
            .map(|r| r.1)
            .collect::<Vec<_>>(),
        [8, 7, 6, 5, 4]
    );
}
