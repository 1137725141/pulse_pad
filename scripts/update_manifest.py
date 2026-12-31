"""Create or verify a detached Ed25519 signature for the exact release artifacts."""
import argparse
import base64
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from check_artifacts import INSTALLERS

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {"deb": ("linux", "x86_64"), "setup": ("windows", "x86_64"), "dmg": ("macos", "aarch64")}


def manifest(directory, tag):
    version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    if tag != "v" + version:
        raise ValueError("Release tag differs from Cargo")
    url = f"https://github.com/1137725141/pulse_pad/releases/download/{tag}"
    packages = []
    for name, kind in INSTALLERS.items():
        item = directory / name
        platform, arch = TARGETS[kind]
        packages.append(dict(platform=platform, arch=arch, name=name, size=item.stat().st_size,
                             sha256=sha256(item.read_bytes()).hexdigest(), url=f"{url}/{name}"))
    return (json.dumps(dict(project="pulse_pad", version=version, packages=packages),
                       sort_keys=True, indent=2) + "\n").encode()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("tag")
    parser.add_argument("--sign", action="store_true")
    args = parser.parse_args()
    payload = args.directory / "update.json"
    signature = args.directory / "update.json.sig"
    key = os.environ.pop("PULSEPAD_UPDATE_KEY", "")
    expected = manifest(args.directory, args.tag)
    if args.sign:
        payload.write_bytes(expected)
        # Pass key bytes only via stdin, never via argv, the checkout or a file.
        subprocess.run(["openssl", "pkeyutl", "-sign", "-inkey", "/dev/stdin", "-rawin",
                        "-in", payload, "-out", signature], input=base64.b64decode(key, validate=True),
                       check=True)
    if payload.read_bytes() != expected or signature.stat().st_size != 64:
        raise ValueError("Release metadata mismatch")
    public = bytes.fromhex((ROOT / "src/update/public-key.hex").read_text())
    with tempfile.TemporaryDirectory() as tmp:
        der = Path(tmp) / "public.der"
        der.write_bytes(bytes.fromhex("302a300506032b6570032100") + public)
        subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-inkey", der, "-keyform", "DER",
                        "-rawin", "-in", payload, "-sigfile", signature], check=True)


if __name__ == "__main__":
    main()
