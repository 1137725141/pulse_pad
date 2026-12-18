#!/usr/bin/env python3
"""Check the proposed commit message and the exact staged Git blobs. Print no values."""
import argparse
import getpass
import ipaddress
import os
from pathlib import Path
import re
import socket
import subprocess
import sys


RULES = {
    "key or token": r"(?<![A-Za-z0-9_])(?:gh[pousr]_|github_pat_|sk-(?:proj-)?|AIza|AKIA|ASIA|xox[baprs]-)[A-Za-z0-9_-]{8,}",
    "private key or certificate": r"-----BEGIN (?:[A-Z0-9 ]*PRIVATE KEY|CERTIFICATE(?: REQUEST)?)-----",
    "literal credential": r"""(?i)\b(?:api[_-]?key|access[_-]?token|auth[_-]?token|client[_-]?secret|gh_token|token|secret|password|passwd|authorization|cookie|set-cookie)\s*["']?\s*[:=]\s*["']?(?![\s$<{])(?:Bearer\s+|Basic\s+)?[A-Za-z0-9_./+~%-]{3,}""",
    "authorization value": r"(?i)\b(?:bearer|basic)[ \t]+[a-z0-9_+/.=-]{8,}",
    "SSH key": r"\bssh-(?:rsa|dss|ed25519) [A-Za-z0-9+/]{24,}",
    "URL userinfo": r"(?i)\b[a-z][a-z0-9+.-]*://[^/\s:@]+:[^/\s@]+@",
    "user home": r"(?i)(?:/(?:home|Users)/|[a-z]:[\\/]Users[\\/])[\w.-]+",
    "internal hostname": r"(?i)\b(?:[a-z0-9-]+\.)+(?:internal|intranet|corp|lan|local)\b",
    "SSH or proxy endpoint": r"""(?im)(?:^\s*(?:Host|HostName|ProxyJump)\s+|^\s*ssh\s+(?:[\w.-]+@)?|\bssh\s+[\w.-]+@|\b(?:https?|all|socks)_proxy\s*[:=]\s*["']?(?:[\w+.-]+://)?)[a-z0-9][\w.-]*(?::\d+)?""",
}
RULES = {key: re.compile(value) for key, value in RULES.items()}
EMAIL = re.compile(r"(?i)\b[\w.+-]+@[\w.-]+\.[a-z]{2,}\b")
DOMAIN = re.compile(r"(?i)\b(?:[a-z0-9-]+\.)+(?:com|net|org|io|cn|dev|cloud|biz|edu|tech)\b")
PUBLIC_DOMAINS = {"github.com", "api.github.com", "www.apple.com", "www.w3.org",
                  "www.adobe.com", "crates.io", "openfontlicense.org", "scripts.sil.org", "www.google.com"}
URL_HOST = re.compile(r"(?i)\b(?:https?|git|ssh|socks[45]h?)://(?:[^/\s@]+@)?([\w.-]+)")
SSH_REMOTE = re.compile(r"(?i)\bgit@([\w.-]+):")
GITHUB_NOREPLY = "81205153+1137725141@users.noreply.github.com"
IPV4 = re.compile(r"(?<![\w.])(?:[0-9]{1,3}\.){3}[0-9]{1,3}(?!\w|\.\w)")
IPV6 = re.compile(r"(?<![\w:])(?:[\da-fA-F]{0,4}:){2,7}[\da-fA-F]{0,4}(?![\w:])")
DOCUMENTATION_NETS = tuple(ipaddress.ip_network(s) for s in (
    "192.0.2.0/24", "198.51.100.0/24", "203.0.113.0/24", "2001:db8::/32",
))
FILE = re.compile(r"(?i)(?:\.env(?:\..*)?|.+\.(?:key|pem|p12|pfx|crt|cer)|id_(?:rsa|ed25519|dsa|ecdsa)|memos\.json|memo-history-.*\.json|(?:agent-)?traffic\.json|(?:vps|disk)-history\.json|config\.toml)")


