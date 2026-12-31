#!/usr/bin/env python3
"""Reproduce the reviewed license index from Cargo's offline, locked package sources."""
import argparse
import collections
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import unquote
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
GPL = "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"
REV = "ad3bd6d2f930391e5840752a0f4514874821d5ea"
TARGETS = {"L": "x86_64-unknown-linux-gnu", "M": "aarch64-apple-darwin",
           "W": "x86_64-pc-windows-msvc"}
NOTICES = ROOT / "THIRD_PARTY_NOTICES.md"
TEXTS = ROOT / "LICENSES/third-party.txt"
REVIEW = ROOT / "LICENSES/review.json"
SUPPLEMENTS = ROOT / "LICENSES/supplements.txt"
# These are explicit choices for this reviewed graph. AND conditions survive.
CHOICES = {
    "Apache-2.0 AND MIT": "Apache-2.0 AND MIT",
    "Apache-2.0 AND ISC": "Apache-2.0 AND ISC",
    "(MIT OR Apache-2.0) AND Unicode-3.0": "MIT AND Unicode-3.0",
    "(MIT OR Apache-2.0) AND NCSA": "MIT AND NCSA",
    "CC0-1.0 OR Apache-2.0": "Apache-2.0",
    "Apache-2.0 OR BSL-1.0": "Apache-2.0",
    "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0":
        "GPL-3.0-only",
}
# Upstream workspaces with an omitted license file in the registry tarball.
SUPPLEMENT = {
    "borsh": "borsh-wit", "wit-bindgen-rt": "borsh-wit", "clipboard-win": "clipboard-win",
    "integer-sqrt": "integer-sqrt", "profiling": "profiling", "profiling-procmacros": "profiling",
    "skia-bindings": "rust-skia", "skia-safe": "rust-skia", "libfuzzer-sys": "LLVM",
    "image": "IJG-9a", "resvg": "Gaussian", "wasm-bindgen-futures": "MPL-2.0",
    "sctk-adwaita": "Cantarell", "winapi-i686-pc-windows-gnu": "winapi",
    "winapi-x86_64-pc-windows-gnu": "winapi", "zune-core": "zune", "zune-jpeg": "zune",
    "zune-inflate": "zune-inflate", "ndk": "ndk", "ndk-context": "ndk", "ndk-sys": "ndk",
    "simd_helpers": "simd_helpers", "drm-fourcc": "drm-fourcc",
}
STATUSES = {"PASS", "NOTICE", "REVIEW", "BLOCKED"}


def framework_binding(title):
    return title == "dispatch2 0.3.0" or bool(re.fullmatch(
        r"objc2-(?!encode )[a-z-]+ 0\.(2\.2|3\.1)", title))


def review_status(decisions, title, evidence):
    # A regenerated catalog must never confer approval on a new package,
    # version, usage, license choice or set of attribution texts.
    previous = [(status, items[title]) for status, items in decisions.items() if title in items]
    check(len(previous) <= 1, "Conflicting reviews for " + title)
    if previous:
        status, fingerprint = previous[0]
        check(status in STATUSES, "Invalid review status for " + title)
        if status == "BLOCKED" or fingerprint == evidence:
            return status
    return "REVIEW"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return sha256(data).hexdigest()


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--offline", "--locked", "--color", "never"],
                                   cwd=ROOT, stderr=subprocess.PIPE).decode()


def package_key(pkg):
    return (pkg["name"], pkg["version"], pkg["source"] is None)


def usage():
    """Union of target-side, host-side and dev dependency graphs across releases."""
    result = collections.defaultdict(dict)
    for code, target in TARGETS.items():
        for edges, role in (("normal,build,dev", "test"), ("normal,build", "build"),
                            ("normal,no-proc-macro", "runtime")):
            for line in cargo("tree", "--target", target, "--prefix", "none", "-e", edges).splitlines():
                match = re.match(r"^(\S+) v(\S+)", line)
                if match:
                    name, version = match.groups()
                    local = name == "pulse_pad" or (name == "softbuffer" and "https://" not in line)
                    result[name, version, local][code] = role
    return result


def normalized(text):
    return "\n".join(line.rstrip() for line in text.strip().splitlines())


def select(declared):
    if declared in CHOICES:
        return CHOICES[declared]
    choices = re.split(r"\s*(?: OR |/)\s*", declared)
    if len(choices) == 1:
        return declared
    check("MIT" in choices and " AND " not in declared, "Review new license alternatives")
    return "MIT"


