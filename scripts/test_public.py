#!/usr/bin/env python3
"""Offline tests for Git publication and the native artifact privacy gates."""
import io
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

import build_release
import check_artifacts as assets
import check_public as public

ROOT = Path(__file__).resolve().parents[1]
EXAMPLE = "fixture" + "@" + "example.invalid"
HOME = "/".join(("", "home", "fixture", "source"))
MAC_HEADER = b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" + bytes(32)


class Rules(unittest.TestCase):
    def test_legal_notice_exceptions_are_content_and_path_bound(self):
        for name in public.LEGAL_NOTICES:
            data = (ROOT / name).read_bytes()
            self.assertFalse(public.path_hits(name, data, set()))
            self.assertTrue(public.path_hits(name, data + b" ", set()))
            self.assertTrue(public.path_hits("other", data, set()))
            self.assertIn("email", public.path_hits(name, data + EXAMPLE.encode(), set()))
            self.assertIn("local identifier", public.path_hits(name, data, {"license"}))

    def test_public_notice_hosts_do_not_cover_unreviewed_subdomains(self):
        for host in ("gitlab.com", "www.mozilla.org", "slint.dev", "img.shields.io"):
            self.assertFalse(public.scan("https://" + host + "/"))
            subdomain = "private." + host
            self.assertIn("unreviewed network endpoint", public.scan("https://" + subdomain))
            self.assertIn("email", public.scan("private@" + host))

    def test_public_examples_and_project_are_allowed(self):
        for text in ("localhost", "127.0.0.1:19190", "0.0.0.0", "http://[::1]:80",
                     "http://[::ffff:127.0.0.1]:80",
                     "https://192.0.2.1", "198.51.100.42", "203.0.113.5", "2001:db8::a",
                     "https://github.com/1137725141/pulse_pad", public.GITHUB_NOREPLY,
                     "git@github.com:1137725141/pulse_pad.git", "<company_domain>"):
            self.assertFalse(public.scan(text))

    def test_identifiers_paths_and_endpoints(self):
        for text in (EXAMPLE, "x" + public.GITHUB_NOREPLY, HOME, HOME.replace("home", "Users"),
                     "D:" + HOME.replace("home", "Users").replace("/", "\\"),
                     "D:" + HOME.replace("home", "Users").replace("/", "\\\\"),
                     "db." + "internal", "https://" + "test.invalid", "office." + "com",
                     "https" + "_proxy=" + "fixture:1234", "HostName" + " fixture",
                     "https://" + "user:pass" + "@localhost/", "ssh " + "alias",
                     "fixture-machine", "fixture-login"):
            self.assertTrue(public.scan(text, {"fixture-machine", "fixture-login"}))

    def test_addresses_including_private_and_ipv6(self):
        for text in (".".join(("10", "2", "3", "4")), ".".join(("1", "2", "3", "4")),
                     ":".join(("fd00", "", "12")), ":".join(("2600", "", "42"))):
            self.assertIn("IP address", public.scan(text))

    def test_credentials_and_private_files(self):
        sample = "x" * 34
        for text in ("gh" + "p_" + sample, "github" + "_pat_" + sample, "s" + "k-" + sample,
                     "AI" + "za" + sample, "-----BEGIN " + "OPENSSH PRIVATE KEY-----",
                     "ssh-" + "rsa " + sample, "access_" + "token=" + sample,
                     "authorization" + ": Bearer " + sample, "cookie" + ": " + sample,
                     "TOKEN" + ' = "' + sample + '"', "token_" + 'file = "private"'):
            self.assertTrue(public.scan(text))
        for name in ("config.toml", ".env.prod", "id_ed25519", "id_rsa.pub", "a.pem", "a.key",
                     ".envrc", ".kube/config", "config.toml.bak", "memos.json.old", "a.ppk",
                     "agent.token", "host-demo.token", "memos.json", "memo-history-1.json",
                     "vps-history.json", "traffic.json", "disk-history.json", "vps.toml",
                     "credentials.json", "original.bundle", ".ssh/config"):
            self.assertTrue(public.path_hits(name, b"", set()))

    def test_unqualified_private_hosts_in_copied_config(self):
        hosts = "[[remote_hosts]]\nurl = '{}'"
        for endpoint in ("localhost:1", "127.0.0.1:1", "<host>:1", "http://[::1]:1"):
            self.assertFalse(public.scan(hosts.format(endpoint)))
        self.assertIn("VPS configuration", public.scan(hosts.format("private-node:19190")))

    def test_binary_strings_and_local_terms(self):
        for encoding in ("utf-8", "utf-16-le", "utf-16-be"):
            for value in (EXAMPLE, HOME, "private-machine"):
                data = b"\0\0\xff" + value.encode(encoding) + b"\0"
                self.assertTrue(public.blob_hits(data, {"private-machine"}))

    def test_compressed_image_metadata_is_not_skipped(self):
        png = b"\x89PNG\r\n\x1a\n" + bytes(4) + b"zTXt" + bytes(4)
        self.assertIn("image metadata", public.blob_hits(png, set()))

    def test_reviewed_glyph_positions_do_not_exempt_modified_fonts(self):
        font = (ROOT / "ui/assets/ui.ttf").read_bytes()
        self.assertFalse(public.blob_hits(font, set()))
        hits = public.blob_hits(font + b"\0" + EXAMPLE.encode(), set())
        self.assertIn("email", hits)
        self.assertIn("IP address", hits)

    def test_identity_has_to_match_both_name_and_email(self):
        suffix = b" 1234567890 +0000"
        self.assertTrue(public.verified(f"{public.MAINTAINER} <{public.GITHUB_NOREPLY}>".encode() + suffix))
        for name, email in (("other", public.GITHUB_NOREPLY), (public.MAINTAINER, EXAMPLE)):
            self.assertFalse(public.verified(f"{name} <{email}>".encode() + suffix))


