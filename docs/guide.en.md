[PulsePad home](README.en.md) · **Desktop guide** · [VPS guide](vps.en.md) · [Development](development.en.md) · [简体中文](guide.md)

# A tour of PulsePad

Start by hovering over a bump in the CPU graph. You can check what memory and network activity looked like at the same instant. Then double-click the gap between the tabs and the toolbar buttons to leave just one line on screen.

[Window](#window-and-shortcuts) · [Monitor](#local-monitor) · [Traffic](#network-and-traffic) · [Tasks](#tasks-and-focus) · [Notes](#notes-and-recovery) · [Privacy](#clipboard-and-privacy) · [Appearance](#appearance) · [Files](#data-and-settings) · [Updates](#updates-and-removal)

## Window and shortcuts

PulsePad starts in English. Click the gear and choose **Language** at the top of Settings. The list always shows the native names English, 简体中文, 繁體中文, 日本語, 한국어, Español, Français and Português (Brasil). Use the arrow keys to highlight a language, Enter to apply or Esc to cancel. The change takes effect immediately. PulsePad saves it under `language` in `config.toml`. Older configurations without a language and unknown codes use English.

Shortcuts apply while PulsePad has keyboard focus. Use Control for the number keys on all three platforms.

| Action | Ubuntu / Windows | macOS |
| --- | --- | --- |
| Monitor / Memo / VPS | `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | `⌃1` / `⌃2` / `⌃3` |
| Add task / new note | `Ctrl+T` / `Ctrl+N` | `⌘T` / `⌘N` |
| Search tasks, notes and clipboard | `Ctrl+F` | `⌘F` |
| Privacy mask | `Ctrl+Shift+P` | `⌘⇧P` |
| Click through the window | `Ctrl+Shift+X` | `⌘⇧X` |
| Save and close or hide to tray | `Ctrl+W` | `⌃W` |

Drag the blank area in the title bar to move the window. Use the pin to keep it on top. The gear opens settings. Click a tab to leave settings and jump straight to that page. Open **Monitoring** to reorder cards, hide them or set the refresh rate.

**Reorder cards** on the local **Monitor** page by dragging a chart, title or reading up or down. Release at the insertion line to save the order in settings. Press `Esc` or drag back to the original position to cancel. Open details move with their card, and hidden cards keep their positions.

Choose **CPU + RAM** to keep only CPU and memory or **All** to display all available cards. Each switch controls its own card. Click **↑** at the far right to move that card to the top. All switches and the relative order of the other cards stay the same. The local panel resizes when you return to **Monitor**. PulsePad saves your choices and keeps Mini and VPS layouts separate.

Apple Silicon Macs skip discrete GPU detection. On Ubuntu and Windows, PulsePad checks once at startup. Without a confirmed discrete adapter, both the dashboard and settings offer only CPU, memory, storage and network. GPU sampling stays off and your previous GPU preference is preserved. Restart PulsePad after changing graphics hardware.

**Discrete GPU** is off by default. Turn it on under **Settings → Monitoring**. The ring shows GPU utilization. The card also shows temperature, power and used / total video memory. Click the card for the model, graphics clock and processes using that GPU. Each PID appears once, sorted by video memory usage. Scroll past five rows to see more, up to 128 entries. With multiple cards, use **1/2 →** to switch devices.

On Ubuntu and Windows, NVIDIA telemetry comes from the driver's NVML interface. PulsePad prefers instantaneous power and falls back to the driver's reading, which may be a one-second average. A missing value appears as `--`, including per-process video memory under Windows WDDM.

If you see **No live data**, expand the card for details. PulsePad retries after about 10 seconds while the card remains visible if the NVIDIA driver is unavailable, incompatible or inaccessible. Other vendors currently support model identification only.

Sampling follows the configured refresh interval while the local card is visible. Only the open drawer requests processes. Leaving the page, switching to Mini, hiding the window, locking the desktop or enabling the privacy mask stops GPU sampling. The mask also hides the model. GPU readings and process details stay in memory on the local desktop.

Only one instance runs per data directory. Launch it again to toggle the window. This also restores mouse input if click-through mode left the panel out of reach. The tray menu offers show/hide, Mini and quit. Enable close-to-tray or the tray CPU reading in **Startup & tray**. If the desktop has no tray host, closing exits normally.

To assign a global shortcut on Ubuntu, open **Settings → Keyboard → Custom Shortcuts** and add the full executable path. After [installing the launcher](development.en.md#ubuntu), copy the output of this command into the shortcut's command field. Choose an unused key combination or free the window menu binding before assigning `Alt+Space`.

```sh
printf '%s\n' "$HOME/.local/bin/pulse_pad"
```

### Mini Pill

- Click **−** between Settings and Close to enter Mini from any page. You can also double-click the blank part of the title bar. At 100% scale the strip measures 320 × 36. The default strip shows CPU, used memory in GiB and a timer. In **Mini mode**, choose the focus or network preset, or toggle CPU, memory, transfer rates and the timer individually. Leave at least one enabled.
- Click a reading to jump to that card if it is enabled. Double-click the blank area to return to the full panel. In **Appearance**, adjust edge snapping, side hiding or click-through. Move the pointer back to the side edge to reveal a tucked-away panel. Window placement depends on the desktop. PulsePad remembers positions by display layout.

## Local monitor

**Windows specifics.** The panel reads the system drive, even when the executable lives on another drive. Folder sizes are logical file sizes. Unreadable folders and reparse points such as junctions are skipped. Hard links can be counted more than once. Process memory is the working set, so totals by executable name can include shared pages more than once. The memory drawer shows page file usage. The CPU temperature badge is hidden. Confirming a close request sends WM_CLOSE to visible app windows and leaves background services alone.

### Compare the last minute

Hover over CPU, Memory or Network to line up the three readings. A dash means there was no sample at that time. Move away to return to live values.

<p align="center"><img src="images/history.png" width="300" alt="Sample CPU, memory and network readings with a cursor at the same time"></p>

PulsePad retains 60 seconds of history per host and network interface. Local sampling continues every 1, 2 or 3 seconds in Memo, Settings, VPS and Mini. A hidden or minimized panel samples every five seconds. The full charts are drawn only when visible. Gaps caused by sleep or missing data remain visible.

### Find a busy app

1. Click CPU or Memory to see the top ten. **Apps** groups processes by application. **PIDs** shows individual processes. Both cards share the selection.
2. The magnifier filters all readable entries by name before ranking them. Allow one sampling interval. Press Esc to clear the filter. **60s ↑** is the system peak over the last minute.
3. Click a name to see CPU, memory, running time and recent peaks. Choose **+ Pin** to keep up to three entries visible even if they drop out of the top ten. Select an entry and click **Unpin** to unpin it. Press Esc to return.
4. App names persist in `watched_apps`. A process is tied to its PID and start time for this session only. Pinned entries update while a local CPU or Memory drawer is visible. The first CPU delta needs a second sample.

<p align="center"><img src="images/inspect.png" width="300" alt="An example app with CPU and memory charts and one-minute peaks"></p>

Hover to read long names. Double-click a name or value to copy it. In individual process view, termination requires a second click within three seconds. PulsePad checks the process identity before sending SIGTERM. PID 1 and below, PulsePad itself, remote hosts and masked views are protected.

**Reading the numbers.** Process CPU is relative to one core and can exceed 100%. On Linux, the individual memory figure is RSS. An app estimate adds up private pages and counts the largest shared-page value once. macOS groups by the outermost app bundle and sums the reported physical footprints. A missing temperature sensor hides the temperature badge. When available, click the battery row in CPU to switch between charge details and battery health.

### Memory pressure and alerts

Expand Memory for actual swap use and, on Linux, the available PSI figure. Linux bases memory use on `MemAvailable`. The elevated and critical pressure badges use the last ten seconds of memory stalls (`some avg10` at 1% and 10%). Without PSI the badges use estimates at 95% and 98% usage. macOS reads the system pressure level directly.

| Default local alert | Trigger | Reset |
| --- | --- | --- |
| Temperature, if available | Above 88 °C for 10 s | Below 82 °C |
| Measured memory pressure | Critical for 10 s | Normal |
| Memory fallback | Above 90% used for 10 s | Below 85% used |
| Root filesystem | Less than 10% free | More than 15% free |

Each alert has a ten-minute cooldown. The fallback applies when measured pressure is unavailable or `pressure_alerts` is off. Use **Network & alerts** to adjust alerts. The panel highlights its border. Mini and hidden mode can send desktop notifications if permitted.

**Optional snapshots.** Enable **Monitoring → Incident snapshots** to keep the last five incidents in memory. While visible and unmasked, CPU above 90% or critical memory pressure for ten seconds can trigger an app snapshot. CPU samples the following second. A swap increase of at least 256 MiB or a free-space drop of at least 1 GiB within a minute records a summary. Review incidents at the bottom of CPU. Disabling snapshots or quitting discards them.

### Follow disk usage

Open **Storage** to compare free space with the first readings today and seven days ago. Click a folder to see its five largest readable children on the same filesystem. The scan skips symlinks and other mounts. On macOS some APFS paths and external volumes are deliberately excluded. You can stop, refresh, return to the parent with Esc, jump to the root, copy a path or open it in the file manager.

A directory change compares matching top-level folders from two requested scans. Nested paths stay out of disk history. On a remote host you can inspect only the root ranking.

## Network and traffic

Windows shows interface rates and traffic totals for common Ethernet, Wi-Fi and cellular adapter names. The seven-day view is available. App-level traffic rankings below are specific to Ubuntu and macOS.

Choose an interface under **Network & alerts** or leave it on automatic. A competing interface must carry 20% more traffic for four continuous seconds before PulsePad switches. If the active interface disappears, it switches immediately.

| In Network | What you see |
| --- | --- |
| Live | Five busiest local apps by download or upload rate, averaged over five seconds. Click an app for its daily and monthly totals. |
| Today / Month | Today's or this month's top five uploaders and downloaders. Click the selected row again to return. |
| 7 days | Upload, download and combined traffic by local calendar day. Missing days show a dash. |
| LAN / Tailscale | Detected IPv4 addresses when available. Other VPNs may match the interface or address heuristics. |

**App totals are estimates.** Linux samples identifiable TCP connections and macOS also includes connected UDP. Sampling slows down when the rankings are closed. Short-lived connections may be missed and traffic can be attributed to a proxy. Only aggregate app names and counts are saved locally. App rankings are unavailable on VPS hosts.

**Whole-machine totals** use common physical interface counters and exclude tunnels, bridges and container interfaces to limit double counting. Stats follow each host's calendar, regardless of the interface chosen for the graph. Totals use decimal units and can differ from provider billing. PulsePad saves the ledger roughly once per minute. Gaps, restarts and counter resets can affect estimates. If **Unsaved** appears, check the data directory and file permissions.

### Optional TCP checks

Add up to four services you operate to the end of `config.toml`. No probes are configured by default. The checks run only while the local Network drawer is visible. The default interval is 20 seconds with a 1.5-second connection budget. Green means under 300 ms, amber means slower and red means timeout or failure. A successful connection only establishes port reachability.

```toml
[[probes]]
name = "Local service"
address = "127.0.0.1:7890"
interval_secs = 20
```

## Tasks and focus

- In **Memo → Tasks**, press Enter or click **+** to add a task. Click unfinished text to edit it. Enter saves and Esc cancels. Starred tasks come first. Drag within a group to reorder. Completed tasks move to the bottom.
- Click the clock to set a local date and time. Reminders can be one-off, daily, weekdays or weekly. Snooze for ten minutes or one hour without moving the next scheduled time. Missed reminders are delivered once at startup. Completing or deleting a task cancels its reminder.
- Choose **Focus** on the task clock for a 15-, 25- or 45-minute session. Mini shows the task name and remaining time. Click the time to pause or resume and the square to stop. At the end, complete the task, repeat the session, take a five-minute break or dismiss the prompt.
- In Mini, use the arrows next to the independent timer to select a preset or enter 1–99 minutes. Settings also accept `focus_minutes = 45` at the top of the file. Only finished work sessions count towards the daily total. Click the total below the tasks to see seven days of statistics.

## Notes and recovery

In **Memo → Notes**, click **+ New**. The first nonempty line becomes the title and the next line supplies the preview. Pin frequent notes to keep them above other recent edits. **Preview** shows headings, lists, quotes and fenced code as text. It loads no external content. An untouched blank draft disappears when you go back.

<p align="center"><img src="images/notes.png" width="300" alt="Three sample notes, with a pinned release checklist first"></p>

Edits save after a 400 ms pause and flush on return, navigation or close. After deleting a note, click **Undo** within five seconds to undo.

For older changes, open **Memos & privacy** in settings. Pick a local backup by time and confirm. Stop any linked focus timer first. Restoring replaces all tasks and notes, including reminders and ordering. It saves the current contents first and keeps your clipboard favorites and seven-day focus totals. Up to five unencrypted backups are kept in the data directory. Files over 4 MiB skip automatic backup. **Clear copies** removes the backups after confirmation and leaves current content alone.

## Clipboard and privacy

**Memo → Clipboard** keeps up to 25 distinct plain-text entries of at most 8 KiB each. Click one to copy, or use the arrow keys and Enter. Use **+ Task** or **+ Note** to save it as a task or note. Search from any page with `Ctrl+F` or `⌘F`. Press Enter for the first match and Esc to leave search.

- Star an entry to keep it in `memos.json`. Favorites survive **Clear**, restarts and automatic expiration. Temporary entries expire on exit or after 10 or 60 minutes, selectable at the top of the tab.
- The default filter skips some credentials and short verification codes. It can miss sensitive text. Click **Pause 10 min** before copying it. PulsePad skips changes during the pause even when you resume early. The system clipboard and other apps are unaffected.
- Use **Mask** or the privacy shortcut before sharing your screen. The mask hides notes, host and interface details, rankings and task titles. It also pauses recording and restricts actions such as copying an address or terminating a process. It leaves saved files and past notifications intact.
- macOS uses the system pasteboard. X11 uses XFixes and Wayland relies on the desktop's XWayland clipboard bridge. GNOME screen lock and supported Mac session sleep events also suspend recording. If your desktop does not report those events, pause manually.

## Appearance

In **Appearance**, choose light, dark or **System** to follow your OS. Clicking the sun or moon switches back to manual selection. Choose an accent or enter a six-digit RGB value. High contrast and fading on pointer exit are optional. The top of Settings offers 85% and 100% scale.

Opacity ranges from 50% to 100%. The dark and light defaults are 90% and 96%. On Windows, macOS and composited X11 the backgrounds vary while text stays opaque. Wayland and X11 without compositing currently use a solid background. Optional fading takes effect after half a second outside the panel and leaves the saved settings unchanged.

## Data and settings

| System | Default directory |
| --- | --- |
| Ubuntu | `~/.config/pulse_pad/` or `$XDG_CONFIG_HOME/pulse_pad/` |
| macOS | `~/Library/Application Support/pulse_pad/` |
| Windows | `%LOCALAPPDATA%\PulsePad` |

An absolute `PULSE_PAD_CONFIG_DIR` overrides the platform default. Quit before copying or editing files. Back up `config.toml` and `memos.json` together. Keep traffic ledgers on their original machines. Menu changes are saved automatically. For manual changes, edit existing keys and restart. See the [larger example in the Chinese guide](guide.md#数据与配置).

```toml
theme = "system"
language = "en"
ui_scale_percent = 85
refresh_seconds = 2
auto_check_updates = false
```

## About PulsePad

Open **Settings → About PulsePad** below **Version & updates** to see the installed version. Read the GPL-3.0-only text offline or search **Third-party notices** by package name. The arrows turn pages and **Copy all** copies the complete document. **Star on GitHub** opens the public repository in your browser. See [licensing and corresponding source](licensing.md).

## Updates and removal

Open **Version & updates → Check now**. The default source is `1137725141/pulse_pad`. **Update & restart** downloads the matching file and SHA-256 list, saves your work and replaces the executable. A failed startup check triggers rollback. The install location must be writable. Check the update panel for errors. Desktop updates leave your [VPS agent](vps.en.md#updating-an-agent) untouched.

Windows updates use `pulse_pad-windows-x86_64.exe`. The updater renames the old image in place, validates the new window and rolls back if startup fails. Launch at login uses a shortcut in your own Startup folder. To uninstall, disable it, quit and delete the executable.

Turn off launch at login before removing or relocating the app. On Ubuntu, delete the downloaded executable or use `./uninstall.sh` in the source tree for a launcher installation. On Mac, quit and move PulsePad.app to the Trash. Your data stays in the directory above.

[Back to PulsePad](README.en.md) · [Set up a VPS](vps.en.md)
