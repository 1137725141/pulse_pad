#!/usr/bin/env python3
"""Exercise the release binary on an isolated X11 display and measure its RSS."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

LIMIT_BYTES = 50_000_000


def verify(binary, temp):
    config = Path(temp) / "config"
    notes = config / "pulse-pad"
    notes.mkdir(parents=True)
    memo_path = notes / "memos.json"
    memo_path.write_text(json.dumps({
        "tasks": [{"text": "复习中文", "done": False, "starred": False}],
        "scratch": "桥梁温度\n",
    }, ensure_ascii=False))
    (notes / "config.toml").write_text('[network.aliases]\nlo = "本地回环"\n[network.overrides]\nlo = true\n')
    env = dict(os.environ, XDG_CONFIG_HOME=str(config), WINIT_UNIX_BACKEND="x11", WINIT_X11_SCALE_FACTOR="1")
    env.pop("WAYLAND_DISPLAY", None)
    app = subprocess.Popen([binary], env=env)
    peak = 0
    high_water = 0

    def sample():
        nonlocal peak, high_water
        if app.poll() is not None:
            raise RuntimeError(f"PulsePad exited early with {app.returncode}")
        status = Path(f"/proc/{app.pid}/status").read_text()
        rss = int(next(line.split()[1] for line in status.splitlines() if line.startswith("VmRSS:")))
        peak = max(peak, rss * 1024)
        hwm = int(next(line.split()[1] for line in status.splitlines() if line.startswith("VmHWM:")))
        high_water = max(high_water, hwm * 1024)

    def observe(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            sample()
            time.sleep(0.15)

    def xdo(*args):
        return subprocess.check_output(["xdotool", *map(str, args)], text=True, timeout=10).strip()

    def wait_for(check, message):
        end = time.monotonic() + 6
        while time.monotonic() < end:
            sample()
            if check():
                return
            time.sleep(0.1)
        raise RuntimeError(message)

    try:
        win = xdo("search", "--sync", "--onlyvisible", "--pid", app.pid, "--name", "^PulsePad$").splitlines()[0]
        xdo("windowfocus", "--sync", win)

        def click(x, y):
            xdo("mousemove", "--window", win, x, y, "click", "1")

        def geometry():
            pairs = xdo("getwindowgeometry", "--shell", win).splitlines()
            return dict(pair.split("=", 1) for pair in pairs if "=" in pair)

        def drawer(y):
            click(145, y)
            wait_for(lambda: int(geometry()["HEIGHT"]) > base + 110, "drawer did not expand")
            observe(2.3)
            click(145, y)
            wait_for(lambda: int(geometry()["HEIGHT"]) == base, "drawer did not collapse")
            observe(0.25)

        observe(1)
        geom = geometry()
        base = int(geom["HEIGHT"])
        if geom["WIDTH"] != "320" or not 360 <= base <= 420:
            raise RuntimeError(f"unexpected collapsed geometry: {geom}")
        observe(60)
        for y in (109, 190, 271, 352):
            drawer(y)
        click(292, 22)
        wait_for(lambda: int(geometry()["HEIGHT"]) > base + 150, "card editor did not open")
        observe(0.3)
        click(48, 157)    # Hide CPU, then move it below memory.
        click(284, 157)
        click(292, 22)
        wait_for(lambda: int(geometry()["HEIGHT"]) == base - 81, "card visibility was not applied")
        settings = (notes / "config.toml").read_text()
        if 'hidden = ["cpu"]' not in settings or settings.index('"memory"') > settings.index('"cpu"'):
            raise RuntimeError("card order or visibility was not saved")
        click(292, 22)
        observe(0.4)
        click(48, 267)
        click(255, 267)
        click(292, 22)
        wait_for(lambda: int(geometry()["HEIGHT"]) == base, "card editor did not restore CPU")
        xdo("key", "ctrl+2")
        observe(0.4)
        click(260, 22)
        xdo("type", "verify persisted task")
        xdo("key", "Return")

        def memo_contains_task():
            return memo_path.exists() and any(
                t["text"] == "verify persisted task" for t in json.loads(memo_path.read_text())["tasks"]
            )

        wait_for(memo_contains_task, "task was not saved after debounce")
        click(284, 188)  # Star the newly added second row.
        wait_for(lambda: json.loads(memo_path.read_text())["tasks"][1]["starred"], "star was not saved")
        click(30, 159)   # The starred task is now first.
        wait_for(lambda: json.loads(memo_path.read_text())["tasks"][1]["done"], "completion was not saved")
        click(292, 22)
        click(257, 92)
        wait_for(lambda: len(json.loads(memo_path.read_text())["tasks"]) == 1, "completed task was not cleared")
        click(292, 22)
        click(65, 315)
        xdo("key", "ctrl+End")
        xdo("type", "scratch persists")
        xdo("key", "ctrl+1")
        wait_for(lambda: int(geometry()["HEIGHT"]) == base, "Ctrl+1 from the editor failed")
        xdo("key", "ctrl+2")
        observe(0.4)
        click(95, 315)
        xdo("key", "ctrl+End")
        xdo("type", ".")
        xdo("key", "ctrl+w")
        app.wait(timeout=5)
        if app.returncode or json.loads(memo_path.read_text())["scratch"] != "桥梁温度\nscratch persists.":
            raise RuntimeError("scratchpad was not flushed on exit")
        print(f"Peak sampled VmRSS: {peak / 1_000_000:.2f} MB  |  collapsed: 320 × {base}")
        print(f"Kernel VmHWM: {high_water / 1_000_000:.2f} MB")
        if max(peak, high_water) > LIMIT_BYTES:
            raise RuntimeError("RSS exceeded 50 MB")
    finally:
        if app.poll() is None:
            app.terminate()
            try:
                app.wait(timeout=3)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()


if __name__ == "__main__":
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/pulse-pad").resolve()
    with tempfile.TemporaryDirectory(prefix="pulse-pad-check-") as temp:
        verify(binary, temp)