class Distribution(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)

    def test_remap_keeps_flags_and_paths_with_spaces(self):
        project = self.dir / "sample project"
        env = dict(CARGO_HOME=str(self.dir / "cargo dir"), RUSTUP_HOME=str(self.dir / "tools"),
                   RUSTFLAGS="-Dwarnings -C target-feature=+crt-static")
        flags = build_release.rustflags(project, project / "target", self.dir / "rust", env).split("\x1f")
        self.assertEqual(flags[:3], ["-Dwarnings", "-C", "target-feature=+crt-static"])
        for suffix in ("/pulsepad", "/registry", "/cargo", "/toolchains", "/rust", "/build"):
            self.assertTrue(any(flag.startswith("--remap-path-prefix=") and flag.endswith("=" + suffix)
                                for flag in flags))
        env["CARGO_ENCODED_RUSTFLAGS"] = "-Dwarnings\x1f-Ctarget-feature=+crt-static"
        flags = build_release.rustflags(project, project / "target", self.dir / "rust", env)
        self.assertTrue(flags.startswith(env["CARGO_ENCODED_RUSTFLAGS"] + "\x1f"))

    def test_builder_rejects_warnings_and_never_logs_private_paths(self):
        for status, diagnostic in [(0, "warning: "), (1, "error[E0001]: ")]:
            result = subprocess.CompletedProcess([], status, b"", (diagnostic + HOME).encode())
            with mock.patch.object(sys, "argv", ["build_release.py", "--offline"]), \
                    mock.patch.object(subprocess, "check_output", return_value=str(self.dir)), \
                    mock.patch.object(subprocess, "run", return_value=result), \
                    mock.patch.object(sys, "stdout", io.StringIO()) as out, \
                    mock.patch.object(sys, "stderr", io.StringIO()) as err, \
                    self.assertRaises(SystemExit) as failure:
                build_release.main()
            self.assertNotIn(HOME, out.getvalue() + err.getvalue() + str(failure.exception))

    def test_native_formats_and_fail_closed(self):
        elf = b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0" + bytes(44)
        pe = b"MZ" + bytes(58) + struct.pack("<I", 64) + b"PE\0\0\x64\x86"
        binary = self.dir / "fixture"
        for kind, header in (("pe", pe), ("elf", elf), ("macho", MAC_HEADER)):
            binary.write_bytes(header)
            self.assertFalse(assets.check(binary, kind, set()))
            for encoding in ("utf-8", "utf-16-le", "utf-16-be"):
                binary.write_bytes(header + b"\xff" + HOME.encode(encoding))
                self.assertTrue(assets.check(binary, kind, set()))
            binary.write_bytes(b"not an executable")
            with self.assertRaises(ValueError):
                assets.check(binary, kind, set())

    def test_app_scans_nested_content_and_pairs_the_updater(self):
        archive = self.dir / assets.ARCHIVE
        companion = self.dir / assets.MAC
        companion.write_bytes(MAC_HEADER)

        def pack(extra, data, owner=""):
            with tarfile.open(archive, "w:gz") as out:
                for name, content in [(assets.EXECUTABLE, MAC_HEADER), (assets.APP + "Info.plist", b"fixture"),
                                      (assets.APP + "_CodeSignature/CodeResources", b"fixture"),
                                      (assets.APP + "Resources/AppIcon.icns", b"fixture"), (extra, data)]:
                    entry = tarfile.TarInfo(name)
                    entry.uname = owner
                    entry.mode = 0o755
                    entry.size = len(content)
                    out.addfile(entry, io.BytesIO(content))

        pack(assets.APP + "Resources/icon", b"icon")
        self.assertFalse(assets.check(archive, "app", set(), companion))
        pack(assets.APP + "Resources/icon", b"icon", owner="fixture")
        self.assertIn("archive owner metadata", assets.check(archive, "app", set(), companion))
        pack(assets.APP + "Resources/icon", HOME.encode())
        self.assertTrue(assets.check(archive, "app", set(), companion))
        companion.write_bytes(MAC_HEADER + b"other")
        with self.assertRaises(ValueError):
            assets.check(archive, "app", set(), companion)
        pack(assets.APP + "../outside", b"")
        with self.assertRaises(ValueError):
            assets.check(archive, "app", set())


