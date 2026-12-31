#!/usr/bin/env python3
"""Build and verify the corresponding source and license downloads on Linux."""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile

from check_licenses import ROOT, REV, REVIEW, check, digest, framework_binding

LEGAL = {
    "LICENSE", "THIRD_PARTY_NOTICES.md", "docs/licensing.md", "ui/assets/OFL.txt",
    "crates/softbuffer/LICENSE-APACHE", "crates/softbuffer/LICENSE-MIT",
    "crates/softbuffer/README.md",
}
# Cargo resolves the entire lock even for inactive targets. Keep the manifests
# and source. Omit unrelated test media, key fixtures and foreign import libs.
MEDIA = {".png", ".jpg", ".gif", ".webp", ".tif", ".tiff", ".dng", ".bmp", ".wbmp", ".ico",
         ".dll", ".ttf", ".ttc", ".otb", ".ttx", ".der", ".svg", ".p8"}
CARGO_CONFIG = f"""[source.crates-io]
replace-with = "vendored-sources"

[source."git+https://github.com/rust-windowing/softbuffer?rev={REV}"]
git = "https://github.com/rust-windowing/softbuffer"
rev = "{REV}"
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
""".encode()


def output(*args):
    return subprocess.check_output(args, cwd=ROOT, stderr=subprocess.PIPE).decode().strip()


def safe_name(name):
    return (name and "\\" not in name and ":" not in name and
            not any(ord(c) < 32 for c in name) and
            not {"", ".", "..", ".git"}.intersection(name.lower().split("/")))


def omit(package, path):
    if path.parts[0] in {"tests", "examples", "benches"} and path.suffix.lower() in MEDIA:
        return True
    if package.startswith("ring-") and (path.parts[0] == "tests" or
                                       path.name.startswith("signature_rsa_example_")):
        return True
    if package.startswith("windows_") and path.parent.name == "lib":
        return not package.startswith("windows_x86_64_msvc-")
    if package.startswith(("winapi-i686-", "winapi-x86_64-", "wit-bindgen-rt-", "system-deps-")):
        return path.suffix in {".a", ".o"}
    if package.startswith(("orbclient-", "owned_ttf_parser-", "fontdue-")):
        return path.parts[0] in {"res", "fonts", "images"}
    return path.as_posix() in {"icon_CLion.svg", "imgref.png", "doc/qoi-specification.pdf",
                                "mk/llvm-snapshot.gpg.key"}


def binding_source(data):
    # Keep the doc attribute for macros, and preserve source line numbers.
    # Generator headers, Rust declarations and attribution stay intact.
    def without_prose(match):
        line = match[0]
        if re.search(rb"copyright|spdx|license|\xc2\xa9", line, re.I):
            return line
        return match[1]

    return re.sub(rb"^([ \t]*///)(?!/)[^\r\n]*", without_prose, data, flags=re.M)


def prepare_vendor(root):
    directory = root / "vendor"
    output("cargo", "vendor", "--locked", "--offline", "--versioned-dirs", str(directory))
    packages = json.loads(output("cargo", "metadata", "--format-version", "1", "--locked", "--offline"))
    expected = {p["name"] + "-" + p["version"] for p in packages["packages"] if p["source"]}
    check({p.name for p in directory.iterdir()} == expected, "Unexpected vendor graph")
    for package in directory.iterdir():
        binding = framework_binding(" ".join(package.name.rsplit("-", 1)))
        index = package / ".cargo-checksum.json"
        record = json.loads(index.read_bytes())
        files = record["files"]
        for name in list(files):
            check(safe_name(name), "Unsafe vendor path")
            path = package / name
            check(path.is_file() and not path.is_symlink() and
                  digest(path.read_bytes()) == files[name], "Cargo source hash mismatch")
            if omit(package.name, Path(name)):
                path.unlink()
                del files[name]
            elif binding and name.startswith("src/generated/") and name.endswith(".rs"):
                data = binding_source(path.read_bytes())
                if digest(data) != files[name]:
                    path.unlink()  # never modify a possible hard link into the Cargo cache
                    path.write_bytes(data)
                    files[name] = digest(data)
        index.write_bytes(json.dumps(record, sort_keys=True, separators=(",", ":")).encode())
    return {path.relative_to(root).as_posix(): path for path in directory.rglob("*") if path.is_file()}


