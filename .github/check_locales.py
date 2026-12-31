"""Exercise the Release UI on a private Xvfb screen (at least 800x1000)."""
import argparse
import itertools
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import time
from contextlib import contextmanager

from check_desktop import capture, compositor_ready, contrast, output, process, wait_for

CODES = ("en", "zh-CN", "zh-TW", "ja", "ko", "es", "fr", "pt-BR")
FIELDS = ("VmRSS", "VmHWM", "RssAnon", "RssFile", "Pss", "Private_Dirty")


def memory(pid):
    base = Path("/proc", str(pid))
    values = {line.split(":")[0]: int(line.split()[1])
              for fn in ["status", "smaps_rollup"] for line in (base / fn).read_text().splitlines()
              if line.split(":")[0] in FIELDS}
    assert values["VmHWM"] * 1024 < 50_000_000, values
    return {key: values[key] for key in FIELDS}


def screenshot(window, path):
    """Preserve the application's own ARGB pixels, with no WM decoration."""
    from PIL import Image

    data = subprocess.check_output(["xwd", "-id", window, "-silent", "-nobdrs"], timeout=8)
    fields = struct.unpack_from(">25I", data)
    assert fields[3] == fields[11] == 32 and fields[7] == 0
    start = fields[0] + 12 * fields[19]
    Image.frombytes("RGBa", fields[4:6], data[start:], "raw", "BGRa", fields[12]).convert("RGBA").save(path)


class Window:
    def __init__(self, child, root, zoom, scale):
        self.child = child
        self.config = root / "config.toml"
        self.factor = zoom / 100 * scale
        self.win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid", child.pid,
                          "--name", "^PulsePad$").splitlines()[0]
        output("xdotool", "windowactivate", "--sync", self.win)
        self.size(310)
        wait_for(lambda: capture(self.win)(self.px(165), self.px(8)) > 0, "initial frame")

    def px(self, n):
        return round(n * self.factor)

    def geometry(self):
        size = output("xdotool", "getwindowgeometry", "--shell", self.win)
        values = dict(line.split("=", 1) for line in size.splitlines())
        return tuple(int(values[key]) for key in ("X", "Y", "WIDTH", "HEIGHT"))

    def size(self, height):
        def matches():
            _, _, w, h = self.geometry()
            return w == self.px(320) and abs(h - self.px(height)) <= 1
        wait_for(matches, f"wrong size for {height} at {self.factor}")

    def click(self, x, y, double=False):
        action = ("click", "--repeat", 2, "--delay", 120, 1) if double else ("mousedown", 1, "mouseup", 1)
        output("xdotool", "mousemove", "--window", self.win, self.px(x), self.px(y), *action)
        time.sleep(.032)

    def idle(self):
        output("xdotool", "mousemove", 2, 2)
        time.sleep(.15)

    def language(self, code):
        wait_for(lambda: f'language = "{code}"' in self.config.read_text(), f"language not saved: {code}")

    def settings(self):
        self.click(247, 19)
        self.size(428)

    def assert_text(self, x, y, width, height, light=False, minimum=2.5):
        box = tuple(map(self.px, (x, y, width, height)))
        ratio = contrast(capture(self.win), box, 0 if light else 255)
        assert ratio >= minimum, (box, ratio)


@contextmanager
def launch(binary, root, code=None, theme="dark", zoom=100, scale=1, high=False):
    root.mkdir(exist_ok=True)
    config = root / "config.toml"
    if not config.exists():
        config.write_text((f'language = "{code}"\n' if code else "") +
                          f'theme = "{theme}"\nui_scale_percent = {zoom}\n'
                          f'high_contrast = {str(high).lower()}\n'
                          'auto_check_updates = false\nrefresh_seconds = 1\n'
                          '[network]\ninclude = ["lo"]\nexclude = []\nselected = "lo"\n'
                          '[network.aliases]\nlo = "Loopback"\n')
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS="disabled:", XDG_CONFIG_HOME=str(root),
               PULSE_PAD_CONFIG_DIR=str(root), WINIT_X11_SCALE_FACTOR=str(scale))
    env.pop("WAYLAND_DISPLAY", None)
    with process([binary], env=env) as child:
        window = Window(child, root, zoom, scale)
        yield window
        window.click(297, 19)
        assert child.wait(timeout=5) == 0


