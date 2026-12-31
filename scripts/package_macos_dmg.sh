#!/usr/bin/env bash
set -euo pipefail
app=$1
out=$2
version=$3
work=$(mktemp -d)
mount=$work/mount
cleanup() {
    if mount | grep -Fq " on $mount ("; then
        hdiutil detach "$mount" || return 1
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
mkdir "$work/image" "$mount"
ditto "$app" "$work/image/PulsePad.app"
ln -s /Applications "$work/image/Applications"
python3 -m venv "$work/tools"
"$work/tools/bin/pip" install --disable-pip-version-check ds-store==1.3.1
"$work/tools/bin/python" - "$work/image" <<'PY'
import sys
from ds_store import DSStore
from pathlib import Path
# Write Finder metadata without driving Finder or requesting Automation access.
with DSStore.open(str(Path(sys.argv[1]) / ".DS_Store"), "w+") as db:
    db["."]["bwsp"] = {"ShowToolbar": False, "ShowSidebar": False,
                       "ShowStatusBar": False, "WindowBounds": "{{160, 140}, {540, 260}}"}
    db["."]["icvp"] = {"viewOptionsVersion": 1, "arrangeBy": "none",
                        "iconSize": 100.0, "textSize": 14.0, "showIconPreview": True}
    db["."]["vstl"] = ("type", b"icnv")
    db["PulsePad.app"]["Iloc"] = (134, 120)
    db["Applications"]["Iloc"] = (406, 120)
PY
dest="$out/PulsePad-macos-arm64.dmg"
hdiutil create -ov -volname "PulsePad — Drag to Applications" -fs HFS+ -format UDZO -srcfolder "$work/image" "$dest"
if [[ -n ${PULSEPAD_NOTARY_PROFILE:-} ]]; then
    : "${PULSEPAD_DEVELOPER_ID:?Developer ID required}"
    codesign --force --timestamp --sign "$PULSEPAD_DEVELOPER_ID" "$dest"
    xcrun notarytool submit "$dest" --keychain-profile "$PULSEPAD_NOTARY_PROFILE" --wait
    xcrun stapler staple "$dest"
    xcrun stapler validate "$dest"
fi
hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$dest"
bundle="$mount/PulsePad.app"
[[ $(readlink "$mount/Applications") == /Applications ]]
[[ $(plutil -extract CFBundleIdentifier raw -o - "$bundle/Contents/Info.plist") == com.pulsepad.app ]]
[[ $(plutil -extract CFBundleShortVersionString raw -o - "$bundle/Contents/Info.plist") == "$version" ]]
codesign --verify --strict --deep "$bundle"
for notice in LICENSE THIRD_PARTY_NOTICES.md LICENSES/third-party.txt ui/assets/OFL.txt; do
    cmp "$notice" "$bundle/Contents/Resources/Licenses/${notice##*/}"
done
cmp "$bundle/Contents/MacOS/pulse_pad" "$app/Contents/MacOS/pulse_pad"
python3 -B scripts/check_artifacts.py --bundle "$bundle"
hdiutil detach "$mount"
