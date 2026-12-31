#!/usr/bin/env python3
"""Check the index and Git identities, or all reachable history. Never print matched values."""
import argparse
from hashlib import sha256
import ipaddress
import os
from pathlib import Path
import re
import subprocess
import sys

from check_artifacts import path_hits as binary_path_hits, private_terms


RULES = {
    "key or token": r"(?<![A-Za-z0-9_])(?:gh[pousr]_|github_pat_|glpat-|npm_|pypi-|sk-(?:proj-)?|AIza|AKIA|ASIA|xox[baprs]-)[A-Za-z0-9_-]{8,}",
    "private key or certificate": r"-----BEGIN (?:[A-Z0-9 ]*PRIVATE KEY|CERTIFICATE(?: REQUEST)?)-----",
    "literal credential": r"""(?i)\b(?:api[_-]?key|access[_-]?token|auth[_-]?token|client[_-]?secret|private[_-]?key|refresh[_-]?token|secret[_-]?key|pulse_pad_agent_token|gh_token|token|secret|password|passwd|authorization|cookie|set-cookie)\s*["']?\s*[:=]\s*["']?(?![\s$<{])(?:Bearer\s+|Basic\s+)?[A-Za-z0-9_./+~%-]{3,}""",
    "authorization value": r"(?i)\b(?:bearer|basic)[ \t]+[a-z0-9_+/.=-]{8,}",
    "SSH key": r"\bssh-(?:rsa|dss|ed25519) [A-Za-z0-9+/]{24,}",
    "URL userinfo": r"(?i)\b[a-z][a-z0-9+.-]*://[^/\s:@]+:[^/\s@]+@",
    "VPS configuration": r"""(?im)^\s*(?:public_address|token_file|proxy_url|ssh_host)\s*[:=]\s*["'](?![<{$]|fixture["'])[^"']+["']""",
    "user home": r"(?i)(?:/(?:home|Users)/|[a-z]:[\\/]+(?:Users|Documents and Settings)[\\/]+)[\w.-]+",
    "internal hostname": r"(?i)\b(?:[a-z0-9-]+\.)+(?:internal|intranet|corp|lan|local)\b",
    "SSH or proxy endpoint": r"""(?im)(?:^\s*(?:Host|HostName|ProxyJump)\s+|^\s*ssh\s+(?:[\w.-]+@)?|\bssh\s+[\w.-]+@|\b(?:https?|all|socks)_proxy\s*[:=]\s*["']?(?:[\w+.-]+://)?)[a-z0-9][\w.-]*(?::\d+)?""",
}
RULES = {key: re.compile(value) for key, value in RULES.items()}
EMAIL = re.compile(r"(?i)\b[\w.+-]+@[\w.-]+\.[a-z]{2,}\b")
DOMAIN = re.compile(r"(?i)\b(?:[a-z0-9-]+\.)+(?:com|net|org|io|cn|dev|cloud|biz|edu|tech|xyz|top|co|cc|ai|info|site|online|vip|pro|hk|sg|uk|us|de|jp|ru|work)\b")
PUBLIC_DOMAINS = {"github.com", "api.github.com", "release-assets.githubusercontent.com",
                  "objects.githubusercontent.com", "www.apple.com", "www.w3.org",
                  "gitlab.com", "www.mozilla.org",
                  "slint.dev", "img.shields.io", "www.gnu.org", "www.apache.org",
                  "www.adobe.com", "crates.io", "openfontlicense.org", "scripts.sil.org", "www.google.com"}
URL_HOST = re.compile(r"(?i)\b(?:https?|git|ssh|ftp|socks[45]h?)://(?:[^/\s@]+@)?(\[[0-9a-f:.]+\]|[\w.-]+)")
SSH_REMOTE = re.compile(r"(?i)\bgit@([\w.-]+):")
MAINTAINER = "1137725141"
GITHUB_NOREPLY = "81205153+1137725141@users.noreply.github.com"
IPV4 = re.compile(r"(?<![a-zA-Z0-9_.])(?:[0-9]{1,3}\.){3}[0-9]{1,3}(?![a-zA-Z0-9_]|\.[a-zA-Z0-9_])")
IPV6 = re.compile(r"(?<![\w:])(?:[\da-fA-F]{0,4}:){2,7}(?:(?:\d{1,3}\.){3}\d{1,3}|[\da-fA-F]{0,4})(?![\w:])")
DOCUMENTATION_NETS = tuple(ipaddress.ip_network(s) for s in (
    "192.0.2.0/24", "198.51.100.0/24", "203.0.113.0/24", "2001:db8::/32",
))
FILE = re.compile(
    r"(?i)(?:\.env(?:rc|\..*)?|\.netrc|\.npmrc|.+\.(?:key|pem|ppk|p8|p12|pfx|crt|cer)"
    r"|id_(?:rsa|ed25519|dsa|ecdsa)(?:\.pub)?|(?:.+\.)?(?:token|bundle)|tokens?\.txt"
    r"|credentials(?:\..*)?|(?:vps|remote[_-]?hosts|secrets?|auth)\.(?:json|toml|ya?ml)"
    r"|memos\.json|memo-history-.*\.json|(?:agent-)?traffic\.json|(?:vps|disk)-history\.json"
    r"|config\.toml|\.pulse_pad-.*\.tmp)(?:\.(?:bak|backup|orig|old|tmp)|~)?")


