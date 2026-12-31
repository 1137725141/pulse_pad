use super::{local_error, lock_running, tr, Installer, Result, VERSION};
use std::{fs, io, os::fd::AsRawFd, path::Path, process::Command};

fn installed(version: &str) -> bool {
    Command::new("/usr/bin/dpkg-query")
        .args(["-W", "-f=${Status} ${Architecture} ${Version}", "pulsepad"])
        .output()
        .is_ok_and(|out| {
            out.status.success()
                && out.stdout == format!("install ok installed amd64 {version}").as_bytes()
        })
}

pub(super) fn install(
    pkg: Installer,
    file: &fs::File,
    exe: &Path,
    running: &fs::Metadata,
    status: &dyn Fn(&str),
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    // Keep the verified inode open through the native authorization dialog.
    // dpkg reopens this descriptor, never a replaceable download pathname.
    let source = format!("/proc/{}/fd/{}", std::process::id(), file.as_raw_fd());
    let fields = Command::new("/usr/bin/dpkg-deb")
        .args(["--field", &source, "Package", "Version", "Architecture"])
        .output()
        .map_err(local_error)?;
    let expected = [
        "Package: pulsepad",
        "Architecture: amd64",
        &format!("Version: {}", pkg.version),
    ];
    let info = String::from_utf8_lossy(&fields.stdout);
    if !fields.status.success()
        || info.lines().count() != 3
        || !expected
            .iter()
            .all(|field| info.lines().any(|s| s == *field))
    {
        return Err("update.invalid".into());
    }
    let manual = || -> Result<()> {
        // The system installer may return immediately after handing off to D-Bus.
        // Preserve this one verified download in its private temporary folder.
        if Command::new("/usr/bin/xdg-open")
            .arg(&pkg.path)
            .status()
            .is_ok_and(|s| s.success())
        {
            let _ = pkg._dir.keep();
        }
        Err("update.manual_hint".into())
    };
    if exe != Path::new("/usr/bin/pulse_pad")
        || !installed(VERSION)
        || !Path::new("/usr/bin/pkexec").exists()
    {
        return manual();
    }
    let _lock = lock_running(Path::new("/usr/share/doc/pulsepad"), exe, running)?;
    status(tr("update.authorize"));
    let result = Command::new("/usr/bin/pkexec")
        .args(["/usr/bin/dpkg", "--refuse-downgrade", "--install", &source])
        .current_dir("/")
        .stdin(std::process::Stdio::null())
        .status();
    let Ok(result) = result else { return manual() };
    if result.code() == Some(126) {
        return Err("update.cancelled".into());
    }
    if result.code() == Some(127) {
        return manual();
    }
    if !result.success() || !installed(&pkg.version) {
        return Err("update.failure".into());
    }
    launch(exe).map_err(local_error)
}
