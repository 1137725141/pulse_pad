use super::Status;
use super::{has_pulsepad_signing_id, local_error, lock_running, Result};
use std::{
    ffi::CString,
    fs,
    io::{self, Read},
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::{NamedTempFile, TempDir};

// The Mach-O signature seals Info.plist and CodeResources. Switch Contents
// together so Finder always sees the executable and metadata from one release.
pub(super) fn app_root(exe: &Path) -> Option<&Path> {
    let app = exe.ancestors().nth(3)?;
    (app.extension()? == "app"
        && exe.strip_prefix(app).ok()? == Path::new("Contents/MacOS/pulse_pad"))
    .then_some(app)
}

pub struct Bundle(TempDir);

impl Bundle {
    pub(super) fn prepare(app: &Path, binary: NamedTempFile, archive: &Path) -> Result<Self> {
        let tmp =
            tempfile::tempdir_in(app.parent().ok_or("update.app_folder")?).map_err(local_error)?;
        let staged = tmp.path().join("PulsePad.app");
        let contents = staged.join("Contents");
        for dir in ["MacOS", "Resources", "_CodeSignature"] {
            fs::create_dir_all(contents.join(dir)).map_err(local_error)?;
        }
        binary
            .persist(contents.join("MacOS/pulse_pad"))
            .map_err(|e| local_error(e.error))?;
        // Read only known regular-file contents from the verified archive.
        // No archive-controlled path, link, mode or ownership is installed.
        for member in [
            "Info.plist",
            "Resources/AppIcon.icns",
            "_CodeSignature/CodeResources",
        ] {
            let mut child = Command::new("/usr/bin/tar")
                .arg("-xOf")
                .arg(archive)
                .arg(format!("PulsePad.app/Contents/{member}"))
                .stdout(Stdio::piped())
                .spawn()
                .map_err(local_error)?;
            let mut out = child.stdout.take().unwrap().take(8 * 1024 * 1024 + 1);
            let copied = fs::File::create(contents.join(member)).and_then(|mut f| {
                let n = io::copy(&mut out, &mut f)?;
                f.sync_all()?;
                Ok(n)
            });
            drop(out);
            let ok = child.wait().map_err(local_error)?.success();
            if !ok || !(1..=8 * 1024 * 1024).contains(&copied.map_err(local_error)?) {
                return Err(Status::Field("update.member", "member", member.to_string()));
            }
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
        let lock = lock_running(app, exe, running)?;
        let previous = self.0.path().join("PulsePad.app/Contents");
        let swap = |a: &Path, b: &Path| -> io::Result<()> {
            let a = CString::new(a.as_os_str().as_bytes())?;
            let b = CString::new(b.as_os_str().as_bytes())?;
            if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        };
        let live = app.join("Contents");
        swap(&previous, &live).map_err(local_error)?;
        if let Err(e) = crate::config::sync_directory(&lock).and_then(|_| launch(exe)) {
            if let Err(err) = swap(&previous, &live) {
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
        let archive = assets.join("PulsePad-macos-arm64.tar.gz");
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("Renamed PulsePad.app");
        let exe = app.join("Contents/MacOS/pulse_pad");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"previous").unwrap();
        let previous = fs::metadata(&exe).unwrap();
        let signed = assets.join("pulse_pad-macos-arm64");
        let prepare = || {
            let file = NamedTempFile::new_in(exe.parent().unwrap()).unwrap();
            fs::copy(&signed, file.path()).unwrap();
            use std::os::unix::fs::PermissionsExt;
            file.as_file()
                .set_permissions(fs::Permissions::from_mode(0o755))
                .unwrap();
            Bundle::prepare(&app, file, &archive).unwrap()
        };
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
