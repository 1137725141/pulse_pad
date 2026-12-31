"""Use a disposable dpkg database and filesystem. No maintainer scripts or host installation."""
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile

package = Path("target/installers/PulsePad-linux-amd64.deb").resolve()
binary = Path("target/release/pulse_pad")
version = subprocess.check_output(["dpkg-deb", "-f", package, "Version"], text=True).strip()


def digest(path):
    return hashlib.sha256(path.read_bytes()).digest()


with tempfile.TemporaryDirectory() as scratch:
    tmp = Path(scratch)
    root = tmp / "root"
    db = root / "var/lib/dpkg"
    (db / "updates").mkdir(parents=True)
    (db / "status").touch()
    data = root / "home/fixture/.config/pulse_pad"
    data.mkdir(parents=True)
    memo = data / "memos.json"
    memo.write_bytes(b'{"tasks":[]}')
    entry = root / "usr/share/applications/pulse_pad.desktop"
    exe = root / "usr/bin/pulse_pad"

    def dpkg(*args):
        # The disposable root deliberately contains no OS libraries.
        result = subprocess.run(["dpkg", f"--root={root}", "--force-depends", "--refuse-downgrade", *args],
                                capture_output=True, text=True)
        if result.returncode:
            raise RuntimeError(result.stderr.replace(str(tmp), "<isolated>"))
        assert memo.read_bytes() == b'{"tasks":[]}'

    fixture = tmp / "old"
    (fixture / "DEBIAN").mkdir(parents=True)
    (fixture / "usr/bin").mkdir(parents=True)
    (fixture / "usr/bin/pulse_pad").write_bytes(b"fixture")
    (fixture / "DEBIAN/control").write_text(
        "Package: pulsepad\nVersion: 1.12.0\nArchitecture: amd64\nMaintainer: fixture\nDescription: test\n")
    old = tmp / "old.deb"
    subprocess.run(["dpkg-deb", "--build", fixture, old], check=True)
    for action in ("clean", "repeat", "upgrade"):
        if action == "upgrade":
            dpkg("--remove", "pulsepad")
            dpkg("--install", old)
        with package.open("rb") as stream:
            dpkg("--install", f"/proc/{os.getpid()}/fd/{stream.fileno()}")
        assert digest(exe) == digest(binary)
        assert entry.is_file() and f"Version: {version}\n" in (db / "status").read_text()
        assert (root / "usr/share/icons/hicolor/scalable/apps/pulse_pad.svg").is_file()
    dpkg("--remove", "pulsepad")
    assert not entry.exists() and not exe.exists()
    print("DEB install, repeat, upgrade, removal and data retention passed.")
