"""Optional Xvfb endurance test. Independent of release and push workflows."""
import argparse
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import tempfile
import time

from check_desktop import output, process, wait_for, compositor_ready, capture


def read_stats(pid):
    base = Path(f"/proc/{pid}")
    fields = (base / "stat").read_text().rsplit(")", 1)[1].split()
    status = dict(line.split(":", 1) for line in (base / "status").read_text().splitlines())
    return dict(ticks=int(fields[11]) + int(fields[12]),
                rss=int(status["VmRSS"].split()[0]) * 1024,
                anon=int(status["RssAnon"].split()[0]) * 1024,
                peak=int(status["VmHWM"].split()[0]) * 1024,
                threads=int(status["Threads"]), **descriptors(base))


def descriptors(base):
    # Top drawers deliberately cache a bounded number of procfs descriptors.
    # Separate those from pipes and other handles. Never log any target path.
    count = cached = 0
    for entry in (base / "fd").iterdir():
        try:
            target = os.readlink(entry)
        except FileNotFoundError:
            continue
        count += 1
        parts = target.removesuffix(" (deleted)").split("/")
        if (len(parts) == 4 and parts[1] == "proc" and parts[2].isdecimal()
                and parts[3] in ("stat", "statm")):
            cached += 1
    return dict(fds=count, pid_files=cached, other_fds=count - cached)


def exercise(app, agent, env, binary, seconds, segment, appearance):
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

    win = window()
    started = time.monotonic()
    deadline = started + seconds
    baseline = {}
    cycles = 0
    light = False
    switches = 0
    worst = dict(rss=0, anon=0, threads=0, fds=0, other_fds=0)
    while time.monotonic() < deadline:
        for mode, size in [("dashboard", 310), ("mini", 36), ("hidden", 0), ("memo", 391),
                           ("vps", 216), ("cpu", 530), ("memory", 548)]:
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
            if size:
                height(size)
            if appearance and size > 36:
                # Five changes per cycle exercise both palettes in each scenario.
                # Read the actual glass, not just the persisted preference.
                click(213, 19)
                light = not light
                wait_for(lambda: ((capture(win)(176, 8) & 255) > 128) == light, "theme change")
                height(size)
                switches += 1
            start = time.monotonic()
            first = read_stats(app.pid)
            stop = min(start + segment, deadline)
            while time.monotonic() < stop:
                time.sleep(min(5, max(0, stop - time.monotonic())))
                if app.poll() is not None or agent.poll() is not None:
                    raise RuntimeError("unexpected exit")
            last = read_stats(app.pid)
            elapsed = time.monotonic() - start
            cpu = 100 * (last.pop("ticks") - first["ticks"]) / os.sysconf("SC_CLK_TCK") / elapsed
            full = elapsed >= segment - 0.05
            if full:
                if last["pid_files"] > (512 if mode in ("cpu", "memory") else 0):
                    raise RuntimeError(f"unexpected procfs handle retention in {mode}")
                if cycles >= 1:
                    initial = baseline.setdefault(mode, last)
                    for field in worst:
                        delta = last[field] - initial[field]
                        worst[field] = max(worst[field], delta)
            print(json.dumps(dict(mode=mode, cycle=cycles, light=light,
                                  at=round(time.monotonic() - started, 2), elapsed=round(elapsed, 2),
                                  cpu=round(cpu, 3), **last)), flush=True)
            if last["peak"] >= 50_000_000 or (elapsed >= 60 and cpu >= 3):
                raise RuntimeError(f"resource limit exceeded in {mode}")
            if mode == "mini":
                click(180, 18, 2)
                height(310)
            elif mode == "hidden":
                subprocess.run([binary], env=env, check=True, timeout=5)
                win = window()
                height(310)
            elif mode == "vps":
                click(35, 19)
                height(310)
            elif mode in ("cpu", "memory"):
                click(145, 72 if mode == "cpu" else 138)
                height(310)
        cycles += 1
    print(json.dumps(dict(max_growth=worst, baseline_modes=len(baseline), switches=switches,
                          elapsed=round(time.monotonic() - started))), flush=True)
    if worst["rss"] > 4 * 1024**2 or worst["threads"] > 3 or max(worst["fds"], worst["other_fds"]) > 6:
        raise RuntimeError("inspect same-mode growth in the sample log")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=8 * 3600)
    parser.add_argument("--segment", type=int, default=120)
    parser.add_argument("--appearance", action="store_true",
                        help="switch palettes before each full panel and exercise pointer fade")
    args = parser.parse_args()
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
                        exercise(app, agent, env, binary, args.seconds, args.segment, args.appearance)


if __name__ == "__main__":
    main()