def public_endpoint(host):
    host = host.lower().strip("[]")
    if host in PUBLIC_DOMAINS or host == "localhost":
        return True
    try:
        return allowed_ip(ipaddress.ip_address(host))
    except ValueError:
        return False


def allowed_ip(addr):
    addr = getattr(addr, "ipv4_mapped", None) or addr
    return addr.is_unspecified or addr.is_loopback or any(addr in n for n in DOCUMENTATION_NETS)


def scan(text, private_terms=(), source=""):
    # Keep the exact historical desktop quoting fixture, including the space.
    if source in ("src/desktop.rs", "src/platform/linux.rs"):
        text = re.sub(r"/home/" r"Test User/100%{1,2}/\.local/bin/pulse_pad", "<fixture>", text)
    hits = {label for label, pattern in RULES.items() if pattern.search(text)}
    if any(re.search(r"(?<![\w-])" + re.escape(s) + r"(?![\w-])", text, re.I)
           for s in private_terms):
        hits.add("local identifier")
    # The GitHub noreply identity and the public GitHub SSH transport are intentional.
    public_text = re.sub(r"(?<![\w.+-])" + re.escape(GITHUB_NOREPLY) + r"(?![\w.-])", "", text)
    public_text = re.sub(r"(?<![\w.+-])git@github\.com(?![\w.-])", "", public_text)
    for pattern in (URL_HOST, SSH_REMOTE):
        if any(not public_endpoint(m[1]) for m in pattern.finditer(text)):
            hits.add("unreviewed network endpoint")
    # Also cover user-entered host:port values without a scheme. A generic
    # "url" outside a remote-host config can be an unrelated code identifier.
    if "[[remote_hosts]]" in text:
        for endpoint in re.findall(r"""(?im)^\s*url\s*=\s*["']([^"']+)["']""", text):
            host = endpoint.split("://", 1)[-1].split("/", 1)[0]
            host = host.split("]", 1)[0][1:] if host.startswith("[") else host.split(":", 1)[0]
            if not host.startswith(("<", "{", "$")) and not public_endpoint(host):
                hits.add("VPS configuration")
    if EMAIL.search(public_text):
        hits.add("email")
    # Rust device-number methods and UI/model properties have domain-like spelling.
    if source.endswith(".rs"):
        public_text = re.sub(r"\b\w+\.(?:dev|top)\(", "(", public_text)
        public_text = re.sub(r"\b(?:link\.work|clock\.work|self\.online|outer\.top)\b(?=[ ,;])", "", public_text)
    if source.endswith((".rs", ".slint")):
        public_text = re.sub(r"\b(?:self|root)\.net(?=\s+[=?]|[,;):]|\.update\()", "", public_text)
    if source.endswith(".slint"):
        public_text = re.sub(r"\b(?:root\.info|Inspection\.process\.info|glass\.top|root\.chart\.top|root\.clock\.work|root\.online)\b(?=[.,; ])", "", public_text)
    if any(m[0].lower() not in PUBLIC_DOMAINS for m in DOMAIN.finditer(public_text)):
        hits.add("unreviewed domain")
    for pattern in (IPV4, IPV6):
        for match in pattern.finditer(text):
            try:
                addr = ipaddress.ip_address(match[0])
            except ValueError:
                continue
            if allowed_ip(addr):
                continue
            hits.add("IP address")
            break
    return hits


