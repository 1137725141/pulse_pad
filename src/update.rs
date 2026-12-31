use crate::i18n::tr;
use crate::repository::slug;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
#[cfg(any(unix, test))]
use std::fs;
use std::fs::File;
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(all(unix, test))]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use tempfile::NamedTempFile;

#[cfg(unix)]
pub type Image = fs::Metadata;
#[cfg(unix)]
pub fn identity(path: &Path) -> io::Result<Image> {
    fs::metadata(path)
}
#[cfg(windows)]
mod windows;
#[cfg(all(windows, test))]
use windows::replace;
#[cfg(windows)]
pub use windows::{cleanup_previous, identity, Image};

#[cfg(target_os = "linux")]
mod linux;
mod manifest;
pub const MANUAL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const BINARY_LIMIT: u64 = 96 * 1024 * 1024;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(any(target_os = "macos", test))]
fn has_pulsepad_signing_id(details: &[u8]) -> bool {
    String::from_utf8_lossy(details)
        .lines()
        .filter_map(|line| line.strip_prefix("Identifier="))
        .eq(["com.pulsepad.app"])
}

#[derive(Clone, Debug, PartialEq)]
pub struct Available {
    pub tag: String,
    pub asset: &'static str,
}

pub struct Installer {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    digest: [u8; 32],
    version: String,
}

pub enum Staged {
    Installer(Installer),
    #[cfg(test)]
    Binary(NamedTempFile),
}

type Result<T> = std::result::Result<T, Status>;

