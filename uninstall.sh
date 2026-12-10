#!/usr/bin/env bash
set -euo pipefail
data="${XDG_DATA_HOME:-$HOME/.local/share}"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
rm -f -- "$HOME/.local/bin/pulse_pad" "$data/icons/hicolor/scalable/apps/pulse_pad.svg" \
    "$data/applications/pulse_pad.desktop" "$config/autostart/pulse_pad.desktop"
if [[ -d "$data/applications" ]] && command -v update-desktop-database >/dev/null; then update-desktop-database "$data/applications"; fi
if [[ -d "$data/icons/hicolor" ]] && command -v gtk-update-icon-cache >/dev/null; then gtk-update-icon-cache -f -t "$data/icons/hicolor"; fi
echo "PulsePad removed. 配置与备忘已保留在 $config/pulse_pad"
