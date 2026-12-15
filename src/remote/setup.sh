bash <<'PULSEPAD_SETUP'
set -euo pipefail
umask 077
fail() { echo "安装未完成。$*" >&2; exit 1; }
need() { for cmd in "$@"; do command -v "$cmd" >/dev/null || fail "请先安装 $cmd。"; done; }
[[ $(uname -sm) == 'Linux x86_64' ]] || fail '需要 Ubuntu x86_64。'
need tailscale timeout systemctl ss
echo '[1/4] 检查 Tailscale 和 systemd…'
addr=$(timeout 8 tailscale ip -4) || fail '请先登录 Tailscale。'
[[ $addr =~ ^100\.([0-9]{2,3})\.([0-9]{1,3})\.([0-9]{1,3})$ ]] &&
  (( 10#${BASH_REMATCH[1]} >= 64 && 10#${BASH_REMATCH[1]} <= 127 && 10#${BASH_REMATCH[2]} <= 255 && 10#${BASH_REMATCH[3]} <= 255 )) ||
  fail '未找到本机 Tailscale IPv4，已停止。'
unit=pulse-pad-agent.service
bin=$HOME/.local/bin/pulse-pad-agent
key=$HOME/.config/pulse_pad/agent.token
if (( EUID == 0 )); then
  [[ $HOME == /root ]] || fail '请用自己的登录账号执行。'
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
trap 'rm -rf -- "$tmp"; if [[ -n $stage ]]; then rm -f -- "$stage"; fi' EXIT
install_new() {
  stage=$(mktemp "$2.XXXXXXXX")
  install -m "$3" "$1" "$stage"
  ln -T "$stage" "$2" || fail '目标文件已存在，未覆盖。'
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
    fail '已有不同的服务配置，未覆盖。请检查原服务或 Tailscale 地址。'
  existing=true
else
  state=$("${ctl[@]}" show -p LoadState --value "$unit") || fail '无法访问 systemd，请使用正常 SSH 登录会话。'
  [[ $state == not-found ]] || fail '已有同名服务，未覆盖。'
fi
listeners=$(ss -H -lnt 'sport = :19190') || fail '无法检查采集端口。'
if [[ -n $listeners ]] && ! ( "$existing" && "${ctl[@]}" is-active --quiet "$unit" ); then
  fail '19190 已被占用。如为旧前台采集端，请先在原终端按 Ctrl+C，再重新安装。'
fi
fresh=false
if [[ -e $key || -L $key ]]; then
  [[ -f $key && -O $key && -s $key && ! -L $key ]] || fail '请检查已有令牌文件，未重置。'
  chmod 600 "$key"
elif "$existing"; then
  fail '原服务令牌丢失，请先恢复令牌。'
else
  fresh=true
fi

if [[ -e $bin || -L $bin ]]; then
  [[ -f $bin && -O $bin && -x $bin && ! -L $bin ]] && (( (8#$(stat -c %a "$bin") & 022) == 0 )) ||
    fail '请检查已有采集程序及其权限。'
  echo '[2/4] 沿用本账号已安装的采集端。'
else
  need curl sha256sum
  base=https://github.com/1137725141/pulse_pad/releases/latest/download
  asset=pulse_pad-linux-x86_64
  for file in SHA256SUMS.txt "$asset"; do
    echo "[2/4] 下载 $file（连接超时 10 秒，最多 3 分钟）…"
    timeout 180 curl -q --proto '=https' --proto-redir '=https' -fL --progress-bar \
      --connect-timeout 10 --max-time 150 --retry 1 -o "$tmp/$file" "$base/$file" ||
      fail '下载失败，请检查 VPS 到 GitHub 的连接后重试。'
  done
  (cd "$tmp" && awk -v f="$asset" '
    $2 == f || $2 == "*" f {
      if (NF != 2 || length($1) != 64 || $1 ~ /[^0-9a-fA-F]/) exit 1
      n++; print $1 "  " f
    }
    END { if (n != 1) exit 1 }
  ' SHA256SUMS.txt | sha256sum --check --strict -) || fail 'SHA-256 校验失败，未安装。'
  mkdir -p "$HOME/.local/bin"
  install_new "$tmp/$asset" "$bin" 700
fi
if "$fresh"; then
  need openssl
  mkdir -p "$HOME/.config/pulse_pad"
  openssl rand -hex 32 > "$tmp/key"
  install_new "$tmp/key" "$key" 600
fi

echo '[3/4] 设置后台常驻、开机自启和异常恢复…'
if (( EUID != 0 )); then
  user=$(id -un)
  linger() { [[ $(loginctl show-user "$user" -p Linger --value) == yes ]]; }
  if ! linger; then
    echo '启用当前账号的 linger，让用户服务在退出 SSH 后继续运行。'
    if ! loginctl --no-ask-password enable-linger "$user"; then
      need sudo
      sudo loginctl enable-linger "$user" || fail '无法启用 linger，请联系管理员。'
    fi
    linger || fail '无法启用 linger，请联系管理员。'
  fi
fi
if ! "$existing"; then
  mkdir -p "$dir"
  install_new "$tmp/$unit" "$dest" 644
fi
"${ctl[@]}" daemon-reload
"${ctl[@]}" enable --now "$unit" || fail "请检查 ${ctl[*]} status $unit"
echo '[4/4] 确认自启状态和私网监听…'
"${ctl[@]}" is-enabled --quiet "$unit" || fail '未能确认开机自启。'
for attempt in {1..8}; do
  if "${ctl[@]}" is-active --quiet "$unit" &&
     ss -H -lnt 'sport = :19190' | awk -v a="$addr:19190" '$4 == a {ok=1} END {exit !ok}'; then
    echo '安装成功，采集端已常驻。保存地址和令牌后可退出 SSH。'
    echo "采集  $addr:19190"
    if "$fresh" && [[ -t 1 ]]; then
      printf '令牌（仅供自己填写，请勿分享）  '
      cat "$key"
    else
      echo '在私有终端查看令牌请执行 cat ~/.config/pulse_pad/agent.token'
    fi
    exit 0
  fi
  sleep 1
done
fail "尚未确认服务就绪，请检查 ${ctl[*]} status $unit"
PULSEPAD_SETUP