class GitGate(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("GIT_", "PULSE_PAD_"))}
        self.env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
        self.git("init", "-q", "-b", "main")
        self.git("config", "--local", "user.name", public.MAINTAINER)
        self.git("config", "--local", "user.email", public.GITHUB_NOREPLY)
        self.git("config", "--local", "core.hooksPath", ".githooks")
        shutil.copytree(ROOT / ".githooks", self.dir / ".githooks")
        (self.dir / "scripts").mkdir()
        for name in ("check_public.py", "check_artifacts.py"):
            shutil.copy(ROOT / "scripts" / name, self.dir / "scripts" / name)
        self.file = self.dir / "sample"
        self.stage("safe")
        self.git("commit", "-qm", "test: synthetic fixture")

    def cmd(self, *args, success=True):
        p = subprocess.run(args, env=self.env, cwd=self.dir, capture_output=True)
        self.assertEqual(p.returncode == 0, success)
        self.assertNotIn(EXAMPLE.encode(), p.stderr + p.stdout)
        return p

    def git(self, *args, **kwargs):
        return self.cmd("git", *args, **kwargs)

    def stage(self, value):
        self.file.write_text(value, encoding="utf-8")
        self.git("add", "--", self.file.name)

    def test_real_hook_uses_index_and_final_message(self):
        self.stage(EXAMPLE)
        self.file.write_text("safe", encoding="utf-8")
        self.git("commit", "-qm", "test: check index", success=False)
        self.stage("changed")
        self.git("commit", "-qm", EXAMPLE, success=False)
        self.env["GIT_AUTHOR_EMAIL"] = EXAMPLE
        self.git("commit", "-qm", "test: check author", success=False)
        self.env.pop("GIT_AUTHOR_EMAIL")
        self.env["GIT_COMMITTER_EMAIL"] = EXAMPLE
        self.git("commit", "-qm", "test: check committer", success=False)
        self.env.pop("GIT_COMMITTER_EMAIL")
        self.git("commit", "-qm", "test: clean")

    def test_history_includes_tag_message_and_tagger(self):
        cmd = [sys.executable, "-B", "scripts/check_public.py", "--history"]
        self.git("tag", "-a", "fixture", "-m", "safe")
        self.cmd(*cmd)
        self.git("tag", "-a", "message", "-m", EXAMPLE)
        self.cmd(*cmd, success=False)
        self.git("tag", "-d", "message")
        self.env["GIT_COMMITTER_EMAIL"] = EXAMPLE
        self.git("tag", "-a", "identity", "-m", "safe")
        self.env.pop("GIT_COMMITTER_EMAIL")
        self.cmd(*cmd, success=False)

    def test_missing_denylist_stops_a_commit(self):
        self.stage("changed")
        self.env["PULSE_PAD_PRIVATE_TERMS_FILE"] = str(self.dir / "missing")
        self.git("commit", "-qm", "test: denylist unreadable", success=False)

    def test_real_push_scans_unreferenced_objects_and_remote_names(self):
        dest = self.dir / "sink.git"
        self.git("init", "-q", "--bare", str(dest))
        self.git("push", "-q", str(dest), "main")
        # Model a commit from a stale checkout. It has no local ref, so
        # pre-push must inspect the object id passed on the hook's stdin.
        self.env["GIT_AUTHOR_EMAIL"] = EXAMPLE
        oid = self.git("commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "test: old").stdout.strip()
        self.env.pop("GIT_AUTHOR_EMAIL")
        result = self.git("push", "-q", str(dest), oid.decode() + ":refs/heads/stale", success=False)
        self.assertIn(b"commit identity", result.stderr)
        result = self.git("push", "-q", str(dest), "HEAD:refs/heads/fixture." + "lan", success=False)
        self.assertIn(b"internal hostname", result.stderr)
        refs = self.git("-C", str(dest), "for-each-ref", "--format=%(refname)").stdout
        self.assertEqual(refs, b"refs/heads/main\n")


if __name__ == "__main__":
    unittest.main()