def source_inventory(paths):
    # Bind all archive bytes, including Git adapter source and per-file Cargo
    # checksums, to the manually reviewed set. Never trust a mutable Cargo cache.
    items = {}
    for name, path in paths.items():
        check(safe_name(name) and not path.is_symlink(), "Linked or invalid file")
        items[name] = (digest(path.read_bytes()), 0o755 if path.stat().st_mode & 0o111 else 0o644)
    return items


def fingerprint(items):
    return digest(json.dumps(items, sort_keys=True, separators=(",", ":")).encode())


def checkout(commit, preview):
    head = output("git", "rev-parse", "HEAD")
    if preview:
        names = output("git", "ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0")
    else:
        check(re.fullmatch(r"[0-9a-f]{40}", commit) and head == commit, "Wrong release commit")
        check(not output("git", "status", "--porcelain", "--untracked-files=all"), "Dirty checkout")
        names = []
        for entry in output("git", "ls-tree", "-rz", head).split("\0"):
            if not entry:
                continue
            metadata, name = entry.split("\t", 1)
            mode, kind, oid = metadata.split()
            path = ROOT / name
            check(kind == "blob" and safe_name(name) and not path.is_symlink() and path.is_file(),
                  "Source must be a regular tracked file")
            data = path.read_bytes()
            blob = hashlib.sha1(f"blob {len(data)}\0".encode() + data).hexdigest()
            expected_mode = "100755" if path.stat().st_mode & 0o111 else "100644"
            check(blob == oid and mode == expected_mode, "Source differs from the release commit")
            names.append(name)
    files = {name: ROOT / name for name in names if name}
    required = LEGAL | {"Cargo.lock", "Cargo.toml", "build.rs", "build_locales.rs", "build_support.rs",
                        "LICENSES/review.json", "LICENSES/third-party.txt", "LICENSES/supplements.txt",
                        "scripts/build_release.py", "crates/softbuffer/Cargo.toml",
                        "packaging/debian/control", "packaging/windows/PulsePad.iss",
                        "scripts/package_deb.sh", "scripts/package_macos_dmg.sh", "scripts/package_windows.ps1",
                        "scripts/update_manifest.py", "src/update/public-key.hex"}
    check(required <= files.keys(), "Missing legal or build files")
    check("source-info.json" not in files and "LICENSES/COPYRIGHT-library.html" not in files,
          "Reserved provenance path")
    check(not any(n.startswith(("vendor/", ".cargo/", "target/")) for n in files), "Unexpected build files")
    return files


def provenance(commit, preview):
    # Standard library notices vary with the toolchain and accompany both downloads.
    rustc = output("rustc", "--version")
    check(re.fullmatch(r"rustc \d+\.\d+\.\d+ \([a-f0-9]+ [\d-]+\)", rustc), "Expected stable rustc")
    toolchain = re.search(r"^commit-hash: ([a-f0-9]{40})$", output("rustc", "-vV"), re.M)
    check(toolchain, "Missing compiler provenance")
    copyright_file = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust/COPYRIGHT-library.html"
    check(copyright_file.is_file(), "Install standard library copyright notices with the release toolchain")
    version = json.loads(output("cargo", "metadata", "--no-deps", "--offline", "--locked",
                                "--format-version=1"))["packages"][0]["version"]
    check(re.fullmatch(r"\d+\.\d+\.\d+", version), "Invalid package version")
    info = {"version": version, "commit": "uncommitted-preview" if preview else commit,
            "rustc": rustc, "lock_sha256": digest((ROOT / "Cargo.lock").read_bytes()),
            "rust_source": "https://github.com/rust-lang/rust/tree/" + toolchain[1],
            "upstream_softbuffer": REV}
    return "PulsePad-v" + version, {
        "source-info.json": (json.dumps(info, sort_keys=True, indent=2) + "\n").encode(),
        "LICENSES/COPYRIGHT-library.html": copyright_file.read_bytes(),
    }


