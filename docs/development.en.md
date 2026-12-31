[PulsePad home](README.en.md) · [Desktop guide](guide.en.md) · [VPS guide](vps.en.md) · **Development** · [简体中文](development.md)

# Build and test PulsePad

For everyday use, [download a prebuilt release](README.en.md#download-and-run). For development, run the commands below from the repository root with stable Rust. The manifest specifies Rust 1.85 as the minimum. The first build needs network access for the locked dependencies, including a pinned softbuffer Git revision.

PulsePad uses Slint with Winit and software rendering. Native collectors read operating system counters directly. The bundled Noto glyphs are covered by the [SIL Open Font License](../ui/assets/OFL.txt).

[Windows](#windows) · [Ubuntu](#ubuntu) · [Apple Silicon](#apple-silicon) · [Tests](#offline-tests) · [Performance](#reading-the-benchmarks) · [Endurance](#optional-eight-hour-test)

## Changes in v1.12.0

- New and legacy profiles default to English when no valid language is set. Switch between eight languages at the top of Settings. See the [localization guide](i18n.md) for catalogs, font subsets and screenshot checks.
- Click **−** between Settings and Close to enter Mini from any page. Double-clicking the empty title bar still toggles Mini. Click a measurement in Mini for details.
- **About PulsePad** in Settings includes the offline GPL text and searchable third-party notices. PulsePad uses GPL-3.0-only. Check [license reviews and corresponding source](licensing.md) before distribution.

## Private builds and public history

Use Python 3.10+ and [the release builder](../scripts/build_release.py) for any binary you share. It preserves compiler flags, remaps project, dependency, home and toolchain paths, then checks the executable. Plain Cargo builds can retain local paths. The macOS and Windows packaging scripts check the final files too. Never upload a binary rejected by the scanner.

Enable the local Git hooks in each new clone with `git config --local core.hooksPath .githooks`. Use the repository's GitHub noreply identity, never a personal mailbox. Before pushing, run `python3 -B scripts/test_public.py` and `python3 -B scripts/check_public.py --history` in a full checkout. Keep hostnames, credentials, local settings, history bundles and optional private denylist files outside Git. After a privacy rewrite, start with a fresh clone. Reapply reviewed local changes individually and never merge an old clone.

## Windows

Use stable Rust with the x64 MSVC toolchain, Visual Studio C++ Build Tools and a Windows SDK. From PowerShell, build the same standalone executable as CI. The package script verifies the version, architecture and GUI subsystem and launches a temporary window.

```powershell
$env:RUSTFLAGS = '-Dwarnings -C target-feature=+crt-static'
python -B scripts/build_release.py --target x86_64-pc-windows-msvc
./scripts/package_windows.ps1 -Binary target/x86_64-pc-windows-msvc/release/pulse_pad.exe
```

The output is `target/windows/pulse_pad-windows-x86_64.exe`. Windows CI runs the offline tests, tests a packaged upgrade and rollback and uses [.github/check_windows.py](../.github/check_windows.py) for an isolated real-window test. Each usage sample follows a ten-second warm-up and covers at least 61 seconds.

## Ubuntu

Use an X11 or Wayland desktop session. Only the package installation requires administrator privileges.

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-0
python3 -B scripts/build_release.py
./target/release/pulse_pad
```

By default, a local build shares the data directory and instance lock with your installed app. To try it with an independent window, use temporary data. The following command removes that session's data at exit.

```sh
(
  set -eu
  sandbox=$(mktemp -d)
  trap 'rm -rf -- "$sandbox"' EXIT
  PULSE_PAD_CONFIG_DIR="$sandbox/pad" XDG_CONFIG_HOME="$sandbox" ./target/release/pulse_pad
)
```

**Desktop launcher.** When ready, run [`./install.sh`](../install.sh) yourself. It rebuilds, stops your existing installed or in-tree instance, replaces `~/.local/bin/pulse_pad` and installs the desktop entry and icon. Search for PulsePad in the application menu. Enable login startup under **Startup & tray**. The [uninstaller](../uninstall.sh) removes the executable, icon, launcher and autostart entry and leaves your data in place.

## Apple Silicon

Install Xcode Command Line Tools, Rust and Homebrew on an Apple Silicon Mac. The following steps build the app, generate icons, sign the bundle and verify the result.

```sh
brew install librsvg
rustup target add aarch64-apple-darwin
scripts/package_macos_app.sh
```

[The packaging script](../scripts/package_macos_app.sh) produces `PulsePad-macos-arm64.tar.gz` for initial installation and `pulse_pad-macos-arm64` for the updater under `target/macos/`. The distributed app runs without developer tools.

## Offline tests

Run `cargo fetch --locked` once to populate the dependency cache. Run the suite and Release build in order with isolated test data.

```sh
(
  set -eu
  sandbox=$(mktemp -d)
  trap 'rm -rf -- "$sandbox"' EXIT
  export PULSE_PAD_CONFIG_DIR="$sandbox/pad" XDG_CONFIG_HOME="$sandbox"
  cargo test --locked --offline -j 2 -- --test-threads=1
  python3 -B scripts/build_release.py --offline --target-dir target
  test -x target/release/pulse_pad
)
```

The suite exercises Slint controls in a software window, including settings, rankings and saving edits. Update tests cover verification, replacement and rollback. If Clippy is installed, run `cargo clippy --locked --offline -j 2 --all-targets -- -D warnings` as well.

### Ubuntu desktop checks

The VPS installer tests use simulated services and temporary data. The window tests use independent virtual displays. Portal checks run on a private test bus.

```sh
sudo apt install xvfb xauth xdotool x11-apps x11-utils python3-tk python3-dbus python3-gi python3-fonttools python3-pil dbus-daemon jwm xcompmgr fonts-dejavu-core
python3 .github/check_vps_setup.py
(
  set -eu
  sandbox=$(mktemp -d)
  trap 'rm -rf -- "$sandbox"' EXIT
  export PULSE_PAD_CONFIG_DIR="$sandbox/pad" XDG_CONFIG_HOME="$sandbox"
  export DBUS_SESSION_BUS_ADDRESS=disabled:
  screen="-screen 0 800x800x24 -dpi 96 -noreset"
  xvfb-run -a -s "$screen" cargo test --locked --offline -j 2 --bin pulse_pad x11_frames:: -- --ignored --nocapture --test-threads=1
  xvfb-run -a -s "$screen" /usr/bin/python3 -B .github/check_portal.py
  xvfb-run -a -s "$screen" python3 .github/check_desktop.py
)
```

- **Rendering.** Compare partial and full repaints at both UI sizes on 1× and 2× displays. Check heap growth after 32,768 frames and release of the shared canvas.
- **Interaction.** Exercise the desktop window class, single-instance toggle, pinning, edge hiding, click-through recovery, screen lock, clipboard pause, card details and saving notes. Switch between **CPU + RAM** and **All** to check window height, discrete GPU card visibility and saved card order. Pixel checks cover opacity and light-theme contrast.
- **Resource use.** Exercise both CPU and Memory rankings by app and process, plus monthly and live network rankings. The six open views run for 60 seconds each with one-second updates. Separate processes cover dark and light dashboards, Mini and the hidden window.

### Native Mac checks

```sh
export SLINT_SCALE_FACTOR=2
cargo bench --locked --offline -j 2 --bench macos_resources -- --appearance
for mode in dashboard daylight mini background
do
  cargo bench --locked --offline -j 2 --bench macos_resources -- "--$mode"
done
cargo bench --locked --offline -j 2 --bench macos_resources
```

AppKit tests check glass rendering, both scale presets and the immediate cost of opening CPU after resizing. They then measure the four resident modes and six open views. The renderer reuses the canvas at the same size and copies pixels if Quartz is still reading them. In the logs, `draws` counts buffer acquisitions, `reused` counts reuses, `copies` counts whole-frame copies, `presented` counts actual submissions and `partial` counts submissions with a smaller repaint region.

## Reading the benchmarks

These historical results were recorded by Desktop CI for v1.9.0. The original run log is no longer publicly available. See the [workflow definition for that version](https://github.com/1137725141/pulse_pad/blob/v1.9.0/.github/workflows/ci.yml) for the test procedure. Each resident mode ran in its own process, with a ten-second warm-up and at least 61 seconds of measurement. Memory is the process peak since launch in decimal MB. CPU is the interval average relative to one logical core.

Each cell shows **CPU / peak memory**. Ubuntu reports VmHWM and macOS reports physical footprint.

| Mode | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| Dark | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Light | 0.197% / 22.08 MB | 1.071% / 24.87 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| Hidden | 0.033% / 22.38 MB | 0.133% / 24.68 MB |
| Open views¹ | 0.78% / 27.13 MB | 2.58% / 37.16 MB |

¹ Each figure in the last row is the highest value across the six open views. CPU and memory may peak in different views. macOS also logs raw RSS for diagnosis. The checks require CPU below 3% of one core, Linux VmRSS and VmHWM and macOS physical footprint below 50,000,000 bytes, and Mac steady-state net growth of at most 512 KiB. Results vary with hardware, screen scale, process count and load.

## Optional eight-hour test

After building Release and installing the Ubuntu desktop test tools, run the [endurance check](../.github/check_stability.py) on its own. It uses a temporary configuration and a loopback agent. Choose an unused filename for the report.

```sh
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96 -noreset" \
  python3 -B .github/check_stability.py --appearance --inspect --report target/stability.json
```

- The default is eight hours with 120-second segments. `--appearance` switches themes and tests fading. `--inspect` exercises pinning, resource trends and connection diagnostics. Add `--seconds 120 --segment 3` for a short workflow check.
- The script tracks CPU, VmRSS, anonymous resident memory, threads and file descriptors. Cached process handles must return to zero when the drawer closes. The CPU gate applies to complete observations of at least 60 seconds.
- On a later run, replace the report option with `--compare target/stability.json --report target/stability-next.json`. Keep the scenarios, flags, segment size, run duration and environment consistent.

## Distribution

[Desktop CI](../.github/workflows/ci.yml) runs on pushes to main and pull requests. The Mac job also checks signing and exercises a packaged app upgrade and rollback. The endurance check runs independently.

[The release workflow](../.github/workflows/release.yml) checks the tag, build commit, compiler version and license reviews. It rebuilds the source archive with an empty Cargo cache. One SHA-256 list covers all five desktop downloads and the versioned source and license archives. The `pulse_pad` download is identical to `pulse_pad-linux-x86_64` for older Linux clients. The Mac bundle and update executable come from a single signing pass. See [AGENTS.md](../AGENTS.md) for repository checks and release rules.

[Back to PulsePad](README.en.md) · [Desktop guide](guide.en.md) · [VPS guide](vps.en.md)