def exercise(window, directory, code, light, extended):
    # Probe the actual captions, away from the selected segment outline.
    centers = {
        "en": (41, 96, 139), "es": (41, 96, 139), "pt-BR": (41, 96, 139),
        "zh-CN": (32, 73, 113), "zh-TW": (32, 73, 113),
        "ja": (44, 89, 129), "ko": (37, 81, 120), "fr": (33, 80, 125),
    }[code]
    def snap(page):
        window.idle()
        # Sample the text alone. The surrounding selection border can hide
        # low-contrast strokes in a measurement of the entire button.
        center = {"monitor": centers[0], "memo": centers[1], "vps": centers[2]}.get(page)
        if center:
            window.assert_text(center - 14, 12, 28, 14, light, minimum=3.0)
        if directory:
            directory.mkdir(parents=True, exist_ok=True)
            screenshot(window.win, directory / f"{page}.png")

    def click(*args):
        window.click(*args)

    snap("monitor")
    for x, w in [(x - 15, 30) for x in centers] + [(263, 18)]:
        window.assert_text(x, 9, w, 21, light)
    click(272, 19)
    window.size(36)
    snap("mini")
    click(300, 18)
    snap("timer")
    click(18, 18)
    click(103, 18, True)
    window.size(310)
    click(centers[1], 19)
    window.size(391)
    snap("memo")
    if extended:
        click(100, 96)
        output("xdotool", "type", "--delay", 12, "Review test")
        output("xdotool", "key", "Return")
        click(223, 144)
        snap("reminder")
        window.assert_text(25, 211, 100, 40, light)
        click(159, 101)
        snap("focus")
        click(270, 102)
        click(250, 57)
        snap("clips")
        click(145, 56)
        snap("notes")
        click(274, 93)
        snap("editor")
        output("xdotool", "key", "ctrl+f")
        snap("search")
        output("xdotool", "key", "Escape")
    click(centers[2], 19)
    window.size(398)
    snap("vps")
    if extended:
        click(188, 56)
        snap("guide")
        window.assert_text(20, 351, 257, 32, light)
        click(36, 55)
        click(265, 53)
        snap("vps-edit")
        click(222, 94)
        snap("resource")
        click(265, 55)
        snap("warning")
        window.assert_text(15, 292, 271, 28, light)
        click(167, 362)
        snap("policy")
        click(36, 55)
        click(36, 55)
        window.size(398)
    window.settings()
    snap("settings")
    click(123, 90)
    snap("languages")
    for i in range(8):
        window.assert_text(32, 122 + i * 33, 170, 24, light)
    click(147, 133 + 33 * CODES.index(code))
    click(110, 397)
    snap("about")
    window.assert_text(36, 298, 220, 26, light)
    click(95, 311)
    snap("license")
    window.assert_text(30, 150, 230, 62, light)
    click(133, 390)
    snap("next")
    click(48, 130)
    click(86, 340)
    snap("notices")
    click(120, 161)
    output("xdotool", "type", "--delay", 15, "slint-build")
    output("xdotool", "key", "Return")
    snap("slint")
    window.assert_text(32, 156, 220, 48, light)
    click(44, 130)
    click(44, 130)
    click(90, 95)
    if extended:
        for index, name in enumerate(["theme", "metrics", "network", "pill", "tray", "privacy", "updates"]):
            click(106, 131 + index * 38)
            snap(name)
            click(39, 19)
            window.size(310)
            window.settings()
    click(40, 19)
    window.size(310)
    click(171, 19, True)
    window.size(36)
    click(103, 18, True)
    window.size(310)
    return memory(window.child.pid)


