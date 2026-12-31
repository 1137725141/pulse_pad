//! Only signed, platform-specific metadata may authorize an installer.
use super::{expected_hash, Result, BINARY_LIMIT};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    project: String,
    version: String,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    platform: String,
    arch: String,
    name: String,
    size: u64,
    sha256: String,
    url: String,
}

pub(super) fn asset(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("PulsePad-linux-amd64.deb"),
        ("windows", "x86_64") => Ok("PulsePad-windows-x64-setup.exe"),
        ("macos", "aarch64") => Ok("PulsePad-macos-arm64.dmg"),
        _ => Err("update.platform".into()),
    }
}

pub(super) fn verify(
    raw: &[u8],
    signature: &[u8],
    key: &[u8],
    url: &str,
    tag: &str,
    sums: &str,
) -> Result<(u64, [u8; 32])> {
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(raw, signature)
        .map_err(|_| "update.untrusted")?;
    let data: Manifest = serde_json::from_slice(raw).map_err(|_| "update.invalid")?;
    if data.project != "pulse_pad"
        || tag != format!("v{}", data.version)
        || data.packages.len() != 3
    {
        return Err("update.invalid".into());
    }
    let mut selected = None;
    let mut names = std::collections::HashSet::new();
    for item in data.packages {
        if item.name != asset(&item.platform, &item.arch)?
            || !names.insert(item.name.clone())
            || item.url != format!("{url}/{}", item.name)
            || !(1..=BINARY_LIMIT).contains(&item.size)
        {
            return Err("update.invalid".into());
        }
        let hash = expected_hash(sums, &item.name)?;
        if item.sha256 != hash.iter().map(|v| format!("{v:02x}")).collect::<String>() {
            return Err("update.mismatch".into());
        }
        if item.platform == std::env::consts::OS && item.arch == std::env::consts::ARCH {
            selected = Some((item.size, hash));
        }
    }
    selected.ok_or_else(|| "update.missing".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn signed_manifest_binds_version_origin_package_and_size() {
        let key = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(key.as_ref()).unwrap();
        let mut sums = String::new();
        let mut packages = Vec::new();
        for (os, arch) in [
            ("linux", "x86_64"),
            ("windows", "x86_64"),
            ("macos", "aarch64"),
        ] {
            let name = asset(os, arch).unwrap();
            sums.push_str(&format!("{}  {name}\n", "01".repeat(32)));
            packages.push(
                serde_json::json!({"name":name,"arch":arch,"platform":os,"size":25,
                "url":format!("fixture/{name}"),"sha256":"01".repeat(32)}),
            );
        }
        let raw = serde_json::json!({"project":"pulse_pad","version":"9.0.0","packages":packages})
            .to_string();
        let signature = pair.sign(raw.as_bytes());
        let check = |input: &str, url: &str, tag: &str, list: &str| {
            verify(
                input.as_bytes(),
                signature.as_ref(),
                pair.public_key().as_ref(),
                url,
                tag,
                list,
            )
        };
        assert_eq!(
            check(&raw, "fixture", "v9.0.0", &sums).unwrap(),
            (25, [1; 32])
        );
        assert!(check(&raw.replace("25", "99"), "fixture", "v9.0.0", &sums).is_err());
        assert!(check(&raw, "other", "v9.0.0", &sums).is_err());
        assert!(check(&raw, "fixture", "v9.0.1", &sums).is_err());
        let wrong = sums.replace("01", "02");
        assert!(check(&raw, "fixture", "v9.0.0", &wrong).is_err());
    }
}