def source_headers(root):
    """Extract the individual grants embedded in the reviewed C, Rust and ASM sources."""
    records = set()
    for path in root.rglob("*"):
        if path.suffix.lower() not in {".c", ".h", ".rs", ".s", ".asm"}:
            continue
        with path.open("rb") as file:
            text = file.read(8192).decode(errors="ignore")
        for block in re.findall(r"/\*[\s\S]*?\*/|^(?:(?://|;).*\n)+", text, re.M):
            if not re.search(r"(?i)permission (?:to use|is hereby granted)|redistribution and use", block):
                continue
            notice = re.sub(r"^(?://|/\*|[;*]| \*) ?", "", block, flags=re.M)
            notice = notice.split("-- About")[0].strip("/* \n")
            check("copyright" in notice.lower(), "Incomplete source attribution")
            records.add(normalized(notice))
    check(records, "Missing embedded copyright notices")
    yield from sorted(records)


def extra_notices(root, name, extras):
    if name in {"color_quant", "fontdue", "futures-channel", "image", "input-sys",
                "libm", "memoffset", "minimal-lexical", "num-bigint", "qoi", "rav1e",
                "rustls-webpki", "untrusted", "xkbcommon"}:
        yield from source_headers(root)
    if name == "libm":
        yield (root / "src/math/cbrt.rs").read_text().split("\n\n")[0]
    if name == "fontdue":
        yield (root / "licenses/rust-lang/libm").read_text()
        yield "Copyright 2016 The xi-editor Authors.\n" + (root / "licenses/xi-editor/xi-unicode").read_text()
    if name == "sctk-adwaita":
        yield extras["MPL-2.0"]
    if name == "drm-fourcc":
        yield extras["Linux DRM"]
    if name == "wasm-bindgen-futures":
        yield (root / "src/task/wait_async_polyfill.rs").read_text().split("*/")[0] + "*/"
    if name in {"winit", "cursor-icon"}:
        file = "src/keyboard.rs" if name == "winit" else "src/lib.rs"
        header = (root / file).read_text().split("// This file contains ", 1)[1]
        notice, end, _ = header.partition("END OF W3C SHORT NOTICE")
        check(end, "Missing W3C notice")
        yield "This file contains " + re.sub(r"^// ?", "", notice + end, flags=re.M)
    if name == "winit":
        yield (root / "docs/res/ATTRIBUTION.md").read_text()
        yield extras["CC-BY-SA-4.0"]
    if name == "ring":
        copyrights = set()
        for folder in ["src", "crypto", "include", "third_party"]:
            for path in (root / folder).rglob("*"):
                if path.suffix in {".rs", ".h", ".pl", ".c", ".S", ".asm"}:
                    for line in path.read_text(errors="replace").splitlines()[:24]:
                        if re.search(r"Copyright.*\d{4}", line, re.I):
                            copyrights.add(line.strip(" #/*;"))
        yield "\n".join(sorted(copyrights))
    if name in {"wayland-protocols", "wayland-protocols-plasma", "wayland-backend",
                "wayland-protocols-wlr"}:
        # Generated bindings also have per-protocol license and author blocks.
        records = set()
        for path in sorted(root.rglob("*.xml")):
            for node in ET.parse(path).iter("copyright"):
                if node.text:
                    records.add(normalized(node.text))
        yield from sorted(records)
        if name == "wayland-protocols-plasma":
            yield extras["Weston"]


