#!/usr/bin/env bash
# Usage: scripts/package_macos_app.sh [arm64-executable [output-directory]]
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin ]] || { echo "App packaging requires macOS." >&2; exit 1; }
if [[ $# -eq 0 ]]; then
    cargo build --locked --release -j 2 --target aarch64-apple-darwin
fi
binary=${1:-target/aarch64-apple-darwin/release/pulse_pad}
out=${2:-target/macos}
[[ $(lipo -archs "$binary") == arm64 ]]
# A fresh Mac must be able to launch without Homebrew or developer libraries.
otool -L "$binary" | awk 'NR > 1 && $1 !~ /^\/(System\/Library|usr\/lib)\// { print "Non-system dependency:", $1; bad=1 } END { exit bad }'
mkdir -p "$out"
work=$(mktemp -d "$out/.package.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
app="$work/PulsePad.app"
icons="$work/AppIcon.iconset"
mkdir -p "$icons" "$app/Contents/MacOS" "$app/Contents/Resources"
rsvg-convert --width 1024 --height 1024 --output "$work/icon.png" assets/pulse_pad.svg
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        [[ $scale == 1 ]] || suffix="@2x"
        px=$((size * scale))
        sips -z "$px" "$px" "$work/icon.png" --out "$icons/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/AppIcon.icns"
install -m 755 "$binary" "$app/Contents/MacOS/pulse_pad"
version=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "pulse_pad"))')
python3 - "$app/Contents/Info.plist" "$version" <<'PY'
import plistlib, re, sys
with open(sys.argv[1], "wb") as f:
    plistlib.dump(dict(CFBundleIdentifier="com.pulsepad.app", CFBundleName="PulsePad",
        CFBundleExecutable="pulse_pad", CFBundlePackageType="APPL", CFBundleIconFile="AppIcon.icns",
        CFBundleInfoDictionaryVersion="6.0", CFBundleShortVersionString=sys.argv[2],
        CFBundleVersion=re.split(r"[-+]", sys.argv[2])[0], LSMinimumSystemVersion="11.0",
        NSHighResolutionCapable=True, LSUIElement=False), f)
PY
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict -R 'identifier "com.pulsepad.app"' "$app"
cp "$app/Contents/MacOS/pulse_pad" "$work/pulse_pad-macos-arm64"
COPYFILE_DISABLE=1 tar -czf "$work/PulsePad-macos-arm64.tar.gz" -C "$work" PulsePad.app
mv "$work/pulse_pad-macos-arm64" "$work/PulsePad-macos-arm64.tar.gz" "$out/"
