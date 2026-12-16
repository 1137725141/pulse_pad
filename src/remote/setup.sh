#!/usr/bin/env bash
set -euo pipefail
umask 077
mode=${1:-install}
fail() { echo "未完成。$*" >&2; exit 1; }
case $mode in install|upgrade|local) ;; *) fail '未知操作。' ;; esac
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
backup=
swapping=false
cleanup() {
  if "$swapping"; then
    if [[ $backup -ef $bin ]]; then
      rm -f -- "$backup"
    elif mv -fT "$backup" "$bin"; then
      echo '已还原原程序，正在恢复服务。' >&2
      "${ctl[@]}" restart "$unit" && ready || echo "请检查 ${ctl[*]} status $unit" >&2
    else
      echo "请手动恢复备份 $backup" >&2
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
if [[ $mode != install ]]; then
  need sha256sum mv flock
  "$existing" && [[ $("${ctl[@]}" show -p FragmentPath --value "$unit") == "$dest" ]] &&
    "${ctl[@]}" is-enabled --quiet "$unit" && "${ctl[@]}" is-active --quiet "$unit" ||
    fail '未找到接入指南安装的常驻服务。请确认原安装账号和服务状态。'
  overrides=$("${ctl[@]}" show -p DropInPaths --value "$unit") || fail '无法核对原服务。'
  [[ -z $overrides ]] || fail '服务存在自定义设置，未更新。'
  [[ $("${ctl[@]}" show -p NeedDaemonReload --value "$unit") == no ]] ||
    fail '服务配置尚未生效，未更新。请核对原服务。'
  exec 9< "$dest"
  flock -n 9 || fail '正在更新，请稍后再试。'
  [[ -f $bin && ! -L $bin ]] || fail '找不到原采集程序，未更新。'
fi
if [[ $mode != install ]]; then
  ready || fail '原服务未在指定私网地址正常监听，请先恢复服务。'
else
  listeners=$(ss -H -lnt 'sport = :19190') || fail '无法检查采集端口。'
  if [[ -n $listeners ]] && ! ( "$existing" && "${ctl[@]}" is-active --quiet "$unit" ); then
    fail '19190 已被占用。如为旧前台采集端，请先在原终端按 Ctrl+C，再重新安装。'
  fi
fi
fresh=false
if [[ -e $key || -L $key ]]; then
  [[ -f $key && -O $key && -s $key && ! -L $key ]] || fail '请检查已有令牌文件，未重置。'
  if [[ $mode == install ]]; then
    chmod 600 "$key"
  else
    (( (8#$(stat -c %a "$key") & 077) == 0 )) || fail '请先将原令牌文件权限设为 600。'
  fi
elif "$existing"; then
  fail '原服务令牌丢失，请先恢复令牌。'
else
  fresh=true
fi

if [[ -e $bin || -L $bin ]]; then
  [[ -f $bin && -O $bin && -x $bin && ! -L $bin ]] && (( (8#$(stat -c %a "$bin") & 022) == 0 )) ||
    fail '请检查已有采集程序及其权限。'
fi
asset=pulse_pad-linux-x86_64
if [[ $mode == install && -e $bin ]]; then
  echo '[2/4] 沿用已安装的采集端。如需升级，请在流量统计中点「如何更新」。'
elif [[ $mode == local ]]; then
  [[ ${2:-} =~ ^[a-f0-9]{64}$ ]] || fail '缺少本地构建校验值。'
  echo '[2/4] 校验本地构建的 SHA-256…'
  cp target/release/pulse_pad "$tmp/$asset"
  printf '%s  %s\n' "$2" "$asset" > "$tmp/SHA256SUMS.txt"
else
  need curl sha256sum
  base=https://github.com/1137725141/pulse_pad/releases/latest/download
  for file in SHA256SUMS.txt "$asset"; do
    echo "[2/4] 下载 $file（连接超时 10 秒，最多 3 分钟）…"
    timeout 180 curl -q --proto '=https' --proto-redir '=https' -fL --progress-bar \
      --connect-timeout 10 --max-time 150 --retry 1 -o "$tmp/$file" "$base/$file" ||
      fail '下载失败，请检查 VPS 到 GitHub 的连接后重试。'
  done
fi
if [[ $mode != install || ! -e $bin ]]; then
  (cd "$tmp" && awk -v f="$asset" '
    $2 == f || $2 == "*" f {
      if (NF != 2 || length($1) != 64 || $1 ~ /[^0-9a-fA-F]/) exit 1
      n++; print $1 "  " f
    }
    END { if (n != 1) exit 1 }
  ' SHA256SUMS.txt | sha256sum --check --strict -) || fail 'SHA-256 校验失败，未替换原程序。'
  if [[ $mode != install ]]; then
    echo '[3/4] 检查每日流量支持和系统兼容性…'
    stage=$(mktemp "$bin.XXXXXXXX")
    install -m 700 "$tmp/$asset" "$stage"
    features=$(timeout 5 "$stage" --agent --capabilities 2>/dev/null) &&
      [[ $features == "uptime traffic daily" ]] ||
      fail '该版本不支持每日流量或无法运行。原服务未动，请使用兼容的本地构建或等待新版。'
    if cmp -s "$bin" "$stage"; then
      echo '已经是相同的采集程序，不需要替换。'
      exit 0
    fi
    echo '[4/4] 更新并重启采集端…'
    backup=$stage.previous
    ln -T "$bin" "$backup" || { backup=; fail '无法备份原程序。'; }
    swapping=true
    mv -fT "$stage" "$bin"
    stage=
    "${ctl[@]}" restart "$unit" && ready || fail '新服务未就绪，正在回退。'
    swapping=false
    echo '更新成功。保留了原令牌和服务设置，请回到 PulsePad 查看流量。'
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
if ready; then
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
fail "尚未确认服务就绪，请检查 ${ctl[*]} status $unit"