def texts(pkg, chosen, extras, apache, mit):
    root = Path(pkg["manifest_path"]).parent
    name = pkg["name"]
    candidates = sorted(p for p in root.iterdir() if p.is_file()
                        and re.match(r"(?i)^(licen[cs]e|copyright|copying|notice|authors|patents)", p.name))
    if (root / "LICENSES").is_dir():
        candidates.extend(sorted((root / "LICENSES").glob("*.txt")))
    for directory in ("third_party/fiat", "src/polyfill/once_cell", "src/unicode_tables",
                      "src/spin", "docs", "scripts/ms-use", "protocols", "plasma-wayland-protocols/LICENSES"):
        folder = root / directory
        if folder.is_dir():
            candidates.extend(sorted(path for path in folder.iterdir() if path.is_file()
                                     and (directory.endswith("LICENSES") or
                                          re.match("(?i)^(license|copying)", path.name))))
    for path in candidates:
        title = path.name.lower()
        if "gpl-3.0-only" in title:
            continue  # the full GPL is the root LICENSE
        if title.startswith("licenseref-slint-"):
            continue
        if title.startswith(("license-apache", "license-zlib", "license-boost", "license-0bsd",
                             "license-cc0", "license-isc", "license-bsd")):
            if "MIT" in chosen and name not in {"dpi", "android-activity"}:
                continue
        encoding = "cp1252" if (name, title) == ("rav1e", "patents") else "utf-8"
        yield path.read_text(encoding=encoding)
    if name.startswith("lyon_"):
        yield extras["lyon"]
    if name in SUPPLEMENT:
        yield extras[SUPPLEMENT[name]]
    if name.startswith("objc") or name in {"block2", "dispatch2"}:
        yield extras["objc2-MIT"]
        yield extras["objc2-SDKs"]
    if name == "objc2" and pkg["version"] == "0.6.1":
        yield extras["Rust-apple"]
        yield extras["objrs"]
    if "Apache-2.0" in chosen:
        yield apache
    if name == "dispatch":
        check(pkg["version"] == "0.2.0" and chosen == "MIT" and
              [a.partition("<")[0].strip() for a in pkg["authors"]] == ["Steven Sheldon"],
              "Review dispatch attribution")
        yield extras["objc2-MIT"]
    if name in {"siphasher",
                "zune-core", "zune-inflate", "zune-jpeg", "const-field-offset-macro"}:
        authors = ", ".join(filter(None, (a.partition("<")[0].strip() for a in pkg["authors"])))
        # Some members have only the upstream workspace copyright above.
        yield f"Cargo author credit · {authors}\n\n{mit}" if authors else mit
    if name == "drm-fourcc":
        yield "Cargo author credit · " + ", ".join(a.partition("<")[0].strip() for a in pkg["authors"])
    if name.startswith(("i-slint-", "vtable", "const-field-offset")) or name in {
            "slint", "slint-build", "slint-macros"}:
        library = next(Path(t["src_path"]) for t in pkg["targets"]
                       if t["kind"][0] in ("lib", "proc-macro"))
        credit = next(line.removeprefix("// ") for line in library.read_text().splitlines()[:5]
                      if "Copyright © SixtyFPS GmbH" in line)
        yield credit
    if name == "i-slint-compiler":
        yield extras["CC-BY-SA-4.0"]
        yield extras["Fluent"]
    yield from extra_notices(root, name, extras)


def licensed_assets():
    if (ROOT / ".git").exists():
        files = subprocess.check_output(
            ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
            cwd=ROOT, stderr=subprocess.PIPE).decode().split("\0")
    else:
        files = (path.relative_to(ROOT).as_posix() for folder in ROOT.iterdir()
                 if folder.name not in {"target", "vendor"}
                 for path in (folder.rglob("*") if folder.is_dir() else [folder]) if path.is_file())
    extensions = {".png", ".jpg", ".webp", ".svg", ".ico", ".icns", ".gif", ".ttf", ".woff",
                  ".otf", ".ttc", ".a8", ".sdf", ".woff2", ".jpeg", ".avif", ".bmp"}
    return {name: digest((ROOT / name).read_bytes()) for name in files
            if name.startswith(("assets/", "ui/assets/", "docs/images/"))
            or Path(name).suffix.lower() in extensions}


