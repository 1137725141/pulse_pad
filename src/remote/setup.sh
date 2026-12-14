(
  set -eu
  umask 077
  [ "$(uname -sm)" = 'Linux x86_64' ] || { echo '需要 Linux x86_64'; exit 1; }
  printf '输入这台 VPS 的 Tailscale IPv4 地址: '
  read -r addr </dev/tty
  printf '%s\n' "$addr" | grep -Eq '^100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.[0-9]{1,3}\.[0-9]{1,3}$' || { echo '请使用 Tailscale IPv4 地址'; exit 1; }
  mkdir -p "$HOME/.local/bin" "$HOME/.config/pulse_pad"
  tmp=$(mktemp -d)
  cd "$tmp"
  trap 'rm -f pulse_pad-linux-x86_64 SHA256SUMS.txt; rmdir "$PWD"' EXIT
  base=https://github.com/1137725141/pulse_pad/releases/latest/download
  for file in pulse_pad-linux-x86_64 SHA256SUMS.txt; do
    curl --proto '=https' --proto-redir '=https' -fsSL "$base/$file" -o "$file"
  done
  grep -E '^[0-9a-f]{64}  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c -
  exe="$HOME/.local/bin/pulse-pad-agent"
  install -m 700 pulse_pad-linux-x86_64 "$exe"
  key="$HOME/.config/pulse_pad/agent.token"
  if [ ! -s "$key" ]; then openssl rand -hex 32 >"$key"; fi
  chmod 600 "$key"
  printf '仅在自己的客户端填写，切勿分享\n地址  %s:19190\n令牌  ' "$addr"
  cat "$key"
  "$exe" --agent --listen "$addr:19190" --token-file "$key"
)