// Carry data across the worker boundary. Formatting at the UI avoids mixed
// languages when the user changes preferences during a download.
#[derive(Clone, Debug)]
pub enum Status {
    Label(&'static str),
    Field(&'static str, &'static str, String),
    Http(u16),
    #[cfg(any(test, windows, target_os = "macos"))]
    Rollback(String, String),
    Download(&'static str),
    Transfer {
        asset: &'static str,
        total: u64,
        percent: Option<u64>,
    },
    Hash(&'static str),
}

impl From<&'static str> for Status {
    fn from(key: &'static str) -> Self {
        Self::Label(key)
    }
}

impl Status {
    pub fn text(&self) -> String {
        match self {
            Self::Label(key) => tr(key).into(),
            Self::Field(key, field, value) => {
                crate::i18n::format_message(tr(key), &[(field, value)])
            }
            #[cfg(any(test, windows, target_os = "macos"))]
            Self::Rollback(error, path) => msg!("update.rollback", error = error, path = path),
            Self::Http(code) => format!("GitHub HTTP {code}"),
            Self::Download(asset) => msg!("update.downloading", asset = tr(asset)),
            Self::Hash(asset) => msg!("update.hashing", asset = tr(asset)),
            Self::Transfer {
                asset,
                total,
                percent,
            } => {
                let percent = percent.map(|n| format!("  {n}%")).unwrap_or_default();
                msg!(
                    "update.progress",
                    asset = tr(asset),
                    percent = percent,
                    size = format_args!("{:.1}", *total as f64 / 1048576.)
                )
            }
        }
    }
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

fn newer(tag: &str, current: &str) -> Result<bool> {
    let parse = |s: &str| {
        Version::parse(s.strip_prefix('v').unwrap_or(s)).map_err(|_| "update.invalid_version")
    };
    Ok(parse(tag)?.cmp_precedence(&parse(current)?).is_gt())
}

fn agent() -> ureq::Agent {
    let read = Some(Duration::from_secs(30));
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .proxy(ureq::Proxy::try_from_env())
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_resolve(Some(Duration::from_secs(8)))
        .timeout_recv_response(read)
        .timeout_recv_body(read)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into()
}

fn get(agent: &ureq::Agent, url: &str) -> Result<ureq::Body> {
    let mut target = url.to_owned();
    for _ in 0..4 {
        let reply = agent
            .get(&target)
            .header(
                "User-Agent",
                concat!("PulsePad/", env!("CARGO_PKG_VERSION")),
            )
            .call()
            .map_err(|e| match e {
                ureq::Error::StatusCode(n) => Status::Http(n),
                ureq::Error::Timeout(_) => "update.timeout".into(),
                _ => "update.connection".into(),
            })?;
        if reply.status().is_redirection() {
            let next = reply
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or("update.invalid")?;
            let uri = next
                .parse::<ureq::http::Uri>()
                .map_err(|_| "update.invalid")?;
            if uri.scheme_str() != Some("https")
                || !matches!(
                    uri.authority().map(|a| a.as_str()),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                return Err("update.invalid".into());
            }
            target = next.to_owned();
            continue;
        }
        if reply.status().as_u16() != 200 {
            return Err(Status::Http(reply.status().as_u16()));
        }
        return Ok(reply.into_body());
    }
    Err("update.invalid".into())
}

pub fn check(repo: &str) -> Result<Option<Available>> {
    let repo = slug(repo).ok_or("update.repo")?;
    let mut body = get(
        &agent(),
        &format!("https://api.github.com/repos/{repo}/releases/latest"),
    )?;
    let raw = body
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| "update.read")?;
    release_tag(&raw, VERSION, std::env::consts::OS, std::env::consts::ARCH)
}

fn release_tag(raw: &[u8], current: &str, os: &str, arch: &str) -> Result<Option<Available>> {
    let release: Release = serde_json::from_slice(raw).map_err(|_| "update.invalid")?;
    if !newer(&release.tag_name, current)? {
        return Ok(None);
    }
    if release
        .assets
        .iter()
        .filter(|a| a.name == "SHA256SUMS.txt")
        .count()
        != 1
    {
        return Err("update.list_unique".into());
    }
    let asset = manifest::asset(os, arch)?;
    let version = release
        .tag_name
        .strip_prefix('v')
        .ok_or("update.invalid_version")?;
    let version = Version::parse(version).map_err(|_| "update.invalid_version")?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err("update.invalid_version".into());
    }
    for name in [asset, "update.json", "update.json.sig"] {
        match release.assets.iter().filter(|a| a.name == name).count() {
            0 => return Err("update.missing".into()),
            1 => (),
            _ => return Err(Status::Field("update.duplicate", "asset", name.into())),
        }
    }
    Ok(Some(Available {
        tag: release.tag_name,
        asset,
    }))
}

fn expected_hash(sums: &str, wanted: &str) -> Result<[u8; 32]> {
    let mut found = None;
    for line in sums.lines().filter(|l| !l.is_empty()) {
        let (hex, name) = line.split_once(' ').ok_or("update.list_format")?;
        let name = name
            .strip_prefix(' ')
            .or_else(|| name.strip_prefix('*'))
            .ok_or("update.list_format")?;
        if name != wanted {
            continue;
        }
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) || found.is_some() {
            return Err("update.hash_duplicate".into());
        }
        let mut bytes = [0; 32];
        for (i, v) in bytes.iter_mut().enumerate() {
            *v =
                u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| "update.hash_format")?;
        }
        found = Some(bytes);
    }
    found.ok_or_else(|| Status::Field("update.hash_missing", "wanted", wanted.into()))
}

pub fn local_error(e: io::Error) -> Status {
    Status::Field("update.io_error", "error", e.to_string())
}

#[cfg(test)]
fn stage(dir: &Path, sums: &str, name: &str, binary: impl Read) -> Result<NamedTempFile> {
    receive(dir, sums, name, binary, None, &|_| {})
}

