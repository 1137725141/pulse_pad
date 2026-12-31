//! A running PE image cannot be overwritten. Move it aside without replacing
//! any existing file, install the verified sibling, then perform window preflight.
use super::Status;
use super::{local_error, Result};
use crate::platform::{file_id, wide};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
pub type Image = u64;
pub fn identity(path: &Path) -> io::Result<Image> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other(super::tr("update.replaced")));
    }
    file_id(&fs::File::open(path)?)
}
fn previous(exe: &Path, id: Image) -> PathBuf {
    exe.with_extension(format!("previous-{id:016x}"))
}
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    if unsafe {
        MoveFileExW(
            wide(from).as_ptr(),
            wide(to).as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn registered(exe: &Path, version: &str) -> bool {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let key = wide(Path::new(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\com.pulsepad.app_is1",
    ));
    let value = |field: &str| {
        let mut buf = vec![0u16; 32768];
        let mut len = (buf.len() * 2) as u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                wide(Path::new(field)).as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if result != 0 || len < 2 {
            return None;
        }
        Some(std::ffi::OsString::from_wide(&buf[..len as usize / 2 - 1]))
    };
    value("DisplayVersion").is_some_and(|v| v == version)
        && value("InstallLocation")
            .is_some_and(|dir| PathBuf::from(dir).join("PulsePad.exe") == exe)
}

pub(super) fn install(
    pkg: &super::Installer,
    exe: &Path,
    running: &Image,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    if !registered(exe, super::VERSION) || identity(exe).map_err(local_error)? != *running {
        return Err("update.manual_hint".into());
    }
    let dir = exe.parent().ok_or("update.location")?;
    let old = previous(exe, *running);
    move_new(exe, &old).map_err(local_error)?;
    let install = || -> io::Result<()> {
        let result = std::process::Command::new(&pkg.path)
            .current_dir(dir)
            .args([
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/SP-",
                "/NOCLOSEAPPLICATIONS",
                "/NORESTARTAPPLICATIONS",
            ])
            .arg(format!("/DIR={}", dir.display()))
            .status()?;
        if !result.success() || !registered(exe, &pkg.version) || identity(exe)? == *running {
            return Err(io::Error::other(super::tr("update.failure")));
        }
        launch(exe)
    };
    if let Err(error) = install() {
        let restore = || -> io::Result<()> {
            if identity(&old)? != *running {
                return Err(io::Error::other(super::tr("update.replaced")));
            }
            if exe.try_exists()? && registered(exe, &pkg.version) {
                move_new(
                    exe,
                    &exe.with_extension(format!("failed-{:016x}", identity(exe)?)),
                )?;
            }
            move_new(&old, exe)
        };
        if let Err(e) = restore() {
            return Err(Status::Rollback(e.to_string(), old.display().to_string()));
        }
        return Err(Status::Field("update.restored", "error", error.to_string()));
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn replace(
    staged: tempfile::NamedTempFile,
    exe: &Path,
    running: &Image,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    if identity(exe).map_err(local_error)? != *running {
        return Err("update.replaced".into());
    }
    let old = previous(exe, *running);
    let candidate = staged.into_temp_path();
    move_new(exe, &old).map_err(local_error)?;
    let mut installed = false;
    let install = || -> io::Result<()> {
        if identity(&old)? != *running {
            return Err(io::Error::other(super::tr("update.replaced")));
        }
        move_new(&candidate, exe)?;
        installed = true;
        launch(exe)
    };
    if let Err(error) = install() {
        // Only undo a move we completed. Never overwrite an unexpected file.
        let undo = if !installed {
            Ok(())
        } else {
            move_new(exe, &candidate)
        };
        if let Err(e) = undo.and_then(|_| move_new(&old, exe)) {
            return Err(Status::Rollback(e.to_string(), old.display().to_string()));
        }
        return Err(Status::Field("update.restored", "error", error.to_string()));
    }
    // In production the old executable is still mapped until the old
    // process exits. The new instance retries removal after lock handoff.
    let _ = fs::remove_file(old);
    Ok(())
}
pub fn cleanup_previous() {
    let id = std::env::var("PULSE_PAD_OLD_ID")
        .ok()
        .and_then(|v| v.parse::<Image>().ok());
    std::env::remove_var("PULSE_PAD_OLD_ID");
    if let (Some(id), Ok(exe)) = (id, std::env::current_exe()) {
        let path = previous(&exe, id);
        let _ = std::thread::Builder::new()
            .name("pulse-cleanup".into())
            .spawn(move || {
                for _ in 0..40 {
                    if identity(&path).ok() != Some(id) || fs::remove_file(&path).is_ok() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            });
    }
}

#[test]
#[ignore = "requires the packaged x64 Windows application"]
fn packaged_windows_upgrade_and_rollback() {
    use super::{preflight, stage};
    use sha2::{Digest, Sha256};
    let payload = fs::read(std::env::var_os("PULSE_PAD_PACKAGE_TEST").unwrap()).unwrap();
    let name = "pulse_pad-windows-x86_64.exe";
    let sums = format!("{:x}  {name}", Sha256::digest(&payload));
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("PulsePad Test.exe");
    fs::write(&exe, b"previous").unwrap();
    let running = identity(&exe).unwrap();
    assert!(stage(tmp.path(), &sums, name, b"incomplete".as_slice()).is_err());
    let bad = b"invalid application";
    let hash = format!("{:x}  {name}", Sha256::digest(bad));
    let file = stage(tmp.path(), &hash, name, bad.as_slice()).unwrap();
    assert!(replace(file, &exe, &running, preflight).is_err());
    assert_eq!(identity(&exe).unwrap(), running);
    assert_eq!(fs::read(&exe).unwrap(), b"previous");
    let file = stage(tmp.path(), &sums, name, payload.as_slice()).unwrap();
    replace(file, &exe, &running, preflight).unwrap();
    assert_eq!(fs::read(&exe).unwrap(), payload);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}
