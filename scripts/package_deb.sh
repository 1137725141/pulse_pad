#!/usr/bin/env bash
# Build a root-owned package without invoking sudo or any maintainer scripts.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=${1:-target/release/pulse_pad}
out=${2:-target/installers}
version=$(cargo metadata --locked --offline --no-deps --format-version=1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')
python3 -B scripts/check_artifacts.py --kind elf "$binary"
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
root=$work/package
doc=$root/usr/share/doc/pulsepad
install -Dm755 "$binary" "$root/usr/bin/pulse_pad"
install -Dm644 assets/pulse_pad.svg "$root/usr/share/icons/hicolor/scalable/apps/pulse_pad.svg"
install -d "$root/usr/share/applications" "$root/DEBIAN" "$doc"
sed 's|@EXEC@|/usr/bin/pulse_pad|' assets/pulse_pad.desktop.in > "$root/usr/share/applications/pulse_pad.desktop"
install -m644 LICENSE THIRD_PARTY_NOTICES.md LICENSES/third-party.txt ui/assets/OFL.txt "$doc"
cat > "$doc/copyright" <<'EOF'
PulsePad — 1137725141 and contributors
Source: https://github.com/1137725141/pulse_pad
License: GPL-3.0-only (see LICENSE)
Third-party notices and terms: THIRD_PARTY_NOTICES.md, third-party.txt, OFL.txt
EOF
mkdir "$work/debian"
cp packaging/debian/control "$work/debian/control"
deps=$(cd "$work" && dpkg-shlibdeps -O -e"package/usr/bin/pulse_pad")
deps=${deps#shlibs:Depends=}
[[ $deps == *libc6* && $deps != *$'\n'* ]]
sed -n '/^Package: pulsepad/,$p' packaging/debian/control > "$root/DEBIAN/control"
cat >> "$root/DEBIAN/control" <<EOF
Version: $version
Maintainer: 1137725141 <81205153+1137725141@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $deps, libxkbcommon0, libx11-6, libxcb1, libxkbcommon-x11-0, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0
Recommends: pkexec | policykit-1, xdg-utils
EOF
chmod 644 "$root/DEBIAN/control" "$doc/copyright" "$root/usr/share/applications/pulse_pad.desktop"
find "$root" -type d -exec chmod 755 {} +
dest=$out/PulsePad-linux-amd64.deb
dpkg-deb --root-owner-group -Zxz -z6 --build "$root" "$dest"
python3 -B scripts/check_artifacts.py "$dest"
dpkg-deb --fsys-tarfile "$dest" | tar -xOf - ./usr/bin/pulse_pad | cmp - "$binary"