fn receive(
    dir: &Path,
    sums: &str,
    name: &str,
    mut binary: impl Read,
    length: Option<u64>,
    status: &dyn Fn(Status),
) -> Result<NamedTempFile> {
    if length.is_some_and(|n| n > BINARY_LIMIT) {
        return Err("update.large".into());
    }
    let asset = if name.ends_with(".dmg") {
        "update.resources"
    } else {
        "update.program"
    };
    let mut last = None;
    status(Status::Download(asset));
    let expected = expected_hash(sums, name)?;
    let mut file = tempfile::Builder::new()
        .prefix(".pulse_pad.update.")
        .tempfile_in(dir)
        .map_err(local_error)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    let mut total = 0;
    loop {
        let n = binary.read(&mut buffer).map_err(|_| "update.interrupted")?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > BINARY_LIMIT {
            return Err("update.large".into());
        }
        file.write_all(&buffer[..n]).map_err(local_error)?;
        hash.update(&buffer[..n]);
        let now = std::time::Instant::now();
        if last.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(250)) {
            last = Some(now);
            let percent = length
                .filter(|&n| n > 0)
                .map(|n| (total * 100 / n).min(100));
            status(Status::Transfer {
                asset,
                total,
                percent,
            });
        }
    }
    if length.is_some_and(|n| n != total) {
        return Err("update.incomplete".into());
    }
    status(Status::Hash(asset));
    if total == 0 || hash.finalize()[..] != expected {
        return Err("update.mismatch".into());
    }
    #[cfg(all(unix, test))]
    if name == "pulse_pad" {
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))
            .map_err(local_error)?;
    }
    file.as_file().sync_all().map_err(local_error)?;
    Ok(file)
}

struct Cancelable<'a, R>(&'a mut R, &'a std::sync::atomic::AtomicBool);

impl<R: Read> Read for Cancelable<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.1.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(0);
        }
        self.0.read(buffer)
    }
}

pub fn download(
    repo: &str,
    release: &Available,
    cancel: &std::sync::atomic::AtomicBool,
    status: &dyn Fn(Status),
) -> Result<Staged> {
    let repo = slug(repo).ok_or("update.repository")?;
    if !newer(&release.tag, VERSION)? {
        return Err("update.changed".into());
    }
    let url = format!(
        "https://github.com/{repo}/releases/download/{}",
        release.tag
    );
    let agent = agent();
    status("update.get_list".into());
    let sums = get(&agent, &format!("{url}/SHA256SUMS.txt"))?
        .with_config()
        .limit(65536)
        .read_to_string()
        .map_err(|_| "update.bad_list")?;

    status("update.verify".into());
    let metadata = |name: &str| -> Result<Vec<u8>> {
        get(&agent, &format!("{url}/{name}"))?
            .with_config()
            .limit(65536)
            .read_to_vec()
            .map_err(|_| "update.read".into())
    };
    let raw = metadata("update.json")?;
    let signature = metadata("update.json.sig")?;
    let key = expected_hash(
        &format!("{}  public", include_str!("update/public-key.hex").trim()),
        "public",
    )?;
    let (size, digest) = manifest::verify(&raw, &signature, &key, &url, &release.tag, &sums)?;
    if release.asset != manifest::asset(std::env::consts::OS, std::env::consts::ARCH)? {
        return Err("update.platform".into());
    }
    let dir = tempfile::Builder::new()
        .prefix("pulsepad-")
        .tempdir()
        .map_err(local_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).map_err(local_error)?;
    }
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("update.cancelled".into());
    }
    let mut body = get(&agent, &format!("{url}/{}", release.asset))?;
    let mut reader = body.as_reader();
    let stream = Cancelable(&mut reader, cancel);
    let tmp = receive(dir.path(), &sums, release.asset, stream, Some(size), status)?;
    let path = dir.path().join(release.asset);
    tmp.persist_noclobber(&path)
        .map_err(|e| local_error(e.error))?;
    Ok(Staged::Installer(Installer {
        _dir: dir,
        path,
        digest,
        version: release.tag[1..].into(),
    }))
}

