#!/usr/bin/env bash
set -euo pipefail
umask 077
mode=${1:-install}
# Keep the standalone English messages in sync with locales/en.tsv.
# The desktop replaces only this quoted, non-executable data block.
declare -A messages
while IFS=$'\t' read -r name text; do
  messages[$name]=$text
done <<'PULSEPAD_MESSAGES'
unknown	Unknown operation.
need	Install this tool first
system	Ubuntu x86_64 is required.
check	Checking Tailscale and systemd…
login	Sign in to Tailscale first.
no_ip	No local Tailscale IPv4 address found. Stopping.
account	Run this from your own login session.
restored	Previous binary restored. Restarting the service.
status	Check the service with
backup_manual	Restore this backup manually
exists	Destination already exists. File preserved.
conflict	A different service configuration exists. Check the service and Tailscale address.
systemd	Cannot access systemd. Use a regular SSH login session.
same_name	A service with this name already exists. Keeping it.
no_service	Cannot find the service installed by the guide. Check the original account and service status.
verify	Cannot verify the current service.
custom	Custom service settings detected. Update cancelled.
reload	Pending service changes. Check the existing service before updating.
updating	Update in progress. Try again later.
missing	Agent executable missing. Update cancelled.
listener	Restore the service on its private address before updating.
port	Cannot check the agent port.
busy	Port 19190 is busy. Stop any old foreground agent with Ctrl+C in its terminal, then reinstall.
key	Check the existing token file. The token was preserved.
key_mode	Set the existing token file permissions to 600 first.
key_lost	The service token is missing. Restore it first.
permissions	Check the installed agent and its permissions.
existing	Keeping the installed agent. To upgrade, open Data usage and select How to update.
hash_missing	Missing checksum for the local build.
hash	Checking the local build’s SHA-256…
download	Downloading (10 s connection timeout, up to 3 min)
fetch	Download failed. Check the VPS connection to GitHub and try again.
mismatch	SHA-256 verification failed. Original binary preserved.
compat	Checking daily traffic support and system compatibility…
incompatible	Cannot run this version or it lacks daily traffic support. Service preserved. Use a compatible build or wait for an update.
same	Identical agent installed. No replacement needed.
restart	Updating and restarting the agent…
backup	Cannot back up the existing executable.
rollback	New service did not start correctly. Rolling back.
updated	Update complete. Token and service settings preserved. Return to PulsePad to view traffic.
enable	Configuring automatic startup and recovery in the background…
linger	Enabling linger so the service keeps running after SSH disconnects.
denied	Cannot enable linger. Contact the administrator.
confirm	Checking automatic startup and the private listener…
disabled	Could not verify automatic startup.
installed	Installation complete. Save the address and token before closing SSH. The agent will keep running.
address	Agent
private	Token (keep private)
read_key	To read the token in a private terminal, run
not_ready	Service readiness unconfirmed. Check with
PULSEPAD_MESSAGES
fail() { echo "$*" >&2; exit 1; }
case $mode in install|upgrade|local) ;; *) fail "${messages[unknown]}" ;; esac
need() { for cmd in "$@"; do command -v "$cmd" >/dev/null || fail "${messages[need]} $cmd"; done; }
[[ $(uname -sm) == 'Linux x86_64' ]] || fail "${messages[system]}"
need tailscale timeout systemctl ss
echo "[1/4] ${messages[check]}"
addr=$(timeout 8 tailscale ip -4) || fail "${messages[login]}"
[[ $addr =~ ^100\.([0-9]{2,3})\.([0-9]{1,3})\.([0-9]{1,3})$ ]] &&
  (( 10#${BASH_REMATCH[1]} >= 64 && 10#${BASH_REMATCH[1]} <= 127 && 10#${BASH_REMATCH[2]} <= 255 && 10#${BASH_REMATCH[3]} <= 255 )) ||
  fail "${messages[no_ip]}"
unit=pulse-pad-agent.service
bin=$HOME/.local/bin/pulse-pad-agent
key=$HOME/.config/pulse_pad/agent.token
if (( EUID == 0 )); then
  [[ $HOME == /root ]] || fail "${messages[account]}"
  ctl=(systemctl)
  dir=/etc/systemd/system
  home=/root
  target=multi-user.target
else
  need loginctl
  ctl=(systemctl --user)
  dir=$HOME/.config/systemd/user
  home=%h
  target=default.target
fi
dest=$dir/$unit
tmp=$(mktemp -d)
stage=
backup=
swapping=false
cleanup() {
  if "$swapping"; then
    if [[ $backup -ef $bin ]]; then
      rm -f -- "$backup"
    elif mv -fT "$backup" "$bin"; then
      echo "${messages[restored]}" >&2
      "${ctl[@]}" restart "$unit" && ready || echo "${messages[status]} ${ctl[*]} status $unit" >&2
    else
      echo "${messages[backup_manual]} $backup" >&2
    fi
  elif [[ -n $backup ]]; then
    rm -f -- "$backup"
  fi
  rm -rf -- "$tmp"
  if [[ -n $stage ]]; then rm -f -- "$stage"; fi
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
ready() {
  for attempt in {1..8}; do
    if "${ctl[@]}" is-active --quiet "$unit" &&
       ss -H -lnt 'sport = :19190' | awk -v a="$addr:19190" '$4 == a {ok=1} END {exit !ok || NR != 1}'; then
      return 0
    fi
    sleep 1
  done
  return 1
}
install_new() {
  stage=$(mktemp "$2.XXXXXXXX")
  install -m "$3" "$1" "$stage"
  ln -T "$stage" "$2" || fail "${messages[exists]}"
  rm -f -- "$stage"
  stage=
}
{
  echo '[Unit]'
  echo 'Description=PulsePad read-only agent on Tailscale'
  if (( EUID == 0 )); then
    echo 'After=tailscaled.service network-online.target'
    echo 'Wants=network-online.target'
  fi
  cat <<UNIT

[Service]
Type=exec
ExecStart=$home/.local/bin/pulse-pad-agent --agent --listen $addr:19190 --token-file $home/.config/pulse_pad/agent.token
Restart=on-failure
RestartSec=10s
UMask=0077
NoNewPrivileges=yes
UNIT
  if (( EUID == 0 )); then echo 'CapabilityBoundingSet='; fi
  printf '\n[Install]\nWantedBy=%s\n' "$target"
} > "$tmp/$unit"

existing=false
if [[ -e $dest || -L $dest ]]; then
  [[ -f $dest && -O $dest && ! -L $dest ]] && cmp -s "$tmp/$unit" "$dest" ||
    fail "${messages[conflict]}"
  existing=true
else
  state=$("${ctl[@]}" show -p LoadState --value "$unit") || fail "${messages[systemd]}"
  [[ $state == not-found ]] || fail "${messages[same_name]}"
fi
if [[ $mode != install ]]; then
  need sha256sum mv flock
  "$existing" && [[ $("${ctl[@]}" show -p FragmentPath --value "$unit") == "$dest" ]] &&
    "${ctl[@]}" is-enabled --quiet "$unit" && "${ctl[@]}" is-active --quiet "$unit" ||
    fail "${messages[no_service]}"
  overrides=$("${ctl[@]}" show -p DropInPaths --value "$unit") || fail "${messages[verify]}"
  [[ -z $overrides ]] || fail "${messages[custom]}"
  [[ $("${ctl[@]}" show -p NeedDaemonReload --value "$unit") == no ]] ||
    fail "${messages[reload]}"
  exec 9< "$dest"
  flock -n 9 || fail "${messages[updating]}"
  [[ -f $bin && ! -L $bin ]] || fail "${messages[missing]}"
fi
if [[ $mode != install ]]; then
  ready || fail "${messages[listener]}"
else
  listeners=$(ss -H -lnt 'sport = :19190') || fail "${messages[port]}"
  if [[ -n $listeners ]] && ! ( "$existing" && "${ctl[@]}" is-active --quiet "$unit" ); then
    fail "${messages[busy]}"
  fi
fi
fresh=false
if [[ -e $key || -L $key ]]; then
  [[ -f $key && -O $key && -s $key && ! -L $key ]] || fail "${messages[key]}"
  if [[ $mode == install ]]; then
    chmod 600 "$key"
  else
    (( (8#$(stat -c %a "$key") & 077) == 0 )) || fail "${messages[key_mode]}"
  fi
elif "$existing"; then
  fail "${messages[key_lost]}"
else
  fresh=true
fi

if [[ -e $bin || -L $bin ]]; then
  [[ -f $bin && -O $bin && -x $bin && ! -L $bin ]] && (( (8#$(stat -c %a "$bin") & 022) == 0 )) ||
    fail "${messages[permissions]}"
fi
asset=PulsePad-linux-amd64.deb
if [[ $mode == install && -e $bin ]]; then
  echo "[2/4] ${messages[existing]}"
elif [[ $mode == local ]]; then
  [[ ${2:-} =~ ^[a-f0-9]{64}$ ]] || fail "${messages[hash_missing]}"
  echo "[2/4] ${messages[hash]}"
  asset=pulse_pad
  cp target/release/pulse_pad "$tmp/$asset"
  printf '%s  %s\n' "$2" "$asset" > "$tmp/SHA256SUMS.txt"
else
  need curl sha256sum dpkg-deb tar
  base=https://github.com/1137725141/pulse_pad/releases/latest/download
  for file in SHA256SUMS.txt "$asset"; do
    echo "[2/4] ${messages[download]} $file"
    timeout 180 curl -q --proto '=https' --proto-redir '=https' -fL --progress-bar \
      --connect-timeout 10 --max-time 150 --retry 1 -o "$tmp/$file" "$base/$file" ||
      fail "${messages[fetch]}"
  done
fi
if [[ $mode != install || ! -e $bin ]]; then
  (cd "$tmp" && awk -v f="$asset" '
    $2 == f || $2 == "*" f {
      if (NF != 2 || length($1) != 64 || $1 ~ /[^0-9a-fA-F]/) exit 1
      n++; print $1 "  " f
    }
    END { if (n != 1) exit 1 }
  ' SHA256SUMS.txt | sha256sum --check --strict -) || fail "${messages[mismatch]}"
  if [[ $mode != local ]]; then
    dpkg-deb --fsys-tarfile "$tmp/$asset" | tar -xOf - ./usr/bin/pulse_pad > "$tmp/pulse_pad" ||
      fail "${messages[incompatible]}"
    asset=pulse_pad
    [[ -s "$tmp/$asset" ]] || fail "${messages[incompatible]}"
  fi
  if [[ $mode != install ]]; then
    echo "[3/4] ${messages[compat]}"
    stage=$(mktemp "$bin.XXXXXXXX")
    install -m 700 "$tmp/$asset" "$stage"
    features=$(timeout 5 "$stage" --agent --capabilities 2>/dev/null) &&
      [[ $features == "uptime traffic daily" ]] ||
      fail "${messages[incompatible]}"
    if cmp -s "$bin" "$stage"; then
      echo "${messages[same]}"
      exit 0
    fi
    echo "[4/4] ${messages[restart]}"
    backup=$stage.previous
    ln -T "$bin" "$backup" || { backup=; fail "${messages[backup]}"; }
    swapping=true
    mv -fT "$stage" "$bin"
    stage=
    "${ctl[@]}" restart "$unit" && ready || fail "${messages[rollback]}"
    swapping=false
    echo "${messages[updated]}"
    exit 0
  fi
  mkdir -p "$HOME/.local/bin"
  install_new "$tmp/$asset" "$bin" 700
fi
if "$fresh"; then
  need openssl
  mkdir -p "$HOME/.config/pulse_pad"
  openssl rand -hex 32 > "$tmp/key"
  install_new "$tmp/key" "$key" 600
fi

echo "[3/4] ${messages[enable]}"
if (( EUID != 0 )); then
  user=$(id -un)
  linger() { [[ $(loginctl show-user "$user" -p Linger --value) == yes ]]; }
  if ! linger; then
    echo "${messages[linger]}"
    if ! loginctl --no-ask-password enable-linger "$user"; then
      need sudo
      sudo loginctl enable-linger "$user" || fail "${messages[denied]}"
    fi
    linger || fail "${messages[denied]}"
  fi
fi
if ! "$existing"; then
  mkdir -p "$dir"
  install_new "$tmp/$unit" "$dest" 644
fi
"${ctl[@]}" daemon-reload
"${ctl[@]}" enable --now "$unit" || fail "${messages[status]} ${ctl[*]} status $unit"
echo "[4/4] ${messages[confirm]}"
"${ctl[@]}" is-enabled --quiet "$unit" || fail "${messages[disabled]}"
if ready; then
  echo "${messages[installed]}"
  echo "${messages[address]}  $addr:19190"
  if "$fresh" && [[ -t 1 ]]; then
    printf '%s' "${messages[private]}  "
    cat "$key"
  else
    echo "${messages[read_key]} cat ~/.config/pulse_pad/agent.token"
  fi
  exit 0
fi
fail "${messages[not_ready]} ${ctl[*]} status $unit"
