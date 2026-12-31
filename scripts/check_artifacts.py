#!/usr/bin/env python3
"""Fail closed on private build paths in PulsePad distribution files."""
import argparse
import getpass
import os
from pathlib import Path
import re
import socket
import struct
import sys
import tarfile
import subprocess
import tempfile

MAX_BYTES = 128 * 1024 * 1024
APP = "PulsePad.app/Contents/"
EXECUTABLE = APP + "MacOS/pulse_pad"
ARCHIVE = "PulsePad-macos-arm64.tar.gz"
MAC = "pulse_pad-macos-arm64"
WINDOWS = "pulse_pad-windows-x86_64.exe"
LINUX = "pulse_pad-linux-x86_64"
INSTALLERS = {"PulsePad-linux-amd64.deb": "deb", "PulsePad-windows-x64-setup.exe": "setup",
              "PulsePad-macos-arm64.dmg": "dmg"}
ASSETS = {**INSTALLERS, LINUX: "elf", "pulse_pad": "elf", WINDOWS: "pe", MAC: "macho", ARCHIVE: "app"}


def private_terms():
    # Also cover local directories whose name does not match the login.
    names = {getpass.getuser(), socket.gethostname()}
    # The Linux release container mounts the runner home at a fixed
    # non-user directory. Its full path remains subject to path_hits().
    if Path.home().as_posix() != "/github/home":
        names.add(Path.home().name)
    terms = {s for s in names if s and s.lower() not in {
        "root", "user", "runner", "runneradmin", "localhost", "administrator",
    }}
    denylist = os.environ.get("PULSE_PAD_PRIVATE_TERMS_FILE")
    if denylist:
        path = Path(denylist).resolve(strict=True)
        if path.is_relative_to(Path.cwd().resolve()):
            raise ValueError("denylist must be outside the checkout")
        terms.update(s.strip() for s in path.read_text(encoding="utf-8").splitlines() if s.strip())
    return terms


def path_hits(data, terms):
    # Removing NUL bytes makes embedded UTF-16LE/BE strings visible even at
    # unaligned offsets. Also check UTF-16 explicitly for non-ASCII directories.
    flat = data.replace(b"\0", b"").replace(b"\\", b"/").lower()
    flat = re.sub(rb"/{2,}", b"/", flat)
    hits = set()
    if any(prefix in flat for prefix in (
        b"/home/", b"/users/", b"/documents and settings/", b"/root/.cargo/",
        b"/root/.rustup/", b"/.cargo/registry/", b"/.cargo/git/", b"/.rustup/toolchains/",
        b"/private/var/folders/", b"/var/lib/jenkins/workspace/",
    )):
        hits.add("build or home path")
    for path in (Path.cwd(), Path.home(), *(Path(os.environ[k]) for k in
                                         ("CARGO_HOME", "RUSTUP_HOME") if os.environ.get(k))):
        for value in {str(path.absolute()), str(path.resolve())}:
            prefix = value.replace("\\", "/").rstrip("/") + "/"
            if len(prefix) > 3 and prefix.lower().encode() in flat:
                hits.add("local directory")
            if not value.isascii() and any(value.encode(enc) in data for enc in
                                           ("utf-16-le", "utf-16-be")):
                hits.add("local directory")
    for term in terms:
        if not term.isascii() and any(term.encode(enc) in data for enc in ("utf-16-le", "utf-16-be")):
            hits.add("local identifier")
        value = term.lower().encode()
        # Check each original byte string as well. Concatenating NUL-separated
        # values can otherwise hide an isolated username between other words.
        if value in flat and any(re.search(rb"(?<![\w-])" + re.escape(value) + rb"(?![\w-])", buf, re.I)
                                 for buf in (flat, data)):
            hits.add("local identifier")
    return hits


def validate_binary(data, kind):
    if kind == "elf":
        return data[:6] == b"\x7fELF\x02\x01" and data[18:20] == b"\x3e\x00"
    if kind == "macho":
        return data[:8] == b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01"
    if kind == "pe" and data[:2] == b"MZ" and len(data) >= 64:
        offset = struct.unpack_from("<I", data, 60)[0]
        return data[offset:offset + 6] == b"PE\0\0\x64\x86"
    return False


def bundle_hits(app, terms):
    hits = set()
    binary = app / "Contents/MacOS/pulse_pad"
    for item in app.rglob("*"):
        if item.is_symlink():
            raise ValueError("Unexpected bundle link")
        if item.is_file():
            hits.update(path_hits(item.read_bytes(), terms))
    return hits | check(binary, "macho", terms)