pub fn replace_and_restart(
    staged: Staged,
    exe: &Path,
    running: &Image,
    status: &dyn Fn(&str),
) -> Result<()> {
    let launch = |path: &Path| {
        let mut command = Command::new(path);
        #[cfg(windows)]
        command.env("PULSE_PAD_OLD_ID", running.to_string());
        command.env("PULSE_PAD_UPDATED_FROM", VERSION);
        command.env("PULSE_PAD_RESTART_FROM", std::process::id().to_string());
        // Desktop launchers may leave the process in a deleted working directory.
        if let Some(dir) = path.parent() {
            command.current_dir(dir);
        }
        status(tr("update.window"));
        preflight(path)?;
        status(tr("update.launch"));
        let mut child = command.spawn()?;
        // A restart waits on the old singleton lock. Detect an early loader or
        // startup failure while rollback is still possible.
        std::thread::sleep(Duration::from_millis(150));
        if let Some(status) = child.try_wait()? {
            return Err(io::Error::other(msg!("update.early", status = status)));
        }
        Ok(())
    };
    match staged {
        #[cfg(test)]
        Staged::Binary(file) => replace(file, exe, running, launch),
        Staged::Installer(pkg) => {
            if !newer(&pkg.version, VERSION)? {
                return Err("update.changed".into());
            }
            let mut options = File::options();
            options.read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
            }
            let mut file = options.open(&pkg.path).map_err(local_error)?;
            let mut hash = Sha256::new();
            io::copy(&mut file, &mut hash).map_err(local_error)?;
            if hash.finalize()[..] != pkg.digest {
                return Err("update.mismatch".into());
            }
            #[cfg(target_os = "linux")]
            {
                linux::install(pkg, &file, exe, running, status, launch)
            }
            #[cfg(windows)]
            {
                windows::install(&pkg, exe, running, launch)
            }
            #[cfg(target_os = "macos")]
            {
                macos::Bundle::prepare(
                    macos::app_root(exe).ok_or("update.bundle")?,
                    &pkg.path,
                    &pkg.version,
                )?
                .install(exe, running, launch)
            }
        }
    }
}

fn preflight(path: &Path) -> io::Result<()> {
    let mut child = Command::new(path)
        .arg("--update-check")
        .current_dir(
            path.parent()
                .ok_or_else(|| io::Error::other(tr("update.location")))?,
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(msg!(
                    "update.window_error",
                    status = status
                )))
            };
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                tr("update.start_timeout"),
            ));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[cfg(unix)]
fn lock_running(dir: &Path, exe: &Path, running: &fs::Metadata) -> Result<File> {
    let lock = File::open(dir).map_err(local_error)?;
    use std::os::fd::AsRawFd;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("update.busy".into());
    }
    let target = fs::symlink_metadata(exe).map_err(local_error)?;
    if (running.dev(), running.ino()) != (target.dev(), target.ino()) {
        return Err("update.replaced".into());
    }
    Ok(lock)
}