def write_archive(path, prefix, paths, generated):
    with path.open("xb") as raw, gzip.GzipFile(filename="", fileobj=raw, mode="wb",
                                               compresslevel=6, mtime=0) as stream:
        with tarfile.open(fileobj=stream, mode="w|") as archive:
            for name in sorted(paths.keys() | generated.keys()):
                entry = tarfile.TarInfo(prefix + "/" + name)
                if name in generated:
                    data = generated[name]
                else:
                    source = paths[name]
                    check(not source.is_symlink() and source.is_file(), "Unexpected archive input")
                    data = source.read_bytes()
                    if source.stat().st_mode & 0o111:
                        entry.mode = 0o755
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))


def inspect_archive(path, prefix):
    check(not path.is_symlink() and path.is_file() and 0 < path.stat().st_size <= 512 * 1024**2,
          "Missing, linked or oversized source archive")
    files = {}
    total = 0
    # Read through the gzip trailer, including the CRC, even after tar's end marker.
    with gzip.open(path, "rb") as raw, tarfile.open(fileobj=raw, mode="r:") as archive:
        for entry in archive:
            name = entry.name.removeprefix(prefix + "/")
            total += entry.size
            check(name != entry.name and safe_name(name) and name not in files and
                  entry.type == tarfile.REGTYPE and entry.mode in {0o644, 0o755} and not entry.linkname and
                  not (entry.uid or entry.gid or entry.uname or entry.gname or entry.mtime) and
                  not set(entry.pax_headers) - {"path"} and 0 <= entry.size <= 64 * 1024**2 and
                  total <= 1024**3 and len(files) < 60000, "Unsafe archive entry")
            files[name] = (digest(archive.extractfile(entry).read()), entry.mode)
        padding = raw.read(tarfile.RECORDSIZE + 1)
        check(len(padding) <= tarfile.RECORDSIZE and not any(padding), "Data after end of archive")
    return files


def distributions(commit, preview):
    paths = checkout(commit, preview)
    stem, generated = provenance(commit, preview)
    legal = {k: v for k, v in paths.items() if k in LEGAL or k.startswith("LICENSES/")}
    return [(stem + "-licenses.tar.gz", stem + "-licenses", legal, generated),
            (stem + "-source.tar.gz", stem, paths, {**generated, ".cargo/config.toml": CARGO_CONFIG})]


def verify_dir(directory, commit, preview=False):
    expected = json.loads(REVIEW.read_text())["vendor"]
    for name, prefix, files, generated in distributions(commit, preview):
        items = inspect_archive(directory / name, prefix)
        if name.endswith("-source.tar.gz"):
            vendor = {k: items.pop(k) for k in list(items) if k.startswith("vendor/")}
            check(fingerprint(vendor) == expected, "Unexpected or incomplete vendored sources")
        local = source_inventory(files)
        local.update({k: (digest(data), 0o644) for k, data in generated.items()})
        check(local == items, "Release source or license contents differ from the checkout")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--commit", help="exact clean checkout commit for a release")
    action.add_argument("--preview", action="store_true", help="local rehearsal, marked unpublished")
    action.add_argument("--inventory", action="store_true", help="inspect vendor fingerprint for manual review")
    parser.add_argument("--output", type=Path, default=ROOT / "target/sources")
    parser.add_argument("--verify", action="store_true", help="check existing archives only")
    args = parser.parse_args()
    if args.verify:
        check(not args.inventory, "Choose --preview or --commit for verification")
        verify_dir(args.output, args.commit, args.preview)
        return
    with tempfile.TemporaryDirectory() as scratch:
        vendor = prepare_vendor(Path(scratch))
        observed = fingerprint(source_inventory(vendor))
        if args.inventory:
            print(len(vendor), "vendored files, SHA-256 inventory", observed)
            return
        check(observed == json.loads(REVIEW.read_text())["vendor"], "Review changed vendor sources")
        distributions_to_write = distributions(args.commit, args.preview)
        args.output.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=args.output) as staged:
            for name, prefix, files, generated in distributions_to_write:
                paths = files | vendor if name.endswith("-source.tar.gz") else files
                write_archive(Path(staged) / name, prefix, paths, generated)
            verify_dir(Path(staged), args.commit, args.preview)
            for name, *_ in distributions_to_write:
                os.replace(Path(staged) / name, args.output / name)
                print("Verified", name)


if __name__ == "__main__":
    try:
        main()
    except (OSError, EOFError, KeyError, subprocess.CalledProcessError, tarfile.TarError):
        sys.exit("Source or license archive could not be verified.")
    except ValueError as error:
        sys.exit(str(error))