# Reviewed byte collisions in TrueType glyf outlines and A8 alpha masks.
# Bind every finding to the full content hash, string offset and rule. A
# single byte change, including appended text, requires a fresh review.
GLYPH_COLLISIONS = {
    "45b1302bd953b919c82c5c26fff8d115ef87178889179a1963d03ef0cfa01ac8":
        ("IP address", {22550, 22793, 33794, 34045}),
    "4100c1f885e643055fb315d3ed482b28dc6730f90c48ce5af7d21877a62adf97":
        ("IP address", {31066, 31317}),
    "8deaaf970ba0df8ec5f598ad246d194b9101f8c7c102d6def75971ab956c0991":
        ("IP address", {22150, 22401, 41452, 41471}),
    "fffc8fd88a1a4b6e88b2111adcebb7b396d03c47467d7c0062733f73f6d3399e":
        ("unreviewed domain", {3402203}),
    "365248e8526c21a8555d9fe88ec76d01aa6a0ba56b1367ff94989e25cd145f30":
        ("unreviewed domain", {3402121}),
}


# Public author contacts and links are part of verbatim legal notices. Bind
# exemptions to both the exact path and the reviewed bytes, including in Git
# history. Append reviewed digests on updates so older notices remain verifiable.
# Never exempt paths, local identifiers, addresses, keys or secrets.
LEGAL_NOTICES = {
    "LICENSE": {"3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"},
    "LICENSES/supplements.txt": {
        "d79cfad154eb5b901ecbf2332be202cf190df0d0c63ebc50979157c7af97eda2",
        "18406b36134ce01cf69ff9cf4e4f10fc457ea07c6434de89312b648c53ae15e6",
    },
    "LICENSES/third-party.txt": {
        "076d9d0ce2c002829b3e7be4659cace3483dd0fb1e2e7b1b9245d73c5b4230b7",
        "b325d4d87cea9dbc24b1528121a52c6049755d3d2df6647b0fc823503800299f",
    },
    "THIRD_PARTY_NOTICES.md": {
        "440257d0a71f4c2b868852bdac53902a6abe597e771571f939e06ab91e414b89",
        "b00fca9827bba1a2f45cc1799ea9050cb2e46d098626a2485e2b03e2562087c3",
        "f662f1962f32e21d7bcf659d41c26d7363a7bee3b373bff1172331297aa76fad",
    },
}


def blob_hits(data, terms, source=""):
    if b"\0" not in data:
        hits = scan(data.decode("utf-8", "replace"), terms, source)
        if source in LEGAL_NOTICES and sha256(data).hexdigest() in LEGAL_NOTICES[source]:
            if source == "LICENSE":
                # The FSF URL and the two-word heading in section 2.
                hits.difference_update({"authorization value", "unreviewed domain",
                                        "unreviewed network endpoint"})
            elif source == "THIRD_PARTY_NOTICES.md":
                hits.difference_update({"unreviewed domain", "unreviewed network endpoint"})
            else:
                hits.difference_update({"email", "unreviewed domain", "unreviewed network endpoint"})
        return hits
    # Inspect printable strings and both common UTF-16 byte orders in assets.
    hits = binary_path_hits(data, terms)
    # A compressed metadata field may contain arbitrary private text, even
    # when no printable strings are present. Screenshots need no such chunks.
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        pos = 8
        while pos < len(data):
            size = int.from_bytes(data[pos:pos + 4], "big")
            if data[pos + 4:pos + 8] in {b"eXIf", b"tEXt", b"zTXt", b"iTXt"}:
                hits.add("image metadata")
            pos += size + 12
        if pos != len(data):
            hits.add("invalid image container")
    reviewed = GLYPH_COLLISIONS.get(sha256(data).hexdigest())
    for pattern, encoding in [(rb"[ -~]{4,}", "ascii"),
                              (rb"(?:[ -~]\x00){4,}", "utf-16-le"),
                              (rb"(?:\x00[ -~]){4,}", "utf-16-be")]:
        for match in re.finditer(pattern, data):
            found = scan(match[0].decode(encoding), terms)
            if reviewed and encoding == "ascii" and match.start() in reviewed[1]:
                found.discard(reviewed[0])
            hits.update(found)
    return hits


def git(*args):
    return subprocess.check_output(["git", *args], stderr=subprocess.PIPE,
                                   env=dict(os.environ, GIT_NO_REPLACE_OBJECTS="1"))


def check_identity():
    for key, value in (("user.name", MAINTAINER), ("user.email", GITHUB_NOREPLY)):
        if git("config", "--local", "--get-all", key).splitlines() != [value.encode()]:
            raise ValueError("local identity")
    for name in ("GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"):
        if not verified(git("var", name).rstrip(b"\n")):
            raise ValueError("effective identity")


