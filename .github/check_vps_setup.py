"""Exercise the pasted installer offline. No real network, login or systemd access."""
from hashlib import sha256
import fcntl
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest


SETUP = Path("src/remote/setup.sh").read_text()
ASSET = "PulsePad-linux-amd64.deb"
UNIT = "pulse-pad-agent.service"
CANDIDATE = b"""#!/bin/bash
[[ $* == '--agent --capabilities' ]] || exit 1
echo 'uptime traffic daily'
"""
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
    if [[ $CASE == busy || ( -f $HOME/started && $CASE != unbound && ! -e $HOME/not-ready ) ]]; then
      echo "LISTEN 0 128 $ADDRESS:19190 *:*"
    fi ;;
  systemctl)
    fragment="$HOME/system/pulse-pad-agent.service"
    if [[ $1 == --user ]]; then shift; fragment="$HOME/.config/systemd/user/pulse-pad-agent.service"; fi
    case "$1" in
      show)
        case "$3" in
          LoadState) echo not-found ;;
          FragmentPath) echo "$fragment" ;;
          DropInPaths) if [[ $CASE == override ]]; then echo custom; fi ;;
          NeedDaemonReload) if [[ $CASE == changed ]]; then echo yes; else echo no; fi ;;
          *) exit 1 ;;
        esac ;;
      daemon-reload) ;;
      enable) [[ $2 == --now ]]; : > "$HOME/started" ;;
      restart)
        if cmp -s "$HOME/.local/bin/pulse-pad-agent" "$HOME/files/candidate"; then
          if [[ $CASE == restart-failed ]]; then exit 1; fi
          if [[ $CASE == no-listener ]]; then : > "$HOME/not-ready"; fi
        else
          rm -f "$HOME/not-ready"
        fi ;;
      is-active|is-enabled) [[ -f $HOME/started ]] ;;
      *) exit 1 ;;
    esac ;;
  ssh)
    [[ $# == 10 && $1 == -T && $2 == -o && $3 == ConnectTimeout=12 &&
       $4 == -o && $5 == ServerAliveInterval=15 && $6 == -o && $7 == ServerAliveCountMax=3 &&
       $8 == -- && $9 == fixture ]]
    cat > "$HOME/transmission"
    exec bash -c "${10}" < "$HOME/transmission" ;;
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
                     "stat awk id cmp cat cp rm ln mv flock tar gzip dirname python3 dpkg-deb").split():
            (self.commands / tool).symlink_to(shutil.which(tool))
        for tool in "tailscale loginctl sudo curl ss systemctl sleep ssh".split():
            path = self.commands / tool
            path.write_text(MOCK)
            path.chmod(0o700)
        files = self.home / "files"
        files.mkdir()
        self.asset = files / ASSET
        self.sums = files / "SHA256SUMS.txt"
        self.candidate(b"fixture")

    def fixture(self, root=False, case="", subnet=64):
        # Force both uid branches into the temporary home, including system units.
        body = SETUP.replace("/etc/systemd/system", str(self.home / "system"))
        body = body.replace("/root", str(self.home)).replace("EUID", "0" if root else "1000")
        address = ".".join(("100", str(subnet), "0", "1"))
        env = dict(PATH=str(self.commands), HOME=str(self.home), TMPDIR=str(self.home),
                   ADDRESS=address, CASE=case)
        return body, env

    def install(self, *, root=False, case="", subnet=64, success=True, upgrade=False):
        body, env = self.fixture(root, case, subnet)
        mode = "upgrade" if upgrade else "install"
        command = f"bash -s -- {mode} <<'PULSEPAD_SETUP'\n{body}\nPULSEPAD_SETUP\n"
        result = subprocess.run(["bash"], input=command, cwd=self.home, env=env, text=True,
                                capture_output=True, timeout=10)
        self.assertEqual(result.returncode == 0, success, result.stderr)
        if not upgrade:
            self.assertEqual("Installation complete." in result.stdout, success)
        if self.key.exists():
            self.assertFalse(self.key.read_text().strip() in result.stdout + result.stderr)
        if success and not upgrade:
            self.assertIn(env["ADDRESS"] + ":19190", result.stdout)
        return result

    def candidate(self, data=CANDIDATE):
        root = self.home / "package"
        (root / "DEBIAN").mkdir(parents=True, exist_ok=True)
        (root / "DEBIAN/control").write_text(
            "Package: pulsepad\nVersion: 1.0\nArchitecture: amd64\nMaintainer: fixture\nDescription: fixture\n")
        (root / "usr/bin").mkdir(parents=True, exist_ok=True)
        (root / "usr/bin/pulse_pad").write_bytes(data)
        (self.home / "files/candidate").write_bytes(data)
        subprocess.run(["dpkg-deb", "--build", root, self.asset], check=True, capture_output=True)
        self.sums.write_text(f"{sha256(self.asset.read_bytes()).hexdigest()}  {ASSET}\n")

    def test_localized_guide_keeps_all_messages_literal(self):
        body, env = self.fixture()
        marker = "done <<'PULSEPAD_MESSAGES'\n"
        head, rest = body.split(marker)
        block, tail = rest.split("PULSEPAD_MESSAGES\n")
        keys = [line.split("\t", 1)[0] for line in block.splitlines()]
        catalogs = sorted(Path("locales").glob("*.tsv"))
        self.assertEqual(len(catalogs), 8)
        for path in catalogs:
            with self.subTest(language=path.stem):
                entries = dict(line.split("\t") for line in path.read_text().splitlines())
                messages = {key: entries["service." + key] for key in keys}
                messages["check"] += " $(echo unsafe > evaluated) `echo unsafe` $HOME ' \""
                localized = "".join(f"{key}\t{value}\n" for key, value in messages.items())
                script = head + marker + localized + "PULSEPAD_MESSAGES\n" + tail
                command = f"bash -s -- install <<'PULSEPAD_SETUP'\n{script}\nPULSEPAD_SETUP\n"
                result = subprocess.run(["bash"], input=command, cwd=self.home, env=env,
                                        capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode, 0)
                self.assertIn(messages["check"], result.stdout)
                self.assertIn(messages["installed"], result.stdout)
                self.assertFalse((self.home / "evaluated").exists())
                self.assertFalse(self.key.read_text().strip() in result.stdout + result.stderr)

    def test_upgrade_preserves_credentials_ledger_and_service_and_skips_repeat(self):
        self.install()
        ledger = self.key.with_name("agent-traffic.json")
        ledger.write_bytes(b"accounting")
        saved = {p: p.read_bytes() for p in [self.key, self.service, ledger]}
        self.candidate()
        self.assertIn("Update complete.", self.install(upgrade=True).stdout)
        self.assertEqual(self.bin.read_bytes(), CANDIDATE)
        self.assertEqual(self.bin.stat().st_mode & 0o777, 0o700)
        self.assertIn("No replacement needed.", self.install(upgrade=True).stdout)
        actions = self.actions.read_text()
        self.assertEqual(actions.count("systemctl --user restart " + UNIT), 1)
        self.assertEqual(actions.count("daemon-reload"), 1)
        for path, data in saved.items():
            self.assertTrue(path.read_bytes() == data)
        self.assertEqual(list(self.bin.parent.iterdir()), [self.bin])

    def test_no_upgrade_on_missing_unit_override_incompatible_release_or_tampering(self):
        self.install(upgrade=True, success=False)
        self.assertFalse(self.key.exists() or self.bin.exists())
        self.install()
        self.candidate()
        for case in ("override", "changed", "unbound", "download"):
            self.install(upgrade=True, case=case, success=False)
        self.asset.write_bytes(CANDIDATE + b"\n")
        self.install(upgrade=True, success=False)
        self.candidate(b"#!/bin/bash\necho 'uptime traffic daily'\nexit 1\n")
        self.install(upgrade=True, success=False)
        self.candidate(b"#!/bin/bash\necho 'old'\n")
        self.assertIn("daily traffic", self.install(upgrade=True, success=False).stderr)
        self.assertEqual(self.bin.read_bytes(), b"fixture")
        self.assertNotIn("restart ", self.actions.read_text())
        self.assertEqual(list(self.bin.parent.iterdir()), [self.bin])

    def test_concurrent_upgrade_cannot_replace_the_running_service(self):
        self.install()
        self.candidate()
        with self.service.open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            attempt = self.install(upgrade=True, success=False)
        self.assertIn("Update in progress.", attempt.stderr)
        self.assertEqual(self.bin.read_bytes(), b"fixture")
        self.assertNotIn("restart ", self.actions.read_text())

    def test_root_restores_the_old_binary_on_restart_or_listener_failure(self):
        self.install(root=True)
        self.candidate()
        for case in ("restart-failed", "no-listener"):
            result = self.install(root=True, case=case, upgrade=True, success=False)
            self.assertIn("Previous binary restored.", result.stderr)
            self.assertFalse((self.home / "not-ready").exists())
            self.assertEqual(self.bin.read_bytes(), b"fixture")
            self.assertEqual(list(self.bin.parent.iterdir()), [self.bin])
        self.assertEqual(self.actions.read_text().count("systemctl restart " + UNIT), 4)
        self.install(root=True, upgrade=True)
        self.assertEqual(self.bin.read_bytes(), CANDIDATE)

    def test_local_build_streams_to_one_simulated_ssh_session(self):
        self.install()
        body, env = self.fixture()
        checkout = self.home / "checkout"
        for path in ("src/remote", "scripts", "target/release"):
            (checkout / path).mkdir(parents=True)
        (checkout / "src/remote/setup.sh").write_text(body)
        binary = checkout / "target/release/pulse_pad"
        # Exercise the actual ELF gate before the first simulated SSH call.
        source = b"""
#include <stdio.h>
#include <string.h>
int main(int n, char **v) {
    if (n != 3 || strcmp(v[1], "--agent") || strcmp(v[2], "--capabilities")) return 1;
    puts("uptime traffic daily");
    return 0;
}
"""
        subprocess.run(["cc", "-s", "-x", "c", "-", "-o", binary], input=source, check=True)
        candidate = binary.read_bytes()
        helper = "scripts/update_vps_agent.sh"
        for name in (helper, "scripts/check_artifacts.py"):
            shutil.copy(name, checkout / name)
        example = os.path.join("", "home", "fixture", "src").encode()
        binary.write_bytes(candidate + b"/" + example)
        failed = subprocess.run(["bash", helper, "fixture"], cwd=checkout, env=env,
                                capture_output=True, timeout=10)
        self.assertNotEqual(failed.returncode, 0)
        self.assertNotIn(example, failed.stderr + failed.stdout)
        self.assertNotIn("ssh -T ", self.actions.read_text())
        binary.write_bytes(candidate)
        for target in ["-example", "bad name", "fixture; false", "fixture"]:
            result = subprocess.run(["bash", helper], input=target + "\n", cwd=checkout, env=env,
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode == 0, target == "fixture", result.stderr)
        self.assertEqual(self.actions.read_text().count("ssh -T "), 1)
        self.assertEqual(self.actions.read_text().count("curl "), 2)
        with tarfile.open(self.home / "transmission") as stream:
            self.assertEqual(stream.getnames(), ["target/release/pulse_pad", "src/remote/setup.sh"])
            for item in stream:
                self.assertFalse(item.uid or item.gid or item.uname or item.gname)
        self.assertEqual(self.bin.read_bytes(), candidate)
        self.assertFalse(self.key.read_text().strip() in result.stdout + result.stderr)
        self.assertFalse(list(self.home.glob("tmp.*")))

    def test_new_user_service_and_repeat(self):
        self.install()
        self.assertEqual(self.bin.read_bytes(), b"fixture")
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
