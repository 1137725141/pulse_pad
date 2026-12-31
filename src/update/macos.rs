use super::Status;
use super::{has_pulsepad_signing_id, local_error, lock_running, Result};
use std::{ffi::CString, fs, io, os::unix::ffi::OsStrExt, path::Path, process::Command};
use tempfile::TempDir;

// The Mach-O signature seals Info.plist and CodeResources. Swap both bundles
// together so Finder always sees the executable and metadata from one release.
pub(super) fn app_root(exe: &Path) -> Option<&Path> {
    let app = exe.ancestors().nth(3)?;
    (app.extension()? == "app"
        && exe.strip_prefix(app).ok()? == Path::new("Contents/MacOS/pulse_pad"))
    .then_some(app)
}

pub struct Bundle(TempDir);

impl Bundle {
    pub(super) fn prepare(app: &Path, archive: &Path, version: &str) -> Result<Self> {
        let parent = app.parent().ok_or("update.app_folder")?;
        let tmp = tempfile::tempdir_in(parent).map_err(|_| "update.manual_hint")?;
        let staged = tmp.path().join("PulsePad.app");
        let mount = tmp.path().join("volume");
        fs::create_dir(&mount).map_err(local_error)?;
        let attached = Command::new("/usr/bin/hdiutil")
            .args([
                "attach",
                "-readonly",
                "-nobrowse",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(&mount)
            .arg(archive)
            .status()
            .map_err(local_error)?;
        if !attached.success() {
            return Err("update.invalid".into());
        }
        let copied = Command::new("/usr/bin/ditto")
            .arg(mount.join("PulsePad.app"))
            .arg(&staged)
            .status();
        let detached = Command::new("/usr/bin/hdiutil")
            .arg("detach")
            .arg(&mount)
            .status();
        if !detached.is_ok_and(|s| s.success()) {
            // Never recursively delete an active mount.
            let _ = tmp.keep();
            return Err("update.busy".into());
        }
        if !copied.map_err(local_error)?.success() {
            return Err("update.manual_hint".into());
        }
        for (field, expected) in [
            ("CFBundleIdentifier", "com.pulsepad.app"),
            ("CFBundleShortVersionString", version),
            ("CFBundleExecutable", "pulse_pad"),
        ] {
            let value = Command::new("/usr/bin/plutil")
                .args(["-extract", field, "raw", "-o", "-"])
                .arg(staged.join("Contents/Info.plist"))
                .output()
                .map_err(local_error)?;
            if !value.status.success() || String::from_utf8_lossy(&value.stdout).trim() != expected
            {
                return Err(Status::Field("update.member", "member", field.to_string()));
            }
        }
        let binary = staged.join("Contents/MacOS/pulse_pad");
        let arch = Command::new("/usr/bin/file")
            .arg("-b")
            .arg(binary)
            .output()
            .map_err(local_error)?;
        if !arch.status.success() || !String::from_utf8_lossy(&arch.stdout).contains("arm64") {
            return Err("update.platform".into());
        }
        let ok = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict", "--verbose=2"])
            .arg(&staged)
            .status()
            .map_err(local_error)?
            .success();
        if !ok {
            return Err("update.signature_mismatch".into());
        }
        let details = Command::new("/usr/bin/codesign")
            .arg("-dv")
            .arg(&staged)
            .output()
            .map_err(local_error)?;
        if !details.status.success() || !has_pulsepad_signing_id(&details.stderr) {
            return Err("update.signature_id".into());
        }
        Ok(Self(tmp))
    }

    pub(super) fn install(
        self,
        exe: &Path,
        running: &fs::Metadata,
        launch: impl FnOnce(&Path) -> io::Result<()>,
    ) -> Result<()> {
        let app = app_root(exe).ok_or("update.bundle")?;
        let _lock = lock_running(app, exe, running)?;
        let lock = fs::File::open(app.parent().ok_or("update.app_folder")?).map_err(local_error)?;
        let previous = self.0.path().join("PulsePad.app");
        let swap = |a: &Path, b: &Path| -> io::Result<()> {
            let a = CString::new(a.as_os_str().as_bytes())?;
            let b = CString::new(b.as_os_str().as_bytes())?;
            if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        };
        let live = app;
        swap(&previous, live).map_err(local_error)?;
        if let Err(e) = crate::config::sync_directory(&lock).and_then(|_| launch(exe)) {
            if let Err(err) = swap(&previous, live) {
                return Err(Status::Rollback(
                    err.to_string(),
                    self.0.keep().display().to_string(),
                ));
            }
            return Err(Status::Field("update.restored", "error", e.to_string()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    // CI runs this after generating the signed artifacts. No network or real
    // Applications/LaunchAgents directory is used.
    #[test]
    #[ignore = "requires scripts/package_macos_app.sh outputs"]
    fn packaged_upgrade_preserves_signature_and_rolls_back() {
        let assets = std::path::PathBuf::from(std::env::var_os("PULSE_PAD_PACKAGE_TEST").unwrap());
        let archive = assets.join("PulsePad-macos-arm64.dmg");
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("Renamed PulsePad.app");
        let exe = app.join("Contents/MacOS/pulse_pad");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"previous").unwrap();
        let previous = fs::metadata(&exe).unwrap();
        let prepare = || Bundle::prepare(&app, &archive, super::super::VERSION).unwrap();
        assert!(Bundle::prepare(&app, &archive, "0.0.0").is_err());
        assert!(prepare()
            .install(&exe, &previous, |_| Err(io::Error::other("launch refused")))
            .is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"previous");
        prepare()
            .install(&exe, &previous, |path| {
                assert_ne!(fs::metadata(path)?.ino(), previous.ino());
                assert!(Command::new("/usr/bin/codesign")
                    .args(["--verify", "--deep", "--strict", "--verbose=2"])
                    .arg(&app)
                    .status()?
                    .success());
                let data = tmp.path().join("isolated-data");
                fs::create_dir(&data)?;
                fs::write(data.join("config.toml"), "auto_check_updates = false\n")?;
                fs::write(data.join("memos.json"), r#"{"scratch":"signed launch"}"#)?;
                let mut child = Command::new(path)
                    .env("PULSE_PAD_CONFIG_DIR", &data)
                    .spawn()?;
                // The GUI must still be alive after native initialization.
                std::thread::sleep(std::time::Duration::from_secs(2));
                if let Some(status) = child.try_wait()? {
                    return Err(io::Error::other(format!(
                        "signed app exited early: {status}"
                    )));
                }
                unsafe {
                    libc::kill(child.id() as i32, libc::SIGTERM);
                }
                for _ in 0..100 {
                    if let Some(status) = child.try_wait()? {
                        assert!(status.success());
                        assert!(fs::read_to_string(data.join("memos.json"))?.contains("notes"));
                        return Ok(());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                child.kill()?;
                child.wait()?;
                Err(io::Error::other("signed app did not close"))
            })
            .unwrap();
        assert!(prepare()
            .install(&exe, &previous, |_| panic!("stale image"))
            .is_err());
    }
}
