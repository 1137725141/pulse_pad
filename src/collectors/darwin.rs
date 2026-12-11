// Darwin algorithms kept independent of FFI so Ubuntu also exercises them.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub(super) fn app_name(exe: &Path) -> String {
    let name = exe
        .iter()
        .filter_map(|c| c.to_str())
        .find_map(|c| c.strip_suffix(".app"))
        .or_else(|| exe.file_name()?.to_str())
        .unwrap_or("?");
    super::known_app(name)
        .map(str::to_owned)
        .unwrap_or_else(|| process_name(name))
}

pub(super) fn process_name(name: &str) -> String {
    let label = match name {
        "com.apple.WebKit.WebContent" => "WebKit Web Content",
        "com.apple.WebKit.Networking" => "WebKit Networking",
        "com.apple.WebKit.GPU" => "WebKit GPU",
        _ => {
            // Keep the vendor on third-party helpers: two unrelated bundles
            // can both ship a process named Updater.
            name.strip_prefix("com.apple.")
                .or_else(|| {
                    let (prefix, qualified) = name.split_once('.')?;
                    let (vendor, service) = qualified.split_once('.')?;
                    (matches!(prefix, "com" | "org" | "net" | "io")
                        && !vendor.is_empty()
                        && !service.is_empty())
                    .then_some(qualified)
                })
                .filter(|label| !label.is_empty())
                .unwrap_or(name)
        }
    };
    label.replace(char::is_control, " ")
}

pub(crate) fn excluded_mounts() -> HashSet<PathBuf> {
    // /System/Volumes/Data exposes a second view of the firmlink namespace.
    [
        "/System/Volumes",
        "/Volumes",
        "/dev",
        "/home",
        "/net",
        "/Network",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect()
}

pub(super) fn cpu_load(previous: &[[u32; 4]], current: &[[u32; 4]]) -> (Option<f64>, Option<f64>) {
    if previous.len() != current.len() {
        return (None, None);
    }
    let (mut busy, mut total, mut peak) = (0u64, 0u64, None::<f64>);
    for (old, new) in previous.iter().zip(current) {
        let delta: [u64; 4] = std::array::from_fn(|i| new[i].wrapping_sub(old[i]) as u64);
        let ticks = delta.iter().sum::<u64>();
        if ticks > 0 {
            let active = ticks - delta[2]; // CPU_STATE_IDLE
            busy += active;
            total += ticks;
            peak = Some(peak.unwrap_or(0.).max(100. * active as f64 / ticks as f64));
        }
    }
    ((total > 0).then(|| 100. * busy as f64 / total as f64), peak)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outer_app_owns_nested_helpers() {
        let path = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper";
        assert_eq!(app_name(Path::new(path)), "Chrome");
        assert_eq!(
            app_name(Path::new(
                "/Applications/Visual Studio Code.app/Contents/MacOS/Electron"
            )),
            "VS Code"
        );
        assert_eq!(app_name(Path::new("/usr/sbin/worker")), "worker");
        assert_eq!(super::super::group_label("Chrome", 18), "Chrome (18)");
    }
    #[test]
    fn native_names_keep_their_case_and_webkit_services_are_readable() {
        for (binary, label) in [
            ("loginwindow", "loginwindow"),
            ("networkserviceproxy", "networkserviceproxy"),
            ("suggestd", "suggestd"),
            ("WindowServer", "WindowServer"),
            ("org.example.SyncAgent", "example.SyncAgent"),
            ("io.example.Updater", "example.Updater"),
            ("helper.debug", "helper.debug"),
            ("com.apple.WebKit.WebContent", "WebKit Web Content"),
            ("com.apple.Safari.SafeBrowsing", "Safari.SafeBrowsing"),
        ] {
            assert_eq!(process_name(binary), label);
            assert_eq!(app_name(Path::new(binary)), label);
        }
    }
    #[test]
    fn apfs_walk_prunes_duplicate_and_external_namespaces() {
        let mounts = excluded_mounts();
        for p in ["/System/Volumes/Data/Users", "/Volumes/USB", "/dev/fd"] {
            assert!(Path::new(p).ancestors().any(|a| mounts.contains(a)));
        }
        assert!(!Path::new("/System/Library")
            .ancestors()
            .any(|a| mounts.contains(a)));
    }
    #[test]
    fn weighted_cpu_delta_wrap_and_hotplug() {
        let old = [[u32::MAX, 0, 4, 0], [1, 0, 0, 0]];
        let new = [[0, 0, 5, 0], [3, 0, 0, 0]];
        assert_eq!(cpu_load(&old, &new), (Some(75.), Some(100.)));
        assert_eq!(cpu_load(&[], &new), (None, None));
        assert_eq!(cpu_load(&new, &new), (None, None));
    }
}
