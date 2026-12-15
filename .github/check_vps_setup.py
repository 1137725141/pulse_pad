"""Exercise the pasted installer offline. No real network, login or systemd access."""
from hashlib import sha256
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


SETUP = Path("src/remote/setup.sh").read_text()
ASSET = "pulse_pad-linux-x86_64"
UNIT = "pulse-pad-agent.service"
MOCK = r"""#!/bin/bash
set -eu
cmd=${0##*/}
echo "$cmd $*" >> "$HOME/actions"
case "$cmd" in
  tailscale) [[ $* == "ip -4" ]]; echo "$ADDRESS" ;;
  loginctl)
    if [[ $1 == show-user ]]; then
      if [[ -f $HOME/linger ]]; then echo yes; else echo no; fi
    elif [[ "$CASE" != denied ]]; then
      : > "$HOME/linger"
    else exit 1; fi ;;
  sudo) exit 1 ;;
  curl)
    [[ $CASE != download ]]
    while [[ $1 != -o ]]; do shift; done
    cp "$HOME/files/${3##*/}" "$2" ;;
  ss)
    if [[ $CASE == busy || ( -f $HOME/started && $CASE != unbound ) ]]; then
      echo "LISTEN 0 128 $ADDRESS:19190 *:*"
    fi ;;
  systemctl)
    if [[ $1 == --user ]]; then shift; fi
    case "$1" in
      show) echo not-found ;;
      daemon-reload) ;;
      enable) [[ $2 == --now ]]; : > "$HOME/started" ;;
      is-active|is-enabled) [[ -f $HOME/started ]] ;;
      *) exit 1 ;;
    esac ;;
  sleep) ;;
  *) exit 1 ;;
esac
"""


class Installer(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.bin = self.home / ".local/bin/pulse-pad-agent"
        self.key = self.home / ".config/pulse_pad/agent.token"
        self.service = self.home / ".config/systemd/user" / UNIT
        self.actions = self.home / "actions"
        self.commands = self.home / "commands"
        self.commands.mkdir()
        # Fail closed on accidental calls to anything outside this allowlist.
        for tool in ("bash uname timeout sha256sum mktemp chmod mkdir install openssl "
                     "stat awk id cmp cat cp rm ln").split():
            (self.commands / tool).symlink_to(shutil.which(tool))
        for tool in "tailscale loginctl sudo curl ss systemctl sleep".split():
            path = self.commands / tool
            path.write_text(MOCK)
            path.chmod(0o700)
        files = self.home / "files"
        files.mkdir()
        self.asset = files / ASSET
        self.asset.write_bytes(b"fixture")
        self.sums = files / "SHA256SUMS.txt"
        self.sums.write_text(f"{sha256(self.asset.read_bytes()).hexdigest()}  {ASSET}\n")

    def install(self, *, root=False, case="", subnet=64, success=True):
        # Force both uid branches into the temporary home, including system units.
        body = SETUP.replace("/etc/systemd/system", str(self.home / "system"))
        body = body.replace("/root", str(self.home)).replace("EUID", "0" if root else "1000")
        address = ".".join(("100", str(subnet), "0", "1"))
        env = dict(PATH=str(self.commands), HOME=str(self.home), TMPDIR=str(self.home),
                   ADDRESS=address, CASE=case)
        result = subprocess.run(["bash"], input=body, cwd=self.home, env=env, text=True,
                                capture_output=True, timeout=10)
        self.assertEqual(result.returncode == 0, success, result.stderr)
        self.assertEqual("安装成功" in result.stdout, success)
        if self.key.exists():
            self.assertNotIn(self.key.read_text().strip(), result.stdout + result.stderr)
        if success:
            self.assertIn(address + ":19190", result.stdout)
        return result

    def test_new_user_service_and_repeat(self):
        self.install()
        self.assertEqual(self.bin.read_bytes(), self.asset.read_bytes())
        self.assertEqual(self.key.stat().st_mode & 0o777, 0o600)
        self.assertEqual(len(self.key.read_text().strip()), 64)
        self.assertTrue((self.home / "linger").exists())
        self.assertIn("systemctl --user enable --now " + UNIT, self.actions.read_text())
        service = self.service.read_text()
        self.assertIn("WantedBy=default.target", service)
        self.assertIn("Restart=on-failure", service)
        self.assertIn("RestartSec=10s", service)
        self.assertIn("--token-file %h/.config/pulse_pad/agent.token", service)
        original = self.key.read_bytes()
        self.install(case="download")  # Reusing an installation needs no download.
        self.assertTrue(self.key.read_bytes() == original)
        self.assertEqual(self.service.read_text(), service)
        self.assertEqual(self.actions.read_text().count("curl "), 2)

    def test_root_migrates_foreground_install_without_new_credentials(self):
        self.bin.parent.mkdir(parents=True)
        self.bin.write_bytes(b"previous")
        self.bin.chmod(0o700)
        self.key.parent.mkdir(parents=True)
        self.key.write_bytes(sha256(self.asset.read_bytes()).hexdigest().encode())
        original = self.key.read_bytes()
        self.install(root=True, case="busy", success=False)
        self.install(root=True, subnet=127)
        self.install(root=True, subnet=127)
        self.assertTrue(self.key.read_bytes() == original)
        self.assertEqual(self.bin.read_bytes(), b"previous")
        self.assertIn("WantedBy=multi-user.target", (self.home / "system" / UNIT).read_text())
        self.assertIn("systemctl enable --now " + UNIT, self.actions.read_text())
        self.assertNotIn("loginctl", self.actions.read_text())

    def test_no_install_on_bad_download_or_digest(self):
        self.install(case="download", success=False)
        valid = self.sums.read_text()
        for manifest in ("", valid * 2, valid.replace(ASSET, "other"), "bad  " + ASSET, valid):
            self.sums.write_text(manifest)
            if manifest == valid:
                self.asset.write_bytes(b"corrupt")
            self.install(success=False)
            self.assertFalse(self.key.exists() or self.bin.exists() or self.service.exists())

    def test_no_public_binding_or_service_overwrite(self):
        for second in (63, 128):
            self.install(subnet=second, success=False)
        self.install(case="busy", success=False)
        self.service.parent.mkdir(parents=True)
        self.service.write_text("other unit")
        self.install(success=False)
        self.assertEqual(self.service.read_text(), "other unit")
        self.assertFalse(self.bin.exists() or self.key.exists())

    def test_no_false_success_without_linger_or_listener(self):
        self.install(case="denied", success=False)
        self.assertFalse(self.service.exists())
        self.install(case="unbound", success=False)
        self.assertTrue(self.service.exists())


if __name__ == "__main__":
    unittest.main()