def verified(identity):
    exact = f"{MAINTAINER} <{GITHUB_NOREPLY}>".encode()
    return re.fullmatch(re.escape(exact) + rb" \d+ [+-]\d{4}", identity) is not None


def path_hits(name, data, terms):
    hits = scan(name, terms)
    path = Path(name)
    # The sole historical Cargo config contains just a job limit.
    cargo_jobs = name == ".cargo/config.toml" and data == b"[build]\njobs = 2\n"
    if (FILE.fullmatch(path.name) and not cargo_jobs) or any(
            p.lower() in {".ssh", ".gnupg", ".aws", ".kube", "privacy-migration"} for p in path.parts):
        hits.add("private data or credential filename")
    return hits | blob_hits(data, terms, name)


def staged(message_file, terms, record):
    check_identity()
    if message_file:
        record("commit message", blob_hits(message_file.read_bytes(), terms))
    paths = git("diff", "--cached", "--no-renames", "--name-only", "-z", "--diff-filter=ACMRT")
    for i, raw in enumerate(paths.split(b"\0")[:-1], 1):
        name = raw.decode()
        data = git("cat-file", "blob", ":" + name)
        record(f"staged file {i}", path_hits(name, data, terms))


def history(terms, record, tips=()):
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        raise ValueError("incomplete history")
    refs = git("for-each-ref", "--format=%(objectname) %(refname)").splitlines()
    tags = 0
    objects = set(tips)
    for row in refs:
        oid, ref = row.split(b" ", 1)
        record("ref " + oid[:12].decode(), scan(ref.decode(), terms))
        if ref.startswith(b"refs/tags/"):
            tags += 1
        objects.add(oid.decode())
    for oid in objects:
        while git("cat-file", "-t", oid).strip() == b"tag":
            tag, message = git("cat-file", "tag", oid).split(b"\n\n", 1)
            taggers = [r[7:] for r in tag.splitlines() if r.startswith(b"tagger ")]
            if len(taggers) != 1 or not verified(taggers[0]):
                record("tag " + oid[:12], {"tagger identity"})
            record("tag " + oid[:12], blob_hits(message, terms) | scan(tag.decode(), terms))
            oid = tag.splitlines()[0].split()[1].decode()
        if git("cat-file", "-t", oid).strip() != b"commit":
            raise ValueError("non-commit reference")

    commits = git("rev-list", "--all", "HEAD", *tips).splitlines()
    seen = set()
    for sha in commits:
        commit = sha.decode()
        headers, message = git("cat-file", "commit", commit).split(b"\n\n", 1)
        for field in (b"author ", b"committer "):
            lines = [r[len(field):] for r in headers.splitlines() if r.startswith(field)]
            if len(lines) != 1 or not verified(lines[0]):
                record(commit[:12], {"commit identity"})
        record(commit[:12], blob_hits(message, terms) | scan(headers.decode(), terms))
        for entry in git("ls-tree", "-rz", commit).split(b"\0")[:-1]:
            meta, name = entry.split(b"\t", 1)
            _, kind, oid = meta.split()
            if kind != b"blob":
                raise ValueError("opaque tree entry")
            if (name, oid) in seen:
                continue
            seen.add((name, oid))
            data = git("cat-file", "blob", oid.decode())
            record(f"{commit[:12]} blob {oid[:12].decode()}", path_hits(name.decode(), data, terms))
    print(f"Checked {len(commits)} commits, {tags} tags and "
          f"{len({oid for _, oid in seen})} distinct blobs.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--message-file", type=Path)
    mode.add_argument("--history", action="store_true")
    mode.add_argument("--pre-push", action="store_true")
    args = parser.parse_args()
    terms = private_terms()
    problems = []

    def record(source, hits):
        if hits:
            problems.append(f"{source}: {', '.join(sorted(hits))}")

    if args.pre_push:
        check_identity()
        tips = []
        for row in sys.stdin.buffer:
            local, oid, remote, _ = row.split()
            if not re.fullmatch(rb"[0-9a-f]{40,64}", oid):
                raise ValueError("invalid object id")
            record("pushed ref", scan(remote.decode(), terms) | scan(local.decode(), terms))
            if oid.strip(b"0"):
                tips.append(oid.decode())
        history(terms, record, tips)
    elif args.history:
        history(terms, record)
    else:
        staged(args.message_file, terms, record)
    for problem in problems:
        print(problem, file=sys.stderr)
    return int(bool(problems))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.CalledProcessError, ValueError, IndexError):
        sys.exit("Cannot verify Git inputs or repository identity. Operation blocked.")
