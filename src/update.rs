use crate::repository::slug;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
#[cfg(any(unix, test))]
use std::fs;
#[cfg(unix)]
use std::fs::File;
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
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
#[cfg(windows)]
use windows::replace;
#[cfg(windows)]
pub use windows::{cleanup_previous, identity, Image};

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

pub enum Staged {
    Binary(NamedTempFile),
    #[cfg(target_os = "macos")]
    Bundle(macos::Bundle),
}

type Result<T> = std::result::Result<T, String>;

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
        Version::parse(s.strip_prefix('v').unwrap_or(s)).map_err(|_| "无效的版本号".to_owned())
    };
    Ok(parse(tag)?.cmp_precedence(&parse(current)?).is_gt())
}

fn agent() -> ureq::Agent {
    let read = Some(Duration::from_secs(30));
    ureq::Agent::config_builder()
        .https_only(true)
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
    let reply = agent
        .get(url)
        .header(
            "User-Agent",
            concat!("PulsePad/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(n) => format!("GitHub HTTP {n}"),
            ureq::Error::Timeout(_) => "连接或读取超时".into(),
            _ => "连接失败，请检查网络、代理与证书".into(),
        })?;
    if reply.status().as_u16() != 200 {
        return Err(format!("GitHub HTTP {}", reply.status()));
    }
    Ok(reply.into_body())
}

pub fn check(repo: &str) -> Result<Option<Available>> {
    let repo = slug(repo).ok_or("请填写 GitHub 的 owner/repo")?;
    let mut body = get(
        &agent(),
        &format!("https://api.github.com/repos/{repo}/releases/latest"),
    )?;
    let raw = body
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| "读取发布信息失败")?;
    release_tag(&raw, VERSION, std::env::consts::OS, std::env::consts::ARCH)
}

fn release_tag(raw: &[u8], current: &str, os: &str, arch: &str) -> Result<Option<Available>> {
    let release: Release = serde_json::from_slice(raw).map_err(|_| "发布信息格式错误")?;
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
        return Err("发布缺少唯一的 SHA256SUMS.txt".into());
    }
    let candidates: &[&str] = match (os, arch) {
        ("linux", "x86_64") => &["pulse_pad-linux-x86_64", "pulse_pad"],
        ("windows", "x86_64") => &["pulse_pad-windows-x86_64.exe"],
        ("macos", "aarch64") => &["pulse_pad-macos-arm64"],
        _ => return Err("当前平台没有更新包".into()),
    };
    for &asset in candidates {
        match release.assets.iter().filter(|a| a.name == asset).count() {
            0 => continue,
            1 => {
                return Ok(Some(Available {
                    tag: release.tag_name,
                    asset,
                }))
            }
            _ => return Err(format!("发布附件重复 {asset}")),
        }
    }
    Err("发布缺少当前平台的更新包".into())
}

fn expected_hash(sums: &str, wanted: &str) -> Result<[u8; 32]> {
    let mut found = None;
    for line in sums.lines().filter(|l| !l.is_empty()) {
        let (hex, name) = line.split_once(' ').ok_or("校验清单格式错误")?;
        let name = name
            .strip_prefix(' ')
            .or_else(|| name.strip_prefix('*'))
            .ok_or("校验清单格式错误")?;
        if name != wanted {
            continue;
        }
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) || found.is_some() {
            return Err("校验摘要无效或重复".into());
        }
        let mut bytes = [0; 32];
        for (i, v) in bytes.iter_mut().enumerate() {
            *v = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| "校验摘要格式错误")?;
        }
        found = Some(bytes);
    }
    found.ok_or_else(|| format!("清单中缺少 {wanted}"))
}

fn local_error(e: io::Error) -> String {
    format!("文件操作失败 ({e})")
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
    status: &dyn Fn(&str),
) -> Result<NamedTempFile> {
    if length.is_some_and(|n| n > BINARY_LIMIT) {
        return Err("更新文件过大".into());
    }
    let asset = if name.ends_with(".tar.gz") {
        "应用资源"
    } else {
        "更新程序"
    };
    let mut last = None;
    status(&format!("正在下载{asset}…"));
    let expected = expected_hash(sums, name)?;
    let mut file = tempfile::Builder::new()
        .prefix(".pulse_pad.update.")
        .tempfile_in(dir)
        .map_err(local_error)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    let mut total = 0;
    loop {
        let n = binary
            .read(&mut buffer)
            .map_err(|_| "下载中断，请检查网络后重试")?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > BINARY_LIMIT {
            return Err("更新文件过大".into());
        }
        file.write_all(&buffer[..n]).map_err(local_error)?;
        hash.update(&buffer[..n]);
        let now = std::time::Instant::now();
        if last.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(250)) {
            last = Some(now);
            let percent = length.filter(|&n| n > 0).map_or_else(String::new, |n| {
                format!("  {}%", (total * 100 / n).min(100))
            });
            status(&format!(
                "下载{asset}{percent}  ·  {:.1} MiB",
                total as f64 / 1048576.
            ));
        }
    }
    if length.is_some_and(|n| n != total) {
        return Err("更新下载不完整，请重试".into());
    }
    status(&format!("正在校验{asset} SHA-256…"));
    if total == 0 || hash.finalize()[..] != expected {
        return Err("SHA-256 校验失败".into());
    }
    #[cfg(unix)]
    if !name.ends_with(".tar.gz") {
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))
            .map_err(local_error)?;
    }
    file.as_file().sync_all().map_err(local_error)?;
    Ok(file)
}