def build(reviewed):
    metadata = json.loads(cargo("metadata", "--format-version", "1"))
    packages = sorted(metadata["packages"], key=package_key)
    project, = [p for p in packages if p["name"] == "pulse_pad"]
    check(project["license"] == "GPL-3.0-only", "Wrong project license")
    check(project["repository"] == "https://github.com/1137725141/pulse_pad", "Unexpected project URL")
    check(digest((ROOT / "LICENSE").read_bytes()) == GPL, "GNU GPLv3 text changed")
    check({p["name"] for p in packages if p["source"] is None} == {"pulse_pad", "softbuffer"},
          "Review new local dependency")
    sources = [p["source"] for p in packages if (p["source"] or "").startswith("git+")]
    check(sources == [f"git+https://github.com/rust-windowing/softbuffer?rev={REV}#{REV}"],
          "Review Git dependency")
    check(REV in (ROOT / "crates/softbuffer/README.md").read_text(), "Missing patch record")
    for pkg in packages:
        if pkg["name"] == "softbuffer" and pkg["source"]:
            for file in ("LICENSE-MIT", "LICENSE-APACHE"):
                upstream = (Path(pkg["manifest_path"]).parent / file).read_bytes()
                local = (ROOT / "crates/softbuffer" / file).read_bytes()
                # The pinned MIT file in vendor ends with one extra blank line.
                check(upstream == local + (b"\n" if file == "LICENSE-MIT" else b""),
                      "Wrong upstream softbuffer notice")
    extras = dict(re.findall(r"^===== (.+?) =====\n(.*?)(?=\n===== |\Z)",
                             SUPPLEMENTS.read_text(), re.M | re.S))
    apache = next(Path(p["manifest_path"]).with_name("LICENSE").read_text()
                  for p in packages if p["name"] == "winit")
    mit = (ROOT / "crates/softbuffer/LICENSE-MIT").read_text().split("\n\n", 1)[1]
    graph = usage()
    check(set(graph) <= set(map(package_key, packages)), "Unexpected Cargo tree output")
    direct = {dep["pkg"] for n in metadata["resolve"]["nodes"] if n["id"] == project["id"]
              for dep in n["deps"]}
    roles = collections.Counter()
    by_license = collections.Counter()
    normal = collections.Counter()
    direct_kinds = collections.Counter()
    statuses = collections.Counter()
    components = collections.defaultdict(dict)
    rows, documents = [], {}
    records = []
    for pkg in packages:
        if pkg == project:
            continue
        name, version, local = package_key(pkg)
        scope = graph.get(package_key(pkg), {})
        normal.update(code for code, role in scope.items() if role == "runtime")
        flags = "".join(k if v == "runtime" else k.lower() if v == "build" else k + "*"
                        for k, v in sorted(scope.items())) or "-"
        role = next((r for r in ("runtime", "build", "test") if r in scope.values()), "inactive")
        roles[role] += 1
        if pkg["id"] in direct:
            direct_kinds[role] += 1
        title = f"{name} {version}"
        declared = pkg["license"]
        check(declared, f"Missing license for {title}")
        chosen = select(declared)
        if local:
            title += " adapter"
            url = "crates/softbuffer/README.md"
        elif name == "softbuffer":
            url = "https://github.com/rust-windowing/softbuffer/tree/" + REV
        else:
            url = pkg["repository"] or pkg["homepage"] or f"https://crates.io/crates/{name}/{version}"
            url = url.removesuffix(".git").replace("http://github.com/", "https://github.com/")
            check(re.fullmatch(r"https://[A-Za-z0-9._/-]+", url), "Review package URL for " + title)
        ids = []
        for body in texts(pkg, chosen, extras, apache, mit):
            body = normalized(body)
            if not body:
                continue
            ref = digest(body.encode())[:12]
            check(documents.setdefault(ref, body) == body, "Notice identifier conflict")
            if ref not in ids:
                ids.append(ref)
        check(ids, "Missing notice for " + title)
        if "MIT" in chosen:
            check(any("permission is hereby granted" in documents[doc].lower() for doc in ids),
                  "Incomplete MIT notice for " + title)
        if "GPL-3.0-only" in chosen:
            ids.insert(0, "GPL")
        use = ("direct " if pkg["id"] in direct else "") + flags
        record = (title, url, use, declared, chosen, ids)
        evidence = digest(json.dumps(record).encode())
        status = review_status(reviewed["inventory"]["components"], title, evidence)
        components[status][title] = evidence
        statuses[status] += 1
        by_license[chosen] += 1
        rows.append(f"| [{title}]({url}) | {use} | {declared} | {chosen} | {' '.join(ids)} | {status} |")
        records.append((*record, status))
    bundle = "\n\n".join(f"===== {k} =====\n{body}" for k, body in sorted(documents.items())) + "\n"
    notices = (ROOT / "LICENSES/header.md").read_text().rstrip() + "\n\n"
    notices += "| Component | Scope | Declared | Selected | Text IDs | Review |\n"
    notices += "| --- | --- | --- | --- | --- | --- |\n" + "\n".join(rows) + "\n"
    lock = re.sub(rb'(name = "pulse_pad"\nversion = ")[^"]+', rb'\1', (ROOT / "Cargo.lock").read_bytes())
    adapter = ROOT / "crates/softbuffer"
    patch = {path.relative_to(adapter).as_posix(): digest(path.read_bytes())
             for path in [adapter / "Cargo.toml", adapter / "README.md", *(adapter / "src").rglob("*.rs")]}
    summary = {"lock": digest(lock), "evidence": digest(json.dumps(records).encode()),
               "components": dict(components), "adapter": patch,
               "supplements": digest(SUPPLEMENTS.read_bytes()), "assets": licensed_assets(),
               "roles": dict(roles), "direct": dict(direct_kinds), "runtime_by_target": dict(normal),
               "by_license": dict(by_license), "status": dict(statuses)}
    return notices, bundle, summary