def deb_hits(path, terms):
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        subprocess.run(["dpkg-deb", "-x", path, root], check=True)
        info = subprocess.check_output(["dpkg-deb", "-f", path, "Package", "Architecture", "Version"]).decode()
        version = re.search(r'^version = "([^"]+)"', (Path(__file__).resolve().parents[1] / "Cargo.toml").read_text(), re.M)[1]
        if set(info.splitlines()) != {"Package: pulsepad", "Architecture: amd64", "Version: " + version}:
            raise ValueError("Invalid package identity")
        exe = root / "usr/bin/pulse_pad"
        entry = root / "usr/share/applications/pulse_pad.desktop"
        if exe.stat().st_mode & 0o7777 != 0o755 or "Exec=/usr/bin/pulse_pad" not in entry.read_text().splitlines():
            raise ValueError("Invalid desktop installation")
        for name in ["copyright", "LICENSE", "THIRD_PARTY_NOTICES.md", "third-party.txt", "OFL.txt"]:
            if not (root / "usr/share/doc/pulsepad" / name).is_file():
                raise ValueError("Missing legal document")
        return check(exe, "elf", terms)


def check(path, kind, terms, companion=None):
    if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= MAX_BYTES:
        raise ValueError("missing, linked or oversized artifact")
    if kind == "deb":
        return deb_hits(path, terms)
    if kind in ("setup", "dmg"):
        # The native packaging jobs check the installed PE and mounted app.
        # Bind their checks to the exact installer transferred to this job.
        data = path.read_bytes()
        if kind == "dmg" and data[-512:-508] != b"koly":
            raise ValueError("Invalid DMG")
        if kind == "setup" and not validate_binary(data, "pe"):
            raise ValueError("Invalid installer")
        return path_hits(data, terms)
    if kind != "app":
        data = path.read_bytes()
        if not validate_binary(data, kind):
            raise ValueError("wrong artifact format")
        return path_hits(data, terms)

    seen = set()
    files = set()
    problems = set()
    total = 0
    with tarfile.open(path, "r|gz") as archive:
        for entry in archive:
            name = entry.name
            parts = name.split("/")
            if (name in seen or len(seen) >= 128 or parts[0] != "PulsePad.app"
                    or {"", ".", ".."}.intersection(parts) or "\\" in name
                    or not (entry.isfile() or entry.isdir())):
                raise ValueError("unexpected archive entry")
            seen.add(name)
            total += entry.size
            if total > MAX_BYTES or entry.size < 0:
                raise ValueError("oversized archive")
            if entry.uid or entry.gid or entry.uname or entry.gname:
                problems.add("archive owner metadata")
            meta = [name, *entry.pax_headers.values()]
            problems.update(path_hits("\n".join(meta).encode(), terms))
            if entry.isdir():
                continue
            files.add(name)
            content = archive.extractfile(entry).read()
            problems.update(path_hits(content, terms))
            if name == EXECUTABLE:
                if not validate_binary(content, "macho") or not entry.mode & 0o111:
                    raise ValueError("invalid app executable")
                if companion is not None and content != companion.read_bytes():
                    raise ValueError("app and updater differ")
    if not {EXECUTABLE, APP + "Info.plist", APP + "_CodeSignature/CodeResources",
            APP + "Resources/AppIcon.icns"} <= files:
        raise ValueError("incomplete app")
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kind", choices=["elf", "pe", "macho", "app"])
    parser.add_argument("--bundle", type=Path)
    parser.add_argument("--release-dir", type=Path)
    parser.add_argument("--source-commit", help="release checkout SHA for source and notice verification")
    parser.add_argument("files", nargs="*", type=Path)
    args = parser.parse_args()
    if args.bundle:
        if bundle_hits(args.bundle, private_terms()):
            raise ValueError("Private data in app")
        return 0
    if args.release_dir:
        if args.files or args.kind or not args.source_commit:
            parser.error("specify the release directory and its source commit")
        from package_source import verify_dir
        verify_dir(args.release_dir, args.source_commit)
        files = [args.release_dir / name for name in INSTALLERS]
    elif args.source_commit:
        parser.error("--source-commit requires --release-dir")
    elif args.files:
        files = args.files
    else:
        parser.error("specify an artifact")
    terms = private_terms()
    for i, path in enumerate(files, 1):
        kind = args.kind or ASSETS[path.name]
        companion = path.with_name(MAC) if kind == "app" and not args.kind else None
        hits = check(path, kind, terms, companion)
        if hits:
            print(f"Artifact {i} ({kind}) blocked: {', '.join(sorted(hits))}", file=sys.stderr)
            return 1
    print(f"Artifact privacy check passed ({len(files)} files).")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, EOFError, tarfile.TarError):
        sys.exit("Artifact could not be verified. Distribution blocked.")