#[cfg(all(unix, test))]
fn replace(
    staged: NamedTempFile,
    exe: &Path,
    running: &Image,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    let dir = exe.parent().ok_or("update.location")?;
    let lock = lock_running(dir, exe, running)?;
    let backup = tempfile::tempdir_in(dir).map_err(local_error)?;
    let old = backup.path().join("previous");
    fs::hard_link(exe, &old).map_err(local_error)?;
    // Close the writable descriptor before exec (Linux ETXTBSY).
    let tmp = staged.into_temp_path();
    fs::rename(&tmp, exe).map_err(local_error)?;
    if let Err(err) = crate::config::sync_directory(&lock).and_then(|_| launch(exe)) {
        if let Err(rollback) = fs::rename(&old, exe) {
            return Err(Status::Rollback(
                rollback.to_string(),
                backup.keep().display().to_string(),
            ));
        }
        return Err(Status::Field("update.restored", "error", err.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_progress_handles_streams_early_eof_and_never_claims_success_early() {
        let tmp = tempfile::tempdir().unwrap();
        let payload = vec![42u8; 1024 * 1024];
        let sums = format!("{:x}  test-file", Sha256::digest(&payload));
        let steps = std::cell::RefCell::new(Vec::new());
        let show = |s: Status| steps.borrow_mut().push(s.text());
        for length in [None, Some(payload.len() as u64)] {
            steps.borrow_mut().clear();
            let f = receive(
                tmp.path(),
                &sums,
                "test-file",
                payload.as_slice(),
                length,
                &show,
            )
            .unwrap();
            let log = steps.borrow();
            assert!(log[0].starts_with("Downloading"));
            assert_eq!(log[1].contains('%'), length.is_some());
            assert!(log.last().unwrap().contains("SHA-256"));
            assert_eq!(f.as_file().metadata().unwrap().len(), payload.len() as u64);
        }
        assert!(receive(
            tmp.path(),
            &sums,
            "test-file",
            payload.as_slice(),
            Some(2000000),
            &show
        )
        .is_err());
        assert!(receive(
            tmp.path(),
            &sums,
            "test-file",
            payload.as_slice(),
            Some(BINARY_LIMIT + 1),
            &show
        )
        .is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn restart_preflight_checks_arguments_exit_status_and_loader_failure() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("candidate");
        fs::write(&exe, b"#!/bin/sh\n[ \"$1\" = --update-check ]\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        preflight(&exe).unwrap();
        fs::write(&exe, b"#!/bin/sh\nexit 7\n").unwrap();
        let err = preflight(&exe).unwrap_err().to_string();
        assert!(err.contains("failed to start") && err.contains('7'));
        fs::write(&exe, b"not an executable image").unwrap();
        assert!(preflight(&exe).is_err());
    }

    #[test]
    fn codesign_display_requires_one_exact_identifier() {
        let valid = b"Executable=/Applications/PulsePad.app/Contents/MacOS/pulse_pad\nIdentifier=com.pulsepad.app\nSignature=adhoc\n";
        assert!(has_pulsepad_signing_id(valid));
        for invalid in [
            &b"Signature=adhoc\n"[..],
            b"Identifier=com.pulsepad.app.helper\n",
            b"Executable=Identifier=com.pulsepad.app\n",
            b"Identifier=com.pulsepad.app\nIdentifier=other\n",
        ] {
            assert!(!has_pulsepad_signing_id(invalid));
        }
    }

    #[test]
    fn versions_and_repositories() {
        assert!(newer("v1.10.0", "1.9.0").unwrap());
        assert!(!newer("v2.0.0-rc.1", "2.0.0").unwrap());
        assert!(!newer("v1.0.0+build2", "1.0.0+build1").unwrap());
        assert!(newer("../other", "1.2.0").is_err());
        assert!(slug("foo/..").is_none());
        for url in [
            "https://github.com/Owner/repo.git",
            "git@github.com:Owner/repo.git",
            "ssh://git@github.com/Owner/repo",
        ] {
            assert_eq!(crate::repository::from_origin(url), Some("Owner/repo"));
        }
    }
    #[test]
    fn release_assets_and_atomic_restart() {
        let json =
            br#"{"tag_name":"v2.0.0","assets":[{"name":"PulsePad-linux-amd64.deb"},{"name":"update.json"},{"name":"update.json.sig"},{"name":"SHA256SUMS.txt"}]}"#;
        assert_eq!(
            release_tag(json, "1.1.0", "linux", "x86_64")
                .unwrap()
                .map(|r| r.tag),
            Some("v2.0.0".into())
        );
        assert_eq!(release_tag(json, "2.1.0", "linux", "x86_64").unwrap(), None);
        assert!(release_tag(
            br#"{"tag_name":"v2.0.0","assets":[]}"#,
            "1.1.0",
            "linux",
            "x86_64"
        )
        .is_err());
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("pulse_pad");
        fs::write(&exe, b"old").unwrap();
        let staged = || {
            stage(
                tmp.path(),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  pulse_pad",
                "pulse_pad",
                &b"abc"[..],
            )
            .unwrap()
        };
        let id = identity(&exe).unwrap();
        assert!(replace(staged(), &exe, &id, |_| Err(io::Error::other(
            "cannot launch"
        )))
        .is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        replace(staged(), &exe, &id, |p| {
            assert_eq!(fs::read(p)?, b"abc");
            Ok(())
        })
        .unwrap();
        assert!(replace(staged(), &exe, &id, |_| panic!("stale updater launched")).is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn verified_payload_can_be_executed_after_replace() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("pulse_pad");
        fs::write(&exe, b"previous").unwrap();
        let payload = b"#!/bin/sh\nexit 0\n".to_vec();
        let sums = format!("{:x}  pulse_pad\n", Sha256::digest(&payload));
        let staged = stage(tmp.path(), &sums, "pulse_pad", payload.as_slice()).unwrap();
        replace(staged, &exe, &fs::metadata(&exe).unwrap(), |path| {
            assert!(Command::new(path).spawn()?.wait()?.success());
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&exe).unwrap(), payload);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn select_platform_assets_and_verify_only_the_matching_digest() {
        let json = br#"{"tag_name":"v2.0.0","assets":[
            {"name":"update.json"},{"name":"update.json.sig"},{"name":"PulsePad-linux-amd64.deb"},
            {"name":"PulsePad-macos-arm64.dmg"},
            {"name":"PulsePad-windows-x64-setup.exe"},{"name":"PulsePad-v2.0.0-source.tar.gz"},
            {"name":"PulsePad-v2.0.0-licenses.tar.gz"},{"name":"SHA256SUMS.txt"}]}"#;
        for (os, arch, asset) in [
            ("macos", "aarch64", "PulsePad-macos-arm64.dmg"),
            ("windows", "x86_64", "PulsePad-windows-x64-setup.exe"),
            ("linux", "x86_64", "PulsePad-linux-amd64.deb"),
        ] {
            assert_eq!(
                release_tag(json, "1.1.0", os, arch).unwrap().unwrap().asset,
                asset
            );
        }
        assert!(release_tag(json, "1.1.0", "macos", "x86_64").is_err());
        let legacy =
            br#"{"tag_name":"v2.0.0","assets":[{"name":"pulse_pad"},{"name":"SHA256SUMS.txt"}]}"#;
        assert!(release_tag(legacy, "1.1.0", "linux", "x86_64").is_err());
        assert!(release_tag(legacy, "1.1.0", "macos", "aarch64").is_err());
        let sums = format!(
            "{}  pulse_pad\n{} *pulse_pad-macos-arm64\n{}  PulsePad-v2.0.0-source.tar.gz\n{}  PulsePad-v2.0.0-licenses.tar.gz\n",
            "00".repeat(32),
            "11".repeat(32),
            "22".repeat(32),
            "33".repeat(32)
        );
        assert_eq!(
            expected_hash(&sums, "pulse_pad-macos-arm64").unwrap(),
            [0x11; 32]
        );
        assert!(expected_hash(&sums, "pulse_pad-linux-x86_64").is_err());
        assert!(expected_hash(&sums.repeat(2), "pulse_pad-macos-arm64").is_err());
    }

    #[test]
    fn checksum_and_staging_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("pulse_pad");
        fs::write(&exe, b"old").unwrap();
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  pulse_pad\n";
        let staged = stage(dir.path(), sum, "pulse_pad", &b"abc"[..]).unwrap();
        assert_eq!(fs::read(staged.path()).unwrap(), b"abc");
        #[cfg(unix)]
        assert_eq!(
            staged.as_file().metadata().unwrap().permissions().mode() & 0o777,
            0o755
        );
        drop(staged);
        for wrong in [
            sum.replace("pulse_pad", "other"),
            sum.repeat(2),
            sum.replace("ba78", "zz78"),
        ] {
            assert!(stage(dir.path(), &wrong, "pulse_pad", &b"abc"[..]).is_err());
        }
        assert!(stage(dir.path(), sum, "pulse_pad", &b"tampered"[..]).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
