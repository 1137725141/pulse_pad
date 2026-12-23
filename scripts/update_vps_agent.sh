#!/usr/bin/env bash
# Run explicitly from an Ubuntu x86_64 checkout. The desktop never invokes SSH.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
fail() { echo "$*" >&2; exit 1; }
bin=target/release/pulse_pad
[[ $(uname -sm) == 'Linux x86_64' && -x $bin ]] ||
  fail '请在 Ubuntu x86_64 源码目录先运行 python3 -B scripts/build_release.py。'
# Check and send a private snapshot, so a rebuild cannot change the bytes
# between privacy verification, the capability check, hashing and upload.
umask 077
snapshot=$(mktemp -d)
trap 'rm -rf -- "$snapshot"' EXIT
mkdir -p "$snapshot/target/release" "$snapshot/src/remote"
cp "$bin" "$snapshot/$bin"
cp src/remote/setup.sh "$snapshot/src/remote/"
python3 -B scripts/check_artifacts.py --kind elf "$snapshot/$bin" ||
  fail '程序隐私检查未通过，请使用 python3 -B scripts/build_release.py 重新编译。'
cd "$snapshot"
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
echo "上传本地构建，校验后重启 PulsePad 采集端…"
# A single SSH session handles the upload and restart. No server address or
# credential is persisted. Only the binary and the public setup script travel.
tar --numeric-owner --owner=0 --group=0 -czf - "$bin" src/remote/setup.sh |
  ssh -T -o ConnectTimeout=12 -o ServerAliveInterval=15 -o ServerAliveCountMax=3 -- "$target" 'set -eu
    umask 077
    tmp=$(mktemp -d)
    trap '\''rm -rf -- "$tmp"'\'' EXIT
    cd "$tmp"
    tar -xzf - target/release/pulse_pad src/remote/setup.sh
    bash src/remote/setup.sh local '"$hash"