pub fn download(
    repo: &str,
    release: &Available,
    exe: &Path,
    status: &dyn Fn(&str),
) -> Result<Staged> {
    let repo = slug(repo).ok_or("仓库地址无效")?;
    if !newer(&release.tag, VERSION)? {
        return Err("版本已变更，请重新检查".into());
    }
    let url = format!(
        "https://github.com/{repo}/releases/download/{}",
        release.tag
    );
    let agent = agent();
    status("正在获取校验清单…");
    let sums = get(&agent, &format!("{url}/SHA256SUMS.txt"))?
        .with_config()
        .limit(65536)
        .read_to_string()
        .map_err(|_| "校验清单无效或过大")?;
    let dir = exe.parent().ok_or("找不到安装目录")?;
    let fetch = |asset: &str| {
        expected_hash(&sums, asset)?;
        let mut body = get(&agent, &format!("{url}/{asset}"))?;
        let length = body.content_length();
        receive(dir, &sums, asset, body.as_reader(), length, status)
    };
    let file = fetch(release.asset)?;
    #[cfg(target_os = "macos")]
    if let Some(app) = macos::app_root(exe) {
        let archive = fetch("PulsePad-macos-arm64.tar.gz")?;
        status("正在验证应用签名…");
        return macos::Bundle::prepare(app, file, archive.path()).map(Staged::Bundle);
    }
    Ok(Staged::Binary(file))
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
        command.env("PULSE_PAD_RESTART_FROM", std::process::id().to_string());
        // Desktop launchers may leave the process in a deleted working directory.
        if let Some(dir) = path.parent() {
            command.current_dir(dir);
        }
        status("正在检查新版窗口…");
        preflight(path)?;
        status("正在启动新版本…");
        let mut child = command.spawn()?;
        // A restart waits on the old singleton lock. Detect an early loader or
        // startup failure while rollback is still possible.
        std::thread::sleep(Duration::from_millis(150));
        if let Some(status) = child.try_wait()? {
            return Err(io::Error::other(format!("更新进程提前退出 ({status})")));
        }
        Ok(())
    };
    match staged {
        Staged::Binary(file) => replace(file, exe, running, launch),
        #[cfg(target_os = "macos")]
        Staged::Bundle(bundle) => bundle.install(exe, running, launch),
    }
}

fn preflight(path: &Path) -> io::Result<()> {
    let mut child = Command::new(path)
        .arg("--update-check")
        .current_dir(
            path.parent()
                .ok_or_else(|| io::Error::other("找不到安装目录"))?,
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
                Err(io::Error::other(format!("新版本窗口初始化失败 ({status})")))
            };
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "新版本启动检查超时",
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
        return Err("正在执行其他更新".into());
    }
    let target = fs::symlink_metadata(exe).map_err(local_error)?;
    if (running.dev(), running.ino()) != (target.dev(), target.ino()) {
        return Err("程序已被更换，请重新启动".into());
    }
    Ok(lock)
}

#[cfg(unix)]
fn replace(
    staged: NamedTempFile,
    exe: &Path,
    running: &Image,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    let dir = exe.parent().ok_or("找不到安装目录")?;
    let lock = lock_running(dir, exe, running)?;
    let backup = tempfile::tempdir_in(dir).map_err(local_error)?;
    let old = backup.path().join("previous");
    fs::hard_link(exe, &old).map_err(local_error)?;
    // Close the writable descriptor before exec (Linux ETXTBSY).
    let tmp = staged.into_temp_path();
    fs::rename(&tmp, exe).map_err(local_error)?;
    if let Err(err) = crate::config::sync_directory(&lock).and_then(|_| launch(exe)) {
        if let Err(rollback) = fs::rename(&old, exe) {
            return Err(format!(
                "恢复失败 ({rollback})，旧版本保留在 {}",
                backup.keep().display()
            ));
        }
        return Err(format!("启动更新失败，已恢复旧版本 ({err})"));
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
        let show = |s: &str| steps.borrow_mut().push(s.to_owned());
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
            assert!(log[0].starts_with("正在下载"));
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
        assert!(err.contains("初始化失败") && err.contains('7'));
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
            br#"{"tag_name":"v2.0.0","assets":[{"name":"pulse_pad"},{"name":"SHA256SUMS.txt"}]}"#;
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
        let json = br#"{"tag_name":"v2.0.0","assets":[{"name":"pulse_pad"},{"name":"pulse_pad-linux-x86_64"},{"name":"pulse_pad-macos-arm64"},{"name":"pulse_pad-windows-x86_64.exe"},{"name":"SHA256SUMS.txt"}]}"#;
        for (os, arch, asset) in [
            ("macos", "aarch64", "pulse_pad-macos-arm64"),
            ("windows", "x86_64", "pulse_pad-windows-x86_64.exe"),
            ("linux", "x86_64", "pulse_pad-linux-x86_64"),
        ] {
            assert_eq!(
                release_tag(json, "1.1.0", os, arch).unwrap().unwrap().asset,
                asset
            );
        }
        assert!(release_tag(json, "1.1.0", "macos", "x86_64").is_err());
        let legacy =
            br#"{"tag_name":"v2.0.0","assets":[{"name":"pulse_pad"},{"name":"SHA256SUMS.txt"}]}"#;
        assert!(release_tag(legacy, "1.1.0", "macos", "aarch64").is_err());
        let sums = format!(
            "{}  pulse_pad\n{} *pulse_pad-macos-arm64\n",
            "00".repeat(32),
            "11".repeat(32)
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