def local_identifiers():
    names = [getpass.getuser(), socket.gethostname()]
    # These are common operating system accounts, also used in source code.
    return [s for s in names if s and s.lower() not in {"root", "runner", "user", "localhost"}]


def scan(text, private_terms=(), source=""):
    hits = {label for label, pattern in RULES.items() if pattern.search(text)}
    if any(re.search(r"(?<![\w-])" + re.escape(s) + r"(?![\w-])", text, re.I)
           for s in private_terms):
        hits.add("local identifier")
    # The GitHub noreply identity and the public GitHub SSH transport are intentional.
    public_text = text.replace(GITHUB_NOREPLY, "").replace("git@github.com", "")
    for pattern in (URL_HOST, SSH_REMOTE):
        if any(m[1].lower() not in PUBLIC_DOMAINS for m in pattern.finditer(text)):
            hits.add("unreviewed network endpoint")
    if EMAIL.search(public_text):
        hits.add("email")
    # Rust device-number methods and UI/model properties have domain-like spelling.
    if source.endswith(".rs"):
        public_text = re.sub(r"\b\w+\.dev\(\)", "", public_text)
    if source.endswith((".rs", ".slint")):
        public_text = re.sub(r"\b(?:self|root)\.net(?=\s+[=?]|[,;)])", "", public_text)
    if any(m[0].lower() not in PUBLIC_DOMAINS for m in DOMAIN.finditer(public_text)):
        hits.add("unreviewed domain")
    for pattern in (IPV4, IPV6):
        for match in pattern.finditer(text):
            try:
                addr = ipaddress.ip_address(match[0])
            except ValueError:
                continue
            if addr.is_unspecified or addr.is_loopback or any(addr in n for n in DOCUMENTATION_NETS):
                continue
            hits.add("IP address")
            break
    return hits


def blob_hits(data, terms, source=""):
    if b"\0" not in data:
        return scan(data.decode("utf-8", "replace"), terms, source)
    # Inspect printable strings and both common UTF-16 byte orders in assets.
    hits = set()
    for pattern, encoding in [(rb"[ -~]{4,}", "ascii"),
                              (rb"(?:[ -~]\x00){4,}", "utf-16-le"),
                              (rb"(?:\x00[ -~]){4,}", "utf-16-be")]:
        for match in re.finditer(pattern, data):
            hits.update(scan(match[0].decode(encoding), terms))
    return hits


def git(*args):
    return subprocess.check_output(["git", *args], stderr=subprocess.PIPE)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--message-file", required=True, type=Path)
    args = parser.parse_args()
    terms = local_identifiers()
    # An optional private denylist covers organization-specific names/SSH aliases.
    denylist = os.environ.get("PULSE_PAD_PRIVATE_TERMS_FILE")
    if denylist:
        terms.extend(v.strip() for v in Path(denylist).read_text().splitlines() if v.strip())
    problems = []

    def record(source, hits):
        if hits:
            problems.append(f"{source}: {', '.join(sorted(hits))}")

    record("commit message", blob_hits(args.message_file.read_bytes(), terms))
    paths = git("diff", "--cached", "--no-renames", "--name-only", "-z", "--diff-filter=ACMRT")
    for raw in paths.split(b"\0"):
        if not raw:
            continue
        name = os.fsdecode(raw)
        name_hits = scan(name, terms)
        if FILE.fullmatch(Path(name).name):
            name_hits.add("private data or credential filename")
        # Do not expose a sensitive filename in diagnostic output.
        source = "<redacted path>" if name_hits else name
        record(source, name_hits | blob_hits(git("cat-file", "blob", ":" + name), terms, name))

    for problem in problems:
        print(problem, file=sys.stderr)
    return int(bool(problems))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.CalledProcessError, UnicodeError):
        sys.exit("Public-repository check could not read its inputs. Commit blocked.")
