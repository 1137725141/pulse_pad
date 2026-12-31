[PulsePad home](../README.md) · [Desktop guide](guide.en.md) · **VPS guide** · [Development](development.en.md) · [简体中文](vps.md)

# Monitor your own VPS

PulsePad can display up to three hosts. Pick the simplest option for what you want to know.

| Goal | Mode in **VPS → + Add** | What you need |
| --- | --- | --- |
| Is my service responding? | **Latency only** | An existing service on a host you control, entered as `<host>:<port>` |
| Which resources are busy? | **Resources** | A private connection to the read-only agent and its access token |
| Is the private path slower? | **Resources** with **Public** filled in | The agent plus an existing public service on the same machine |

For latency alone, save the service and click its reading for a [five-minute graph](#reading-the-connection). You can stop there. Do not open an extra port just to measure latency.

[Install the agent](#set-up-a-resource-host) · [Diagnose](#diagnose-a-problem) · [Alerts](#alerts-and-traffic-budgets) · [Update](#updating-an-agent) · [Manual setup](#manual-setup) · [API](#read-only-api)

The Windows desktop can monitor the same hosts. On Windows the Tailscale direct or relay label is unavailable. Latency measurements and agent data still work. The installation steps below target Ubuntu servers.

## Set up a resource host

The agent uses the same executable as the desktop app. It runs without a display, tray, clipboard or desktop updater. It serves HTTP. **Use an encrypted private network such as Tailscale and restrict access to your own devices. Keep the agent port private.**

The built-in instructions target an Ubuntu x86_64 server with systemd. The server must be signed in to Tailscale and able to download the GitHub release.

1. **On your computer**, join the same private network as the VPS. Open **VPS → Setup → Copy service install command** to copy the installation command. You can [review the script](../src/remote/setup.sh) first.
2. **On the VPS**, paste the command into a private SSH session as the account that will run the service. It detects the local Tailscale IPv4 address, checks the download against the release SHA-256 list and installs the agent at `~/.local/bin/pulse-pad-agent`. It creates a random credential with file mode `0600`. Keep the printed address and token private.
3. **Back in PulsePad**, choose **VPS → + Add → Resources**. Paste the address into **Agent** and the token into **Token**. The name and public comparison service are optional. Save the host. You can close SSH after the service starts.
4. Open the host to see CPU, memory, disk and network activity. Expand CPU or Memory for the top ten apps or processes, or Storage for the five largest directories at the root. Remote views are read-only.

Source builds store each newly entered token in a separate, unencrypted `host-*.token` file inside the user data directory. Only its `token_file` reference goes into `config.toml`. Existing inline or file credentials remain unchanged unless you explicitly enter a replacement. Editing the public service retains the credential. Changing the agent address requires a new entry. Removing a host or switching to latency only removes the reference and leaves private files intact.

Use a regular, private file. On Ubuntu and macOS it must belong to the current account with no group or other permissions (typically `0600`). On Windows restrict its ACL to the owner, SYSTEM and administrators. Links, shared files and unreadable credentials are rejected without falling back to an inline value. See [manual configuration](#configure-a-client-by-hand).

### Service controls

The installation command sets up systemd to start the service on boot and retry ten seconds after a failure. A normal user runs a user service with lingering enabled so it survives logout. Enabling lingering may require administrator approval. A root installation uses a system service.

| On the VPS | Normal user | Root |
| --- | --- | --- |
| Check status | `systemctl --user status pulse-pad-agent` | `systemctl status pulse-pad-agent` |
| Last 30 log lines | `journalctl --user -u pulse-pad-agent -n 30` | `journalctl -u pulse-pad-agent -n 30` |
| Stop and disable | `systemctl --user disable --now pulse-pad-agent` | `systemctl disable --now pulse-pad-agent` |

If a foreground agent is already running, stop it with `Ctrl+C` before installing the service under the same account. Running the installation command again reuses the existing executable and token. Use the [update command](#updating-an-agent) for upgrades. Disabling lingering affects other services for that account.

## Reading the connection

Click a latency number for five minutes of samples. Public and private paths have separate graphs. Gaps mean no observation. Red points mark failed measurements. A yellow marker indicates the first observation of a confirmed route change. Click **24h** to see the success rate, mean, P95 latency, interruption count and longest interruption over the current and previous 23 hourly buckets.

| Card label | What PulsePad measures |
| --- | --- |
| Public TCP | Time to establish TCP to your public service. Routing beyond the local interface can still vary. |
| Proxy / Tunnel | Through a detected proxy or tunnel, time until the same connection receives its first byte. This includes forwarding and server wait time. |
| Private | TCP setup time for the private summary request, excluding TLS and processing time. |

The card shows the median of up to three successful measurements per path. DNS time is excluded. Amber starts at 300 ms. Failures, method or route changes and long pauses reset the median. These readings describe the connection observed by this client. They are different from ICMP ping or provider uptime.

**Compare the two paths.** Open **··· → Edit host → Public**. Enter a service you already run, such as your existing SSH endpoint `<public_host>:22`. No SSH login credentials are needed. Keep the private address in **Agent**. Summaries, rankings and credentials go only to that agent. The comparison service can log these short connections.

For HTTP agents and all dual-path configurations, all resolved agent addresses must be private or loopback. Single-path monitoring also supports an explicitly configured HTTPS gateway. Agent requests go directly to the configured endpoint without redirects or proxy fallback.

## Diagnose a problem

Choose **··· → Check**. PulsePad uses recent observations without opening additional connections. Use **··· → Events** to review up to 256 events from the last 24 hours.

| What you see | What to check |
| --- | --- |
| No reply with a proxy or tunnel | TCP connected, but the service sent no data within the 1.5-second budget. HTTPS often waits for the client to speak first. Use an existing service that sends a greeting. |
| Offline | Check local connectivity and the private network first, then the systemd service. The card keeps the last resource values and shows their age. |
| Authentication failure | Check that the agent address and credential match the current service. Keep credentials and terminal screenshots private. |
| Resources instead of a route name | The local Tailscale status did not establish a path. The region label identifies the relay. The server can be elsewhere. |
| Missing or stale samples | Check the server clock and whether background sampling is enabled. Sleeping clients leave gaps. |

Click **Trends** in a resource host and select CPU, memory or disk for the last 1, 6 or 24 hours. The graph uses one-minute averages. Hover for the sample count, mean and peak. Missing minutes remain blank. History starts when this client first receives valid summaries.

<p align="center"><img src="images/vps.png" width="300" alt="A sample VPS with a 24-hour CPU chart, current memory, disk and network use"></p>

## Alerts and traffic budgets

- **Sampling.** The overview and selected host refresh every five seconds by default. Other resource hosts in detail view, or all resource hosts while away or hidden, receive summary requests at least 30 seconds apart. Disable **Monitor VPS in background** to stop background requests. Public comparisons and latency-only probes run only on the overview. Only the open drawer requests rankings.
- **Interruptions.** Three consecutive failures on the primary path log an interruption. By default, a desktop alert waits for 30 minutes of continuous downtime. In the host editor choose **Alerts** to set 5, 15, 30 or 60 minutes, or log only. Recovery alerts require a previously notified incident and one minute of sustained recovery. Quiet hours run from 22:00 to 07:00 local time. A local network outage pauses the assessment.
- **Resources.** CPU above 90% for a minute or disk usage above 90% can trigger alerts. Each has a ten-minute cooldown and resets below 85%. Separate switches control resource, traffic and recovery notifications. Events remain available with alerts off.
- **Monthly traffic.** In **Data usage → Set limit**, set a budget in decimal GB, a reset day and the direction to count. Short months use the last available day. The app warns at 80% and 95%, once per billing cycle. Forecasts require at least three consecutive complete days of observations. The provider's invoice is authoritative.

Event and trend history in `vps-history.json` uses hashed host identifiers. It excludes raw responses, access tokens and process details. The agent keeps a separate `agent-traffic.json` ledger. Daily totals follow the server's calendar.

## Updating an agent

The desktop updater covers the computer running PulsePad. A VPS service has a separate life cycle. If a working resource host lacks uptime or daily traffic, open **Data usage → How to update**. This action appears after a successful sample that lacks the required fields.

- **Published version.** Choose **Copy VPS update command** and paste it into a private SSH session on the server as the original installation account.
- **Local build.** From the source root on an Ubuntu x86_64 development machine run `python3 -B scripts/build_release.py`, then `bash scripts/update_vps_agent.sh`. The helper checks a private snapshot before connecting and uploads those same bytes. Follow the prompts and verify the server fingerprint on first connection.

Both paths are for services created by the built-in setup. They check the service, file digest and capabilities before replacing the binary. A failed restart or private listener check triggers rollback. The service configuration, credential and traffic ledger are preserved. For a custom deployment, update the executable used by your own service.

## Manual setup

For a self-managed deployment, download the [Ubuntu DEB](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) and [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt) from the same release. In the download directory, run the following block to verify the file and start the agent in the foreground on loopback. OpenSSL generates a private credential on first use. Later runs reuse it.

```bash
(
  set -eu
  grep '  PulsePad-linux-amd64.deb$' SHA256SUMS.txt | sha256sum -c -
  dpkg-deb --fsys-tarfile ./PulsePad-linux-amd64.deb | tar -xOf - ./usr/bin/pulse_pad > ./pulse-pad-agent.new
  chmod 700 ./pulse-pad-agent.new
  umask 077
  mkdir -p "$HOME/.config/pulse_pad"
  file="$HOME/.config/pulse_pad/agent.token"
  if [ ! -s "$file" ]; then openssl rand -hex 32 > "$file"; fi
  exec ./pulse-pad-agent.new --agent --listen 127.0.0.1:19190 --token-file "$file"
)
```

To reach it from a different machine, change the listen address to the **server's own Tailscale IPv4** and limit access to the intended client. The service manager may also provide `PULSE_PAD_AGENT_TOKEN`. A file takes precedence. The agent refuses to start without a valid credential. Never include credentials in URLs, arguments, logs or commits.

### Optional systemd user service

Install the verified executable at `~/.local/bin/pulse-pad-agent`. Stop any foreground instance. Save this as `~/.config/systemd/user/pulse-pad-agent.service` and choose the intended private listen address.

```ini
[Unit]
Description=PulsePad read-only monitor
After=network-online.target

[Service]
ExecStart=%h/.local/bin/pulse-pad-agent --agent --listen 127.0.0.1:19190 --token-file %h/.config/pulse_pad/agent.token
Restart=on-failure
RestartSec=10
NoNewPrivileges=yes
UMask=0077

[Install]
WantedBy=default.target
```

Run as the service user. Enabling lingering may require administrator approval.

```sh
loginctl enable-linger "$(id -un)" &&
  systemctl --user daemon-reload &&
  systemctl --user enable --now pulse-pad-agent.service
```

### Configure a client by hand

Transfer the credential securely to a private file on the client and set its mode to `0600`. Quit the desktop app, append one table per host to `config.toml`, replace the placeholders and restart. Omit `public_address` for a single path. The interface displays the first three configured hosts.

```toml
[[remote_hosts]]
name = "Example"
url = "http://<tailscale_address>:19190"
public_address = "<public_host>:22"
token_file = "<absolute_path_to_private_file>"
poll_interval_secs = 5

[remote_hosts.quota]
gb = 1000
reset_day = 1
direction = "both" # both, upload or download
```

### Read-only API

All endpoints require a valid token using the `Bearer` scheme. Missing or invalid credentials result in HTTP 401. Only GET is supported. The CPU and memory lists group entries by app by default (`?grouped=true`). Append `?grouped=false` for individual processes.

| Path | Response |
| --- | --- |
| `/v1/summary` | Unix timestamp, uptime, CPU, memory pressure, swap, network counters, traffic totals, optional daily history and alerts |
| `/v1/top/cpu` | Up to ten entries by single-core CPU percentage |
| `/v1/top/memory` | Up to ten entries by memory in bytes |
| `/v1/top/storage` | Five largest root directories by bytes. HTTP 202 during a scan. Cached for five minutes. Append `?refresh=true` to refresh. |

[Back to PulsePad](../README.md) · [Desktop guide](guide.en.md)