def heading_ids(path):
    ids = set()
    for heading in re.findall(r"^#{1,6} (.+)$", path.read_text(), re.M):
        slug = re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")
        candidate = slug
        duplicate = 0
        while candidate in ids:
            duplicate += 1
            candidate = f"{slug}-{duplicate}"
        ids.add(candidate)
    return ids


def readmes():
    files = [ROOT / "README.md", *sorted((ROOT / "docs").glob("README.*.md"))]
    check(len(files) == 8, "Check README language set")
    for file in files:
        text = file.read_text()
        for doc in ["LICENSE", "THIRD_PARTY_NOTICES.md", "docs/licensing.md"]:
            relative = doc if file.parent == ROOT else doc.removeprefix("docs/") if "/" in doc else "../" + doc
            check(f"]({relative})" in text and (file.parent / relative).is_file(),
                  f"Missing {doc} in {file.name}")
        for link in re.findall(r'\]\(([^)]+)\)|(?:src|href)="([^"]+)"', text):
            path, _, anchor = unquote(link[0] or link[1]).partition("#")
            if "://" in path:
                continue
            target = file.parent / path if path else file
            check(target.is_file(), f"Broken local link in {file.name}: {path}")
            if anchor:
                check(anchor in heading_ids(target), f"Broken heading link in {file.name}: {anchor}")
        repo = "1137725141/pulse_pad"
        for marker in ["GPL-3.0-only", "actions/workflows/ci.yml/badge.svg",
                       f"github/stars/{repo}?style=flat)](https://github.com/{repo})",
                       f"github/v/release/{repo})](https://github.com/{repo}/releases/latest)", "Mini"]:
            check(marker in text, f"Missing {marker} in {file.name}")


def validate_review(summary, reviewed, release):
    check(reviewed["inventory"] == summary, "Dependency or resource changed. Manual review required.")
    check(set(reviewed["origins"]) == set(summary["assets"]), "Record all asset origins")
    check(all(item["source"].strip() and item["status"] in STATUSES
              for item in reviewed["origins"].values()), "Missing attribution or status")
    check(re.fullmatch("[0-9a-f]{64}", reviewed["vendor"]), "Missing vendor inventory")
    assets = collections.Counter(item["status"] for item in reviewed["origins"].values())
    notices = summary.get("components", {}).get("NOTICE", {})
    check(len(notices) == summary["status"].get("NOTICE", 0) and
          all(framework_binding(title) or title in {"dispatch 0.2.0", "resvg 0.45.1"}
              for title in notices), "Undocumented distribution decision")
    if release:
        check(set(assets) == {"PASS"} and "PASS" in summary["status"] and
              set(summary["status"]) <= {"PASS", "NOTICE"},
              "Release requires resolution of the recorded license reviews. "
              f"Components: {summary['status']}. Assets: {dict(assets)}. See docs/licensing.md.")
    return dict(assets)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--generate", action="store_true",
                        help="refresh the index and text bundle for manual review")
    action.add_argument("--release", action="store_true",
                        help="require resolution of distribution reviews before publishing")
    args = parser.parse_args()
    reviewed = json.loads(REVIEW.read_text())
    notices, bundle, summary = build(reviewed)
    if args.generate:
        NOTICES.write_text(notices)
        TEXTS.write_text(bundle)
        print("Generated notices. Review provenance, terms and the inventory before accepting changes.")
        print(json.dumps(summary, indent=2, sort_keys=True))
        return
    check(NOTICES.read_text() == notices and TEXTS.read_text() == bundle, "Regenerate third-party notices")
    assets = validate_review(summary, reviewed, args.release)
    readmes()
    print("Verified locked graph and notice contents.", summary["roles"], summary["status"])
    print("Asset review:", assets)
    if set(assets) != {"PASS"} or set(summary["status"]) - {"PASS", "NOTICE"}:
        print("Manual review remains. See docs/licensing.md.")


if __name__ == "__main__":
    try:
        main()
    except (subprocess.CalledProcessError, OSError):
        sys.exit("Cannot read required license evidence. Run cargo fetch --locked first.")
    except ValueError as error:
        sys.exit(str(error))
