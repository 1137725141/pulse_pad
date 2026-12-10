use crate::repository::slug;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tempfile::NamedTempFile;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const BINARY_LIMIT: u64 = 96 * 1024 * 1024;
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

pub fn check(repo: &str) -> Result<Option<String>> {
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
    release_tag(&raw, VERSION)
}

fn release_tag(raw: &[u8], current: &str) -> Result<Option<String>> {
    let release: Release = serde_json::from_slice(raw).map_err(|_| "发布信息格式错误")?;
    if !newer(&release.tag_name, current)? {
        return Ok(None);
    }
    for name in ["pulse_pad", "SHA256SUMS.txt"] {
        if release.assets.iter().filter(|a| a.name == name).count() != 1 {
            return Err(format!("发布缺少唯一的 {name}"));
        }
    }
    Ok(Some(release.tag_name))
}

fn expected_hash(sums: &str) -> Result<[u8; 32]> {
    let mut found = None;
    for line in sums.lines().filter(|l| !l.is_empty()) {
        let (hex, name) = line.split_once(' ').ok_or("校验清单格式错误")?;
        let name = name
            .strip_prefix(' ')
            .or_else(|| name.strip_prefix('*'))
            .ok_or("校验清单格式错误")?;
        if name != "pulse_pad" {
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
    found.ok_or_else(|| "清单中缺少 pulse_pad".into())
}

fn local_error(e: io::Error) -> String {
    format!("文件操作失败 ({e})")
}

fn stage(dir: &Path, sums: impl Read, mut binary: impl Read) -> Result<NamedTempFile> {
    let mut manifest = NamedTempFile::new_in(dir).map_err(local_error)?;
    let len = io::copy(&mut sums.take(65537), &mut manifest).map_err(local_error)?;
    if len > 65536 {
        return Err("校验清单过大".into());
    }
    let expected = expected_hash(&fs::read_to_string(manifest.path()).map_err(local_error)?)?;
    let mut file = tempfile::Builder::new()
        .prefix(".pulse_pad.update.")
        .tempfile_in(dir)
        .map_err(local_error)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    let mut total = 0;
    loop {
        let n = binary.read(&mut buffer).map_err(local_error)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > BINARY_LIMIT {
            return Err("更新文件过大".into());
        }
        file.write_all(&buffer[..n]).map_err(local_error)?;
        hash.update(&buffer[..n]);
    }
    if total == 0 || hash.finalize()[..] != expected {
        return Err("SHA-256 校验失败".into());
    }
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))
        .map_err(local_error)?;
    file.as_file().sync_all().map_err(local_error)?;
    Ok(file)
}

pub fn download(repo: &str, tag: &str, exe: &Path) -> Result<NamedTempFile> {
    if !cfg!(all(
        target_arch = "x86_64",
        target_os = "linux",
        target_env = "gnu"
    )) {
        return Err("发布包适用于 x86_64 Linux GNU".into());
    }
    let repo = slug(repo).ok_or("仓库地址无效")?;
    if !newer(tag, VERSION)? {
        return Err("版本已变更，请重新检查".into());
    }
    let url = format!("https://github.com/{repo}/releases/download/{tag}");
    let agent = agent();
    let mut sums = get(&agent, &format!("{url}/SHA256SUMS.txt"))?;
    let mut binary = get(&agent, &format!("{url}/pulse_pad"))?;
    stage(
        exe.parent().ok_or("找不到安装目录")?,
        sums.as_reader(),
        binary.as_reader(),
    )
}

// Runs on the UI thread after all pending edits have been flushed. A hard link
// keeps the old executable available if the new image cannot be launched.
pub fn replace_and_restart(staged: NamedTempFile, exe: &Path) -> Result<()> {
    let running = fs::metadata("/proc/self/exe").map_err(local_error)?;
    replace(staged, exe, running, |path| {
        Command::new(path).spawn().map(|_| ())
    })
}

fn replace(
    staged: NamedTempFile,
    exe: &Path,
    running: fs::Metadata,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    let dir = exe.parent().ok_or("找不到安装目录")?;
    let lock = File::open(dir).map_err(local_error)?;
    use std::os::fd::AsRawFd;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("正在执行其他更新".into());
    }
    let target = fs::symlink_metadata(exe).map_err(local_error)?;
    if (running.dev(), running.ino()) != (target.dev(), target.ino()) {
        return Err("程序已被更换，请重新启动".into());
    }
    let backup = tempfile::tempdir_in(dir).map_err(local_error)?;
    let old = backup.path().join("previous");
    fs::hard_link(exe, &old).map_err(local_error)?;
    // Close the writable descriptor before exec (Linux ETXTBSY).
    let tmp = staged.into_temp_path();
    fs::rename(&tmp, exe).map_err(local_error)?;
    if let Err(err) = lock.sync_all().and_then(|_| launch(exe)) {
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
            release_tag(json, "1.1.0").unwrap().as_deref(),
            Some("v2.0.0")
        );
        assert_eq!(release_tag(json, "2.1.0").unwrap(), None);
        assert!(release_tag(br#"{"tag_name":"v2.0.0","assets":[]}"#, "1.1.0").is_err());
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("pulse_pad");
        fs::write(&exe, b"old").unwrap();
        let staged = || {
            stage(
                tmp.path(),
                &b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  pulse_pad"[..],
                &b"abc"[..],
            )
            .unwrap()
        };
        let id = fs::metadata(&exe).unwrap();
        assert!(
            replace(staged(), &exe, id.clone(), |_| Err(io::Error::other(
                "cannot launch"
            )))
            .is_err()
        );
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        replace(staged(), &exe, id.clone(), |p| {
            assert_eq!(fs::read(p)?, b"abc");
            Ok(())
        })
        .unwrap();
        assert!(replace(staged(), &exe, id, |_| panic!("stale updater launched")).is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn verified_payload_can_be_executed_after_replace() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("pulse_pad");
        fs::write(&exe, b"previous").unwrap();
        let payload = fs::read("/bin/true").unwrap();
        let sums = format!("{:x}  pulse_pad\n", Sha256::digest(&payload));
        let staged = stage(tmp.path(), sums.as_bytes(), payload.as_slice()).unwrap();
        replace(staged, &exe, fs::metadata(&exe).unwrap(), |path| {
            assert!(Command::new(path).spawn()?.wait()?.success());
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&exe).unwrap(), payload);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn checksum_and_staging_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("pulse_pad");
        fs::write(&exe, b"old").unwrap();
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  pulse_pad\n";
        let staged = stage(dir.path(), sum.as_bytes(), &b"abc"[..]).unwrap();
        assert_eq!(fs::read(staged.path()).unwrap(), b"abc");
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
            assert!(stage(dir.path(), wrong.as_bytes(), &b"abc"[..]).is_err());
        }
        assert!(stage(dir.path(), sum.as_bytes(), &b"tampered"[..]).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