def cycle_mini(window):
    # The same native window should keep both its rectangle and its EWMH state.
    output("xdotool", "windowmove", "--sync", window.win, 44, 48)
    wait_for(lambda: window.geometry()[:2] == (44, 48), "initial Mini position")
    # The first switch is intentionally inside the position-save debounce.
    original = window.geometry()
    for cycle in range(100):
        window.click(272, 19)
        window.size(36)
        x, y, width, height = window.geometry()
        assert (x, y, width, height) == (*original[:3], window.px(36)), (cycle, window.geometry(), original)
        window.click(103, 18, True)
        window.size(310)
        assert window.geometry() == original, cycle
        assert "_NET_WM_STATE_ABOVE" in output("xprop", "-id", window.win, "_NET_WM_STATE")

    # Moving the pill near the bottom must clamp the larger window without
    # losing the pill's own position when it is collapsed again.
    window.click(272, 19)
    window.size(36)
    _, screen_height = map(int, output("xdotool", "getdisplaygeometry").split())
    bottom = screen_height - window.px(36) - 28
    output("xdotool", "windowmove", "--sync", window.win, 95, bottom)
    wait_for(lambda: window.geometry()[:2] == (95, bottom), "move Mini to screen edge")
    window.click(103, 18, True)
    window.size(310)
    x, y, width, height = window.geometry()
    assert x == 95 and y + height == screen_height and width == original[2], window.geometry()
    window.click(272, 19)
    window.size(36)
    wait_for(lambda: window.geometry()[:2] == (95, bottom), "Mini lost its edge anchor")
    window.click(103, 18, True)
    window.size(310)


def stress(binary, root):
    def record(label):
        results[label] = memory(window.child.pid)
        print(label, results[label], flush=True)

    results = {}
    for code in (None, *CODES):
        with launch(binary, root / (code or "default"), code) as window:
            window.idle()
            time.sleep(10)
            record(code or "default")
    with launch(binary, root / "session") as window:
        window.settings()
        # Drive the same keyboard path as the real menu. Confirm every atomic save.
        for index in range(1, 1001):
            output("xdotool", "key", "--delay", 10, "Down", "Return")
            window.language(CODES[index % len(CODES)])
            if index in (8, 100) or index % 100 == 0:
                window.idle()
                record(f"switch-{index}")
        time.sleep(60)
        record("idle-60")
        for cycle in range(1, 101):
            window.click(110, 397)
            window.assert_text(36, 298, 220, 26)
            window.click(95, 311)
            window.click(48, 130)
            window.click(86, 340)
            window.click(89, 190)
            window.click(48, 130)
            window.click(48, 130)
            window.click(90, 95)
            if cycle in (1, 10, 25, 50, 75, 100):
                window.idle()
                record(f"about-{cycle}")
        window.click(272, 19)
        window.size(36)
        window.idle()
        time.sleep(10)
        record("mini")
        window.click(103, 18, True)
        window.size(428)
        window.click(147, 90)
        window.click(112, 133 + 33 * 6)
        window.language("fr")
    with launch(binary, root / "session") as window:
        window.settings()
        output("xdotool", "key", "Down", "Return")
        window.language("pt-BR")
    for zoom in (85, 100):
        with launch(binary, root / f"mini-{zoom}", zoom=zoom) as window:
            cycle_mini(window)
            record(f"mini-{zoom}-100")
    for begin, end in [("switch-100", "idle-60"), ("about-10", "about-100")]:
        for key in ("Private_Dirty", "RssAnon"):
            assert results[end][key] - results[begin][key] <= 512, (key, begin, end)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/release/pulse_pad"))
    parser.add_argument("--captures", type=Path)
    parser.add_argument("--stress", action="store_true")
    parser.add_argument("--report", type=Path)
    parser.add_argument("--extended", action="store_true")
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve()
    results = {}
    with tempfile.TemporaryDirectory(prefix="pad_locales_") as directory:
        root = Path(directory)
        wm = root / "jwm.xml"
        wm.write_text("<JWM><Desktops width='1' height='1'/><FocusModel>click</FocusModel></JWM>")
        with process(["jwm", "-f", wm]):
            wait_for(lambda: "window id" in output("xprop", "-root", "_NET_SUPPORTING_WM_CHECK"), "wm")
            with process(["xcompmgr", "-n"]) as compositor:
                wait_for(lambda: compositor_ready(compositor), "compositor")
                if args.stress:
                    results = stress(binary, root)
                else:
                    for code, theme, zoom, scale, high in itertools.product(
                            CODES, ("dark", "light"), (100, 85), (1, 2),
                            (False, True) if args.extended else (False,)):
                        tag = f"{code}_{theme}_{zoom}_{scale}x" + ("_contrast" if high else "")
                        with launch(binary, root / tag, code, theme, zoom, scale, high) as window:
                            dest = args.captures / tag if args.captures else None
                            results[tag] = exercise(window, dest, code, theme == "light", args.extended)
                            print(tag, results[tag]["VmHWM"], flush=True)
                        if args.smoke:
                            break
    if args.report:
        args.report.write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    main()
