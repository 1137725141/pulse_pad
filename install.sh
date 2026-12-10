#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
cargo build --release --locked -j "${CARGO_BUILD_JOBS:-2}"
built="${CARGO_TARGET_DIR:-target}/release/pulse_pad"
bin="$HOME/.local/bin/pulse_pad"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
icons="$data/icons/hicolor"
apps="$data/applications"
install -d -- "$(dirname "$bin")" "$icons/scalable/apps" "$apps"
binary_tmp=$(mktemp "$bin.XXXXXX")
entry_tmp=$(mktemp "$apps/.pulse_pad.XXXXXX")
trap 'rm -f -- "$binary_tmp" "$entry_tmp"' EXIT
install -m 755 -- "$built" "$binary_tmp"
"$binary_tmp" --desktop-entry "$bin" > "$entry_tmp"
chmod 644 "$entry_tmp"
source_exe=$(realpath "$built")
# Stop only this user's installed or in-tree PulsePad executables.
for link in /proc/[0-9]*/exe; do
    [[ -O "${link%/exe}" ]] || continue
    path=$(readlink "$link") || continue
    path=${path%" (deleted)"}
    [[ $path == "$bin" || $path == "$source_exe" ]] || continue
    pid=${link%/exe}; pid=${pid##*/}
    kill -TERM "$pid" 2>/dev/null || continue
    for ((i=0; i<100; i++)); do [[ -e "$link" ]] || break; sleep .05; done
    if [[ -e "$link" ]]; then echo "PulsePad is still running (PID $pid)." >&2; exit 1; fi
done
mv -fT -- "$binary_tmp" "$bin"
install -m 644 assets/pulse_pad.svg "$icons/scalable/apps/pulse_pad.svg"
mv -fT -- "$entry_tmp" "$apps/pulse_pad.desktop"
autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/pulse_pad.desktop"
if [[ -f "$autostart" ]]; then
    install -m 644 -- "$apps/pulse_pad.desktop" "$autostart"
fi
if command -v update-desktop-database >/dev/null; then update-desktop-database "$apps"; fi
if command -v gtk-update-icon-cache >/dev/null; then gtk-update-icon-cache -f -t "$icons"; fi
echo "Installed PulsePad: $bin"
