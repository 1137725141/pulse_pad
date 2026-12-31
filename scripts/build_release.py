#!/usr/bin/env python3
"""Build and privacy-check the native desktop release without printing local paths."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys

from check_artifacts import check, private_terms


def rustflags(root, target, sysroot, env):
    flags = env.get("CARGO_ENCODED_RUSTFLAGS")
    flags = flags.split("\x1f") if flags else env.get("RUSTFLAGS", "").split()
    home = Path.home()
    cargo = Path(env.get("CARGO_HOME") or home / ".cargo")
    rustup = Path(env.get("RUSTUP_HOME") or home / ".rustup")
    mappings = {}
    for path, alias in ((home, "/user"), (cargo, "/cargo"), (cargo / "registry", "/registry"),
                        (rustup, "/toolchains"), (sysroot, "/rust"), (root, "/pulsepad"),
                        (target, "/build")):
        for path in {path.absolute(), path.resolve()}:
            for spelling in {str(path), path.as_posix()}:
                if "\x1f" in spelling or not path.name:
                    raise ValueError("invalid prefix")
                mappings[spelling] = alias
    # rustc uses the LAST matching rule. An encoded argument vector preserves
    # spaces in Windows and macOS directories as well as pre-existing flags.
    for src in sorted(mappings, key=lambda s: (len(s), s)):
        flags.append(f"--remap-path-prefix={src}={mappings[src]}")
    return "\x1f".join(flags)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--target")
    parser.add_argument("--target-dir", type=Path, default=Path("target"))
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    os.chdir(root)
    toolchain = subprocess.check_output(
        [os.environ.get("RUSTC", "rustc"), "--print", "sysroot"], text=True, stderr=subprocess.PIPE
    ).strip()
    env = os.environ.copy()
    env["CARGO_ENCODED_RUSTFLAGS"] = rustflags(root, args.target_dir, Path(toolchain), env)
    env.pop("RUSTFLAGS", None)
    command = ["cargo", "build", "--release", "--locked", "-j", "2", "--target-dir", str(args.target_dir)]
    if args.offline:
        command.append("--offline")
    if args.target:
        command += ["--target", args.target]
    # Cargo normally prints local package directories. A failed rustc can
    # include every unredacted --remap-path-prefix argument and source line.
    # Retain warning enforcement and error codes, never echo those diagnostics.
    env["CARGO_TERM_COLOR"] = "never"
    print("Building locked Release with path remapping.", flush=True)
    result = subprocess.run(command, capture_output=True, env=env)
    log = result.stdout + result.stderr
    if result.returncode or re.search(rb"(?im)^\s*warning[:\[]", log):
        codes = sorted(set(re.findall(rb"error\[(E\d{4})\]", log)))
        if codes:
            print("Rust diagnostics:", ", ".join(code.decode() for code in codes), file=sys.stderr)
        # -Dwarnings promotes lints without an E-code. Report fixed categories
        # only, even if rustc includes a private path in the diagnostic itself.
        for category in ("unused import", "unused variable", "is never used",
                         "is never read", "linking with", "failed to run custom build command",
                         "failed to download", "could not find native static library"):
            if category.encode() in log:
                print("Build diagnostic:", category, file=sys.stderr)
        sys.exit("Release build failed or emitted warnings. Check local compiler diagnostics privately.")
    target = args.target or sys.platform
    kind = "pe" if "windows" in target or target == "win32" else ("macho" if "darwin" in target else "elf")
    binary = args.target_dir / (args.target or "") / "release" / ("pulse_pad.exe" if kind == "pe" else "pulse_pad")
    hits = check(binary, kind, private_terms())
    if hits:
        sys.exit("Release blocked: " + ", ".join(sorted(hits)))
    print("Release artifact privacy check passed.")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError):
        sys.exit("Release build or artifact verification failed.")
