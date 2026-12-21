"""Optional Xvfb endurance test. Independent of release and push workflows."""
import argparse
import json
import os
from pathlib import Path
import secrets
import socket
import statistics
import subprocess
import tempfile
import time

from check_desktop import output, process, wait_for, compositor_ready, capture, contrast
from linux_resources import read_stats, cpu_percent


TRACKED = ("rss", "anon", "threads", "fds", "other_fds")


def summarize(points):
    """Exclude first-cycle initialization from sustained growth and CPU."""
    stable = [p for p in points if p["cycle"] > 0] or points
    first, last = stable[0], stable[-1]
    span = last["at"] - first["at"]
    # Compare median endpoints to make transient allocator/worker activity
    # distinguishable from sustained growth. Keep the raw peak and net delta.
    n = max(1, len(stable) // 4)
    def median(rows, field):
        return statistics.median(row[field] for row in rows)
    return dict(segments=len(points), seconds=round(span, 2), rss_start=first["rss"],
                rss_end=last["rss"], rss_peak=max(row["rss_peak"] for row in points),
                cpu_mean=round(statistics.mean(row["cpu"] for row in stable), 4),
                cpu_max=max(row["cpu"] for row in points),
                delta={key: last[key] - first[key] for key in TRACKED},
                median_delta={key: median(stable[-n:], key) - median(stable[:n], key)
                              for key in TRACKED})


def compare(report, prior):
    if prior.get("schema") != report["schema"] or any(
            prior.get(k, False) != report[k] for k in ("appearance", "inspect", "segment")):
        raise ValueError("report version, scenarios and segment length must match")
    return {
        mode: {key: round(stats[key] - prior["modes"][mode][key], 4)
               for key in ("cpu_mean", "cpu_max", "rss_peak", "rss_end")}
        for mode, stats in report["modes"].items() if mode in prior["modes"]
    }


def exercise(app, agent, env, binary, seconds, segment, appearance, inspect):
    def visible():
        return subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(app.pid)],
                              stdout=subprocess.DEVNULL, timeout=4).returncode == 0

    def window():
        return output("xdotool", "search", "--sync", "--onlyvisible", "--pid", app.pid,
                      "--name", "^PulsePad$").splitlines()[0]

    def height(px):
        sizes = (530, 552) if px == 530 else (px,)
        wait_for(lambda: any(f"320x{h}" in output("xdotool", "getwindowgeometry", win) for h in sizes),
                 f"window did not reach {sizes}")

    def click(x, y, count=1):
        output("xdotool", "mousemove", "--window", win, x, y, "click", "--repeat", count,
               "--delay", 150, 1, "mousemove", 790, 790)

    def pinned():
        # Check presence only. No process names belong in endurance reports.
        return "watched_apps" in (Path(env["PULSE_PAD_CONFIG_DIR"]) / "config.toml").read_text()

    win = window()
    started = time.monotonic()
    deadline = started + seconds
    baseline = {}
    cycles = 0
    light = False
    worst = dict.fromkeys(TRACKED, 0)
    history = {}
    peak = dict(desktop=0, agent=0)
    switches = 0
    periodic_samples = 0
    scenarios = [("dashboard", 310), ("mini", 36), ("hidden", 0), ("memo", 391),
                 ("vps", 216), ("cpu", 530), ("memory", 548)]
    if inspect:
        scenarios.extend([("detail", 504), ("resources", 516)])
    while time.monotonic() < deadline:
        for mode, size in scenarios:
            if time.monotonic() >= deadline:
                break
            if mode == "mini":
                click(180, 18, 2)
            elif mode == "hidden":
                subprocess.run([binary], env=env, check=True, timeout=5)
                wait_for(lambda: not visible(), "hide failed")
            elif mode == "memo":
                click(81, 19)
            elif mode == "vps":
                click(133, 19)
            elif mode in ("cpu", "memory"):
                click(145, 72 if mode == "cpu" else 138)
            elif mode == "detail":
                click(144, 138)
                height(548)
                # Resizing precedes the worker reply. Wait for a numeric
                # value, not the loading label on the left of the first row.
                wait_for(lambda: contrast(capture(win), (209, 211, 88, 16)) > 2,
                         "no Memory entry to inspect")
                click(48, 219)
                height(504)
                click(260, 182)  # Pin only in this disposable configuration.
                wait_for(pinned, "watch not saved")
            elif mode == "resources":
                click(133, 19)
                height(216)
                click(82, 112)
                height(370)
                click(131, 85)
                height(516)
                click(278, 113)
            if size:
                height(size)
            if appearance and size > 36:
                # An odd number of changes per cycle exercises both palettes.
                # Read the actual glass, not just the persisted preference.
                click(213, 19)
                light = not light
                wait_for(lambda: ((capture(win)(176, 8) & 255) > 128) == light, "theme change")
                height(size)
                switches += 1
            start = time.monotonic()
            first = {label: read_stats(p.pid) for label, p in ((mode, app), ("agent", agent))}
            maxima = {label: reading["rss"] for label, reading in first.items()}
            stop = min(start + segment, deadline)
            while time.monotonic() < stop:
                time.sleep(min(5, max(0, stop - time.monotonic())))
                if app.poll() is not None or agent.poll() is not None:
                    raise RuntimeError("unexpected exit")
                periodic_samples += 1
                for label, child in ((mode, app), ("agent", agent)):
                    last = read_stats(child.pid)
                    maxima[label] = max(maxima[label], last["rss"])
                    role = "agent" if label == "agent" else "desktop"
                    peak[role] = max(peak[role], last["peak"])
                    if max(last["rss"], peak[role]) >= 50_000_000:
                        raise RuntimeError(f"memory limit exceeded in {label}")
                    if time.monotonic() - start >= 2:
                        allowed = 512 if label in ("cpu", "memory", "detail") else 0
                        if last["pid_files"] > allowed:
                            raise RuntimeError(f"unexpected PID handle retention in {label}")
            elapsed = time.monotonic() - start
            full = elapsed >= segment - 0.05
            for label, child in ((mode, app), ("agent", agent)):
                last = read_stats(child.pid)
                cpu = cpu_percent(first[label], last, elapsed)
                last.pop("ticks")
                if elapsed >= 60 and cpu >= 3:
                    raise RuntimeError(f"CPU limit exceeded in {label}")
                row = dict(cycle=cycles, at=round(time.monotonic() - started, 2),
                           elapsed=round(elapsed, 2), cpu=round(cpu, 4),
                           rss_peak=max(maxima[label], last["rss"]), **last)
                if full:
                    history.setdefault(label, []).append(row)
                    if cycles >= 1:
                        initial = baseline.setdefault(label, last)
                        for field in worst:
                            worst[field] = max(worst[field], last[field] - initial[field])
                print(json.dumps(dict(mode=label, light=light, **row)), flush=True)
            if mode == "mini":
                click(180, 18, 2)
                height(310)
            elif mode == "hidden":
                subprocess.run([binary], env=env, check=True, timeout=5)
                win = window()
                height(310)
            elif mode in ("vps", "resources"):
                if mode == "resources":
                    click(148, 228)  # Diagnosis replaces the existing chart.
                    height(516)
                click(35, 19)
                height(310)
            elif mode == "detail":
                click(260, 182)
                wait_for(lambda: not pinned(), "watch not removed")
                click(44, 182)
                height(548)
                click(144, 138)
                height(310)
            elif mode in ("cpu", "memory"):
                click(145, 72 if mode == "cpu" else 138)
                height(310)
        cycles += 1
    return dict(schema=1, seconds=seconds, segment=segment, appearance=appearance, inspect=inspect,
                elapsed=round(time.monotonic() - started, 2), max_growth=worst, peak_hwm=peak,
                observations=periodic_samples, switches=switches, baseline_modes=len(baseline),
                modes={label: summarize(rows) for label, rows in history.items()})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=8 * 3600)
    parser.add_argument("--segment", type=int, default=120)
    parser.add_argument("--appearance", action="store_true",
                        help="switch palettes before each full panel and exercise pointer fade")
    parser.add_argument("--inspect", action="store_true",
                        help="also exercise a local watch and the loopback host's 24-hour chart")
    parser.add_argument("--report", type=Path, help="save an anonymous JSON summary")
    parser.add_argument("--compare", type=Path, help="compare with an earlier --report file")
    args = parser.parse_args()
    prior = json.loads(args.compare.read_text()) if args.compare else None
    if prior is not None:
        compare(dict(schema=1, segment=args.segment, appearance=args.appearance,
                     inspect=args.inspect, modes={}), prior)
    if args.report and args.report.exists():
        parser.error("choose an unused report path")
    if min(args.seconds, args.segment) < 1:
        parser.error("durations must be positive")
    binary = Path("target/release/pulse_pad").resolve()
    with tempfile.TemporaryDirectory() as folder:
        temp = Path(folder)
        wm = temp / "jwm.xml"
        wm.write_text("<JWM><Desktops width='1' height='1'/></JWM>")
        env = dict(os.environ, XDG_CONFIG_HOME=folder, PULSE_PAD_CONFIG_DIR=folder,
                   WINIT_X11_SCALE_FACTOR="1", DBUS_SESSION_BUS_ADDRESS="disabled:")
        env.pop("WAYLAND_DISPLAY", None)
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            endpoint = "{}:{}".format(*sock.getsockname())
        key = temp / "session"
        key.write_text(secrets.token_hex(32))
        key.chmod(0o600)
        (temp / "config.toml").write_text(
            f"auto_fade = {str(args.appearance).lower()}\n"
            'auto_check_updates = false\n[[remote_hosts]]\nname = "Fixture"\n'
            f'url = "http://{endpoint}"\ntoken_file = "{key}"\n')
        with process(["jwm", "-f", wm]):
            wait_for(lambda: "window id" in output("xprop", "-root", "_NET_SUPPORTING_WM_CHECK"), "WM")
            with process(["xcompmgr", "-n"]) as compositor:
                wait_for(lambda: compositor_ready(compositor), "compositor")
                with process([binary, "--agent", "--listen", endpoint, "--token-file", key], env=env) as agent:
                    with process([binary], env=env) as app:
                        report = exercise(app, agent, env, binary, args.seconds,
                                          args.segment, args.appearance, args.inspect)
    if prior is not None:
        report["change_from_baseline"] = compare(report, prior)
    if args.report:
        with args.report.open("x") as output_file:
            json.dump(report, output_file, indent=2)
            output_file.write("\n")
    print(json.dumps(report), flush=True)
    worst = report["max_growth"]
    if worst["rss"] > 4 * 1024**2 or worst["threads"] > 3 or max(worst["fds"], worst["other_fds"]) > 6:
        raise RuntimeError("inspect same-mode growth in the sample log")


if __name__ == "__main__":
    main()
