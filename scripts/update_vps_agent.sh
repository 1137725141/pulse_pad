#!/usr/bin/env bash
# Run explicitly from an Ubuntu x86_64 checkout. The desktop never invokes SSH.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
fail() { echo "$*" >&2; exit 1; }
bin=target/release/pulse_pad
[[ $(uname -sm) == 'Linux x86_64' && -x $bin ]] ||
  fail '请在 Ubuntu x86_64 源码目录先运行 cargo build --release。'
features=$("$bin" --agent --capabilities) &&
  [[ $features == "uptime traffic daily" ]] || fail '请先编译当前源码的 Release 版。'
target=${1:-}
if [[ -z $target ]]; then
  read -r -p 'VPS 原安装账号@SSH 地址（也可填 SSH 别名）: ' target
fi
[[ $target =~ ^([[:alnum:]_][[:alnum:]_.-]*@)?[[:alnum:]_][[:alnum:]_.-]*$ ]] ||
  fail '请填账号@主机或 SSH 别名。自定义端口请使用 SSH 别名。'
hash=$(sha256sum "$bin")
hash=${hash%% *}
[[ $hash =~ ^[0-9a-f]{64}$ ]] || fail '无法计算校验值。'
echo "上传本地构建，校验后重启 $target 上的 PulsePad 采集端…"
# A single SSH session handles the upload and restart. No server address or
# credential is persisted. Only the binary and the public setup script travel.
tar -czf - "$bin" src/remote/setup.sh |
  ssh -T -o ConnectTimeout=12 -o ServerAliveInterval=15 -o ServerAliveCountMax=3 -- "$target" 'set -eu
    umask 077
    tmp=$(mktemp -d)
    trap '\''rm -rf -- "$tmp"'\'' EXIT
    cd "$tmp"
    tar -xzf - target/release/pulse_pad src/remote/setup.sh
    bash src/remote/setup.sh local '"$hash"
