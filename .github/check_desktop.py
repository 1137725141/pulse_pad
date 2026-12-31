"""Run inside an isolated X11 display with JWM and xcompmgr installed."""
import ctypes
from datetime import datetime
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager

from linux_resources import cpu_percent, read_stats


def output(*args):
    return subprocess.check_output([str(s) for s in args], timeout=8, text=True).strip()


@contextmanager
def process(args, **kwargs):
    child = subprocess.Popen(args, **kwargs)
    try:
        yield child
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=3)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


def wait_for(check, message):
    end = time.monotonic() + 6
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.08)
    raise AssertionError(message)


def compositor_ready(child):
    if child.poll() is not None:
        raise RuntimeError(f"xcompmgr exited during startup: {child.returncode}")
    x11 = ctypes.CDLL("libX11.so.6")
    x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XDefaultScreen.argtypes = [ctypes.c_void_p]
    x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    x11.XInternAtom.restype = ctypes.c_ulong
    x11.XGetSelectionOwner.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
    x11.XGetSelectionOwner.restype = ctypes.c_ulong
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
    display = x11.XOpenDisplay(None)
    if not display:
        return False
    try:
        selection = f"_NET_WM_CM_S{x11.XDefaultScreen(display)}".encode()
        atom = x11.XInternAtom(display, selection, True)
        return bool(atom and x11.XGetSelectionOwner(display, atom))
    finally:
        x11.XCloseDisplay(display)


def capture(win):
    data = subprocess.check_output(["xwd", "-id", win, "-silent", "-nobdrs"], timeout=8)
    fields = struct.unpack_from(">25I", data)
    assert fields[3] == fields[11] == 32
    start = fields[0] + 12 * fields[19]
    order = "little" if fields[7] == 0 else "big"

    def pixel(x, y):
        offset = start + y * fields[12] + x * 4
        return int.from_bytes(data[offset:offset + 4], order)
    return pixel


def alpha(win, x, y):
    return capture(win)(x, y) >> 24


def contrast(pixel, bounds, background=255):
    # X11 ARGB is premultiplied. Test the glyph on a contrasting desktop
    # (white behind dark mode, black behind the light glass).
    def luminance(x, y):
        argb = pixel(x, y)
        backdrop = (255 - (argb >> 24)) * background / 255
        rgb = [min(255, ((argb >> shift) & 255) + backdrop) / 255 for shift in (16, 8, 0)]
        linear = [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in rgb]
        return sum(v * weight for v, weight in zip(linear, (.2126, .7152, .0722)))

    x, y, width, height = bounds
    values = [luminance(i, j) for i in range(x, x + width) for j in range(y, y + height)]
    return (max(values) + .05) / (min(values) + .05)


def verify_resident(binary, temp):
    """Never reuse a process after opening a drawer or changing a theme."""
    for mode in ("dashboard", "daylight", "mini", "background"):
        config = temp / f"resident-{mode}"
        config.mkdir()
        light = mode == "daylight"
        theme = "light" if light else "dark"
        (config / "config.toml").write_text(
            f'theme = "{theme}"\nrefresh_seconds = 1\nauto_check_updates = false\n')
        env = dict(os.environ, XDG_CONFIG_HOME=str(config), PULSE_PAD_CONFIG_DIR=str(config),
                   WINIT_X11_SCALE_FACTOR="1", DBUS_SESSION_BUS_ADDRESS="disabled:")
        env.pop("WAYLAND_DISPLAY", None)
        with process([binary], env=env) as app:
            win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid", app.pid,
                         "--name", "^PulsePad$").splitlines()[0]
            wait_for(lambda: ((capture(win)(176, 8) & 255) > 128) == light,
                     f"wrong theme in {mode}")
            if mode == "mini":
                output("xdotool", "mousemove", "--window", win, 180, 18, "click", "--repeat", 2,
                       "--delay", 150, 1)
            if mode == "background":
                subprocess.run([binary], check=True, timeout=5, env=env)

            def expected_window():
                if mode == "background":
                    return subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(app.pid)],
                                          stdout=subprocess.DEVNULL, timeout=4).returncode == 1
                size = "320x36" if mode == "mini" else "320x310"
                return size in output("xdotool", "getwindowgeometry", win)

            wait_for(expected_window, f"wrong window in {mode}")
            output("xdotool", "mousemove", 790, 790)
            time.sleep(10)
            first = read_stats(app.pid)
            start = time.monotonic()
            peak = first["rss"]
            for _ in range(61):
                time.sleep(1)
                assert app.poll() is None, f"early exit in {mode}"
                last = read_stats(app.pid)
                peak = max(peak, last["rss"])
                assert not last["pid_files"], f"unexpected PID cache in {mode}"
            elapsed = time.monotonic() - start
            assert expected_window(), f"window changed in {mode}"
            percent = cpu_percent(first, last, elapsed)
            prefix = "::notice title=PulsePad resident::" if os.environ.get("GITHUB_ACTIONS") else ""
            print(f"{prefix}{mode} elapsed={elapsed:.1f}s cpu_percent={percent:.3f} "
                  f"rss_start={first['rss']} rss_end={last['rss']} peak_rss={peak} "
                  f"rss_delta={last['rss']-first['rss']:+d} peak_hwm={last['peak']} "
                  f"threads={last['threads']} fds={last['fds']}", flush=True)
            assert elapsed >= 61 and max(peak, last["peak"]) < 50_000_000 and percent < 3.0, mode


def verify(binary, temp):
    config = temp / "pulse_pad"
    config.mkdir()
    settings, notes = config / "config.toml", config / "memos.json"
    settings.write_text('auto_check_updates = false\n[network.aliases]\nlo = "本地回环"\n')
    notes.write_text(json.dumps({"tasks": [], "scratch": "桥梁温度\n"}, ensure_ascii=False))
    # The local Top 5 is calendar data. Exercise real hit targets even on an
    # idle display, without sending traffic to an external host.
    today = datetime.now().replace(hour=0, minute=0, second=0, microsecond=0)
    start = int(today.timestamp())
    month = int(today.replace(day=1).timestamp())
    counters = {f"Test {i}": {
        "today": {"up": i * 10**8, "down": (8 - i) * 10**8},
        "month": {"up": (8 - i) * 10**10, "down": i * 10**10},
    } for i in range(1, 8)}
    zero = {"up": 0, "down": 0}
    (config / "traffic.json").write_text(json.dumps({
        "boot": 0, "day": start, "month": month, "today": zero, "monthly": zero, "last": {},
        "apps": {"started": start, "by_name": counters},
    }))
    env = dict(os.environ, XDG_CONFIG_HOME=str(temp), PULSE_PAD_CONFIG_DIR=str(config), WINIT_X11_SCALE_FACTOR="1")
    env.pop("WAYLAND_DISPLAY", None)
    read_memo = lambda: json.loads(notes.read_text())
    peak_rss = peak_hwm = 0

    def window(app):
        win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid", app.pid, "--name", "^PulsePad$").splitlines()[0]
        output("xdotool", "windowactivate", "--sync", win)
        assert '"pulse_pad", "pulse_pad"' in output("xprop", "-id", win, "WM_CLASS")
        return win

    def geometry():
        return dict(s.split("=", 1) for s in output("xdotool", "getwindowgeometry", "--shell", win).splitlines() if "=" in s)

    def height(px):
        sizes = (530, 552) if px == 530 else (px,)  # optional local laptop battery row
        wait_for(lambda: int(geometry()["HEIGHT"]) in sizes, f"expected window height {sizes}, got {geometry()}")

    def tenth_row(card_center, grouped=True):
        # Sample both text columns in row ten, below the segmented control.
        y = card_center - 30 + 60 + 23 + 9 * 19 + (18 if card_center == 138 else 0)
        if card_center == 72 and geometry()["HEIGHT"] == "552":
            y += 22
        pixel = capture(win)
        return all(contrast(pixel, (x, y, width, 18)) >= 2.5
                   for x, width in [(21, 165), (233, 64) if grouped else (185, 76)])

    def click(x, y):
        output("xdotool", "mousemove", "--window", win, x, y, "click", 1)

    def key(keys):
        output("xdotool", "key", keys)

    def entered(text):
        output("xdotool", "type", "--clearmodifiers", text)

    def open_first_note():
        click(160, 54)
        click(58, 140)
        click(57, 148)

    def is_above():
        return "_NET_WM_STATE_ABOVE" in output("xprop", "-id", win, "_NET_WM_STATE")

    def sample():
        nonlocal peak_rss, peak_hwm
        assert app.poll() is None, f"early exit {app.returncode}"
        status = Path(f"/proc/{app.pid}/status").read_text()
        kb = lambda field: int(re.search(rf"^{field}:\s+(\d+)", status, re.M)[1])
        peak_rss = max(peak_rss, kb("VmRSS") * 1024)
        peak_hwm = max(peak_hwm, kb("VmHWM") * 1024)

    def observe(seconds):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            sample()
            time.sleep(0.15)

    def measure(drawer):
        def cpu_ticks():
            fields = Path(f"/proc/{app.pid}/stat").read_text().rsplit(")", 1)[1].split()
            return int(fields[11]) + int(fields[12])

        output("xdotool", "mousemove", 795, 796)
        observe(3)
        start, ticks = time.monotonic(), cpu_ticks()
        observe(60)
        cpu = (cpu_ticks() - ticks) * 100 / (os.sysconf("SC_CLK_TCK") * (time.monotonic() - start))
        print(f"{drawer}: {cpu:.2f}% of one core, peak VmRSS so far {peak_rss / 1e6:.2f} MB", flush=True)
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print(f"::notice title=PulsePad resources::{drawer} cpu_percent={cpu:.2f} "
                  f"peak_rss={peak_rss} peak_hwm={peak_hwm}", flush=True)
        assert cpu < 3.0, f"{drawer} exceeded its single-core budget"

    def setting(key, value):
        wait_for(lambda: f"{key} = {value}" in settings.read_text(), f"{key} did not persist")

    def card_list(key):
        match = re.search(rf'^{key}\s*=\s*\[([^\]]*)\]', settings.read_text(), re.M)
        return re.findall(r'"(\w+)"', match[1]) if match else None

    def hidden(*names):
        wait_for(lambda: sorted(card_list("hidden") or []) == sorted(names)
                 and card_list("hidden") is not None, "unexpected hidden cards")

    def reorder_cards(scale):
        before = geometry()
        original = ["cpu", "memory", "storage", "network", "gpu"]
        moved = ["network", "cpu", "memory", "storage", "gpu"]
        for start, end, expected in [(270, 72, moved), (72, 270, original)]:
            x = round(145 * scale)
            output("xdotool", "mousemove", "--window", win, x, round(start * scale), "mousedown", 1,
                   "mousemove", "--window", win, x, round(138 * scale),
                   "mousemove", "--window", win, x, round(end * scale), "mouseup", 1)
            wait_for(lambda: card_list("order") == expected, f"card drag failed at {scale}x")
            hidden("gpu")
            assert geometry() == before, "card drag moved or resized the window"

    with process([binary], env=env) as app:
        win = window(app)
        height(310)
        # The second invocation toggles this instance, then exits immediately.
        assert subprocess.run([binary], env=env, timeout=5).returncode == 0
        wait_for(lambda: subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(app.pid)],
                                         stdout=subprocess.DEVNULL).returncode != 0,
                 "singleton did not hide the first instance")
        assert subprocess.run([binary], env=env, timeout=5).returncode == 0
        win = window(app)
        output("xdotool", "mousemove", "--window", win, 180, 19, "click", "--repeat", 2, "--delay", 150, "1")
        height(36)
        def mini_readable():
            pixel = capture(win)
            return all(contrast(pixel, (x, 8, width, 20)) >= 4.5
                       for x, width in [(47, 39), (145, 43), (245, 41)])

        def paused_ring():
            pixel = capture(win)
            # The paused dial turns amber. Sample the ring, not the text.
            return any(((pixel(x, y) >> 16) & 255) - (pixel(x, y) & 255) > 90
                       for x in range(221, 239) for y in range(9, 27))

        wait_for(mini_readable, "missing Mini Pill CPU, GiB or timer digits")
        click(300, 18)
        click(124, 18)
        click(284, 18)
        setting("focus_minutes", "45")
        click(230, 18)
        click(252, 18)
        wait_for(paused_ring, "the timer did not pause")
        click(300, 18)
        click(230, 18)
        wait_for(lambda: not paused_ring(), "reset did not restore the idle dial")
        click(300, 18)
        entered("37")
        key("Return")
        setting("focus_minutes", "37")
        click(300, 18)
        click(87, 18)
        click(284, 18)
        setting("focus_minutes", "25")
        height(36)
        output("xdotool", "mousemove", "--window", win, 180, 18, "click", "--repeat", 2, "--delay", 150, "1")
        height(310)
        wait_for(is_above, "window manager did not apply default pin")
        wait_for(lambda: abs(alpha(win, 170, 8) - 230) <= 2, "default glass opacity")
        # The new button must never initiate a move or change the pin.
        click(198, 19)
        setting("theme", '"light"')
        wait_for(lambda: abs(alpha(win, 170, 8) - 245) <= 2, "day opacity")
        assert is_above() and int(geometry()["WIDTH"]) == 320
        day = capture(win)
        assert (day(100, 72) & 255) > 200
        assert contrast(day, (110, 47, 31, 17), 0) >= 4.5
        click(81, 19)
        height(391)
        day = capture(win)
        assert contrast(day, (22, 84, 175, 26), 0) >= 4.5
        assert contrast(day, (18, 352, 96, 27), 0) >= 4.5
        click(198, 19)
        setting("theme", '"dark"')
        height(391)
        click(36, 19)
        height(310)
        cpu_contrast = contrast(capture(win), (110, 47, 31, 17))
        click(81, 19)
        height(391)
        pad = capture(win)
        hint_contrast = contrast(pad, (22, 84, 175, 26))
        count_contrast = contrast(pad, (18, 352, 96, 27))
        print(f"Contrast over white: CPU {cpu_contrast:.1f}, input {hint_contrast:.1f}, task count {count_contrast:.1f}", flush=True)
        assert min(cpu_contrast, hint_contrast, count_contrast) >= 4.5
        click(36, 19)
        height(310)
        reorder_cards(1)
        # Sample the gutter between the chart and text, clear of a real CPU temperature badge.
        card_pixel = (100, 70)
        initial_card = alpha(win, *card_pixel)
        output("xdotool", "windowmove", "--sync", win, 40, 40)
        before = geometry()
        output("xdotool", "mousemove", "--window", win, 176, 19, "mousedown", 1, "sleep", ".2",
               "mousemove_relative", "--", 55, 35, "sleep", ".2", "mouseup", 1)
        wait_for(lambda: int(geometry()["X"]) >= int(before["X"]) + 40, "native toolbar drag failed")
        click(222, 19)
        wait_for(lambda: not is_above(), "native unpin failed")
        setting("always_on_top", "false")
        click(247, 19)
        height(428)
        click(151, 54)
        setting("ui_scale_percent", "85")
        height(364)
        assert int(geometry()["WIDTH"]) == 272
        click(168, 16)
        setting("theme", '"light"')
        height(364)
        # Exercise the compact text on the actual composited window. Keep
        # the hit rectangles away from icons, card edges and neighbouring words.
        def day_text(*areas):
            def legible():
                frame = capture(win)
                return all(contrast(frame, rect, 0) >= 4.5 for rect in areas)
            wait_for(legible, f"faint daylight labels at {areas}")

        day_text((57, 39, 43, 14), (111, 39, 35, 14), (151, 39, 35, 14))
        click(100, 144)  # Monitor settings at 85% scale
        click(206, 231)  # Network switch
        hidden("gpu", "network")
        assert card_list("order") == ["cpu", "memory", "storage", "network", "gpu"]
        click(206, 231)
        hidden("gpu")
        click(165, 139)  # CPU + memory
        hidden("gpu", "network", "storage")
        click(225, 139)  # All available cards, including a detected GPU
        wait_for(lambda: card_list("hidden") in ([], ["gpu"]), "card preset did not restore Network")
        has_gpu = card_list("hidden") == []
        if has_gpu:
            click(206, 254)  # GPU switch
        else:
            # With no discrete hardware this row is the snapshots toggle.
            for state in ("true", "false"):
                click(233, 259)
                setting("snapshots", state)
        hidden("gpu")
        click(69, 16)
        height(332)
        day_text((165, 304, 68, 17))
        click(110, 16)
        height(338)
        day_text((131, 39, 59, 16), (89, 266, 98, 19))
        click(30, 16)
        height(264)
        reorder_cards(0.85)
        print("Dashboard drag in both directions passed at 100% and 85%.", flush=True)
        output("xdotool", "mousemove", "--window", win, 153, 16, "click", "--repeat", 2, "--delay", 150, "1")
        height(31)
        day_text((13, 7, 24, 16), (96, 7, 27, 16))
        output("xdotool", "mousemove", "--window", win, 153, 16, "click", "--repeat", 2, "--delay", 150, "1")
        height(264)
        click(210, 16)
        height(364)
        click(168, 16)
        setting("theme", '"dark"')
        assert not is_above()
        click(30, 16)
        height(264)
        click(210, 16)
        height(364)
        click(170, 46)
        setting("ui_scale_percent", "100")
        height(428)
        assert int(geometry()["WIDTH"]) == 320
        click(246, 54)
        setting("privacy_mask", "true")
        key("ctrl+shift+p")
        setting("privacy_mask", "false")
        def group(i):
            click(118, 131 + i * 38)

        def toggle_option(y, name, default):
            for state in [not default, default]:
                click(274, y)
                setting(name, str(state).lower())

        group(0)
        click(252, 138)
        setting("theme", '"system"')
        click(58, 138)
        setting("theme", '"light"')
        click(190, 215)
        wait_for(lambda: 193 <= alpha(win, 170, 8) <= 223, "day slider")
        day_alpha = alpha(win, 170, 8)
        click(154, 138)
        setting("theme", '"dark"')
        wait_for(lambda: abs(alpha(win, 170, 8) - 230) <= 2, "night opacity changed")
        click(114, 170)
        entered("f85093")
        key("Return")
        setting("accent", '"custom"')
        setting("custom_accent", '"#F85093"')
        click(114, 170)
        entered("123")
        key("Escape")
        for x, name in [(204, "violet"), (238, "teal"), (272, "orange"), (170, "blue")]:
            click(x, 170)
            setting("accent", f'"{name}"')
        setting("custom_accent", '"#F85093"')
        click(274, 241)
        setting("high_contrast", "true")
        for mode, backdrop in [("light", 0), ("dark", 255)]:
            click(198, 19)
            setting("theme", f'"{mode}"')
            wait_for(lambda: contrast(capture(win), (271, 239, 22, 5), backdrop) >= 5,
                     "switch thumb disappeared in high contrast")
        click(274, 241)
        setting("high_contrast", "false")
        click(274, 268)
        setting("auto_fade", "true")
        click(36, 19)
        height(310)
        output("xdotool", "mousemove", 795, 795)
        wait_for(lambda: abs(alpha(win, 170, 8) - 191) <= 3, "fade after leaving dashboard")
        output("xdotool", "mousemove", "--window", win, 175, 20)
        wait_for(lambda: abs(alpha(win, 170, 8) - 230) <= 2, "restore on entry")
        click(247, 19)
        height(428)
        group(0)
        click(274, 268)
        setting("auto_fade", "false")
        click(274, 295)
        wait_for(is_above, "settings did not restore native pin")
        setting("always_on_top", "true")
        output("xdotool", "mousemove", "--window", win, 237, 215, "mousedown", 1,
               "mousemove", "--window", win, 145, 215, "mouseup", 1)
        wait_for(lambda: abs(alpha(win, 170, 8) - 184) <= 4, "slider drag did not update window alpha")
        toggle_option(322, "snap", True)
        toggle_option(349, "edge_hide", False)
        click(198, 19)
        wait_for(lambda: abs(alpha(win, 170, 8) - day_alpha) <= 2, "day opacity lost")
        click(198, 19)
        wait_for(lambda: abs(alpha(win, 170, 8) - 184) <= 4, "night opacity lost")
        print("Day/night, compact toolbar, independent opacity, accents, contrast and pointer fade passed.", flush=True)
        # A second launch must rescue an input-transparent window without
        # hiding it or persisting a setting that would lock the user out.
        click(274, 376)
        height(310)
        click(81, 18)
        height(310)
        subprocess.run([binary], env=env, check=True, timeout=5)
        win = window(app)
        height(310)
        click(247, 19)
        height(428)
        group(1)
        for x, n in [(246, 2), (280, 3), (209, 1)]:
            click(x, 135)
            setting("refresh_seconds", str(n))
        click(131, 191)
        hidden("cpu", "gpu")
        click(131, 191)
        hidden("gpu")
        click(194, 164)  # CPU + memory
        hidden("storage", "network", "gpu")
        click(36, 19)
        height(178)
        click(247, 19)
        height(428)
        group(1)
        click(265, 164)  # all cards
        if has_gpu:
            hidden()
        else:
            hidden("gpu")
        click(36, 19)
        height(376 if has_gpu else 310)
        if has_gpu:
            wait_for(lambda: contrast(capture(win), (105, 311, 34, 20)) >= 3,
                     "discrete GPU heading missing")
        else:
            for path in Path(f"/proc/{app.pid}/task").glob("*/comm"):
                try:
                    name = path.read_text().strip()
                except FileNotFoundError:
                    continue  # A short-lived unrelated thread may have exited.
                assert not name.startswith("pulse-gpu"), "GPU worker without a discrete adapter"
        click(247, 19)
        height(428)
        group(1)
        if has_gpu:
            click(242, 299)  # GPU switch, clear of the move-to-top button
        hidden("gpu")
        toggle_option(332 if has_gpu else 305, "snapshots", False)
        click(118, 95)  # Close the group at the top of the scroll area.
        group(2)
        click(150, 181)
        wait_for(lambda: "selected = " in settings.read_text(), "interface selection failed")
        click(150, 157)
        wait_for(lambda: "selected = " not in settings.read_text(), "automatic interface selection failed")
        assert contrast(capture(win), (50, 241, 20, 20)) >= 2.5
        click(274, 283)
        setting("vps_background", "false")
        setting("alerts_enabled", "true")
        setting("close_to_tray", "false")
        click(274, 251)
        setting("alerts_enabled", "false")
        click(274, 283)
        setting("vps_background", "true")
        setting("alerts_enabled", "false")
        click(274, 251)
        setting("alerts_enabled", "true")
        toggle_option(337, "pressure_alerts", True)
        setting("alerts_enabled", "true")
        click(118, 95)
        group(3)
        def mini_options():
            values = re.search(r'^mini_metrics\s*=\s*\[([^\]]+)\]', settings.read_text(), re.M)
            return re.findall(r'"(\w+)"', values[1]) if values else []
        click(258, 137)
        wait_for(lambda: mini_options() == ["cpu", "memory", "network"], "Mini network layout")
        click(204, 137)
        wait_for(lambda: mini_options() == ["cpu", "memory", "timer"], "Mini focus layout")
        click(112, 95)
        group(4)
        autostart = temp / "autostart" / "pulse_pad.desktop"
        click(274, 141)
        wait_for(autostart.exists, "autostart toggle failed")
        assert 'StartupWMClass=pulse_pad' in autostart.read_text()
        click(274, 141)
        wait_for(lambda: not autostart.exists(), "autostart entry survived toggle")
        assert contrast(capture(win), (87, 168, 20, 20)) >= 2.5
        toggle_option(178, "close_to_tray", False)
        toggle_option(215, "tray_cpu", False)
        click(112, 95)
        group(5)
        toggle_option(136, "filter_sensitive", True)
        click(118, 95)
        group(6)
        toggle_option(140, "auto_check_updates", False)
        toggle_option(170, "auto_download_updates", False)
        click(105, 205)
        key("ctrl+a")
        entered("invalid-repository")
        setting("github_repo", '"invalid-repository"')
        def status_pixels():
            pixel = capture(win)
            return tuple(pixel(x, y) for y in range(226, 278) for x in range(23, 216))
        before_check = status_pixels()
        click(61, 385)
        wait_for(lambda: status_pixels() != before_check, "update card did not show repository error")
        click(36, 19)
        height(310)
        # Composite the card over the panel and allow rounding in both alpha channels.
        panel = alpha(win, 170, 8) / 255
        expected = round(255 * (1 - (1 - panel) * (1 - 0.88 * panel)))
        wait_for(lambda: abs(alpha(win, *card_pixel) - expected) <= 3, "card opacity did not follow the panel")
        assert expected < initial_card
        print("Native drag, pin, settings and live opacity passed.", flush=True)
        for y in (72, 138, 204, 270):
            click(297, y - 17)
            if y == 270:
                # Two 22px local period targets, followed by optional addresses.
                wait_for(lambda: int(geometry()["HEIGHT"]) in (444, 462, 480),
                         "network drawer clipped its totals")
                overview = int(geometry()["HEIGHT"])
                click(40, 334)
                height(626)
                def rankings():
                    image = capture(win)
                    for top in (393, 511):
                        # Each title belongs above row one. A vertically
                        # centered title overlaps row two even at full height.
                        if contrast(image, (24, top - 20, 102, 17)) < 2:
                            return None
                        for left, width in ((40, 136), (216, 82)):
                            if contrast(image, (left, top + 4 * 19, width, 18)) < 2.5:
                                return None
                    return tuple(image(x, y) for x in range(216, 298) for y in range(393, 411))
                wait_for(rankings, "missing an upload or download heading or fifth row")
                daily = rankings()
                click(267, 356)
                wait_for(lambda: rankings() not in (None, daily), "monthly traffic did not switch")
                measure("Network application Top 5")
                height(626)
                assert rankings(), "ranking did not survive idle refreshes"
                click(38, 356)
                height(overview)
                click(52, 312)
                height(560)
                measure("Network live application Top 5")
                click(174, 381)
                height(560)
                click(115, 312)
                height(570)
                click(115, 312)
                height(overview)
                print("Local traffic: daily, monthly, live Top 5 and seven-day views passed.", flush=True)
            else:
                height({72: 530, 138: 548, 204: 452}.get(y, 432))
            observe(2.3)
            if y in (72, 138):
                assert tenth_row(y), "tenth application name or value is missing"
                click(278, y + 40)
                setting("group_processes_by_app", "false")
                height(530 if y == 72 else 548)
                wait_for(lambda: tenth_row(y, False), "tenth process name or value is missing")
                click(233, y + 40)
                setting("group_processes_by_app", "true")
            if y == 204:
                click(275, 246)
                observe(0.3)
            click(145, y)
            height(310)
        click(247, 19)
        height(428)
        group(1)
        click(130, 191)
        hidden("cpu", "gpu")
        click(282, 218)  # Move Memory above the hidden CPU
        # Mini metrics use the same names. Check only the actual card order.
        assert card_list("order") == ["memory", "cpu", "storage", "network", "gpu"]
        hidden("cpu", "gpu")
        click(36, 19)
        height(244)
        click(247, 19)
        group(1)
        click(130, 218)
        click(282, 218)
        assert card_list("order") == ["cpu", "memory", "storage", "network", "gpu"]
        hidden("gpu")
        click(36, 19)
        height(310)
        key("ctrl+t")
        height(391)
        entered("one")
        click(292, 94)
        entered("two")
        key("Return")
        wait_for(lambda: len(read_memo()["tasks"]) == 2, "Enter or plus failed")
        click(255, 174)
        wait_for(lambda: read_memo()["tasks"][1]["starred"], "star failed")
        click(31, 142)
        wait_for(lambda: read_memo()["tasks"][1]["done"], "checkbox failed")
        click(260, 366)
        wait_for(lambda: len(read_memo()["tasks"]) == 1, "cleanup failed")
        click(78, 142)
        entered("cancelled")
        key("Escape")
        click(78, 142)
        key("ctrl+a")
        entered("edited")
        key("Return")
        wait_for(lambda: read_memo()["tasks"][0]["text"] == "edited", "inline rename failed")
        click(223, 144)
        click(153, 166)
        entered("11:22")
        click(247, 335)
        wait_for(lambda: read_memo()["tasks"][0].get("remind_at"), "reminder not set")
        click(222, 144)
        click(159, 101)
        click(60, 191)
        click(145, 328)
        height(36)
        click(242, 18)
        wait_for(paused_ring, "linked Mini task timer did not pause")
        click(300, 18)
        wait_for(lambda: not paused_ring(), "linked Mini task timer did not stop")
        setting("focus_minutes", "25")
        output("xdotool", "mousemove", "--window", win, 180, 18, "click", "--repeat", 2, "--delay", 150, "1")
        height(391)
        assert read_memo()["tasks"][0].get("remind_at"), "task focus replaced the reminder"
        click(285, 142)
        wait_for(lambda: not read_memo()["tasks"], "delete failed")
        click(247, 19)
        height(428)
        click(81, 19)
        height(391)
        click(160, 54)
        assert read_memo()["notes"][0]["content"] == "桥梁温度\n"
        click(232, 143)  # Copy the migrated card without opening it.
        key("ctrl+n")
        click(57, 145)
        key("ctrl+v")
        wait_for(lambda: len(read_memo()["notes"]) == 2, "clipboard paste into new note failed")
        assert read_memo()["notes"][1]["content"] == "桥梁温度\n"
        click(295, 89)
        wait_for(lambda: len(read_memo()["notes"]) == 1, "editor delete failed")
        click(158, 94)
        wait_for(lambda: len(read_memo()["notes"]) == 2, "undo did not restore the original note")
        click(289, 144)
        wait_for(lambda: len(read_memo()["notes"]) == 1, "card deletion failed")
        open_first_note()
        key("ctrl+End")
        entered("notes")
        key("ctrl+1")
        height(310)
        key("ctrl+f")
        height(391)
        entered("notes")
        key("Return")
        # A global match focuses the matching editor, not the hidden search field.
        key("ctrl+End")
        entered("!")
        wait_for(lambda: read_memo()["notes"][0]["content"].endswith("notes!"), "search did not open the edited note")
        key("BackSpace")
        wait_for(lambda: read_memo()["notes"][0]["content"].endswith("notes"), "search lost an edit")

        # Temporarily stop the XFixes reader. A selection made during this gap
        # must not be imported when it is re-created, even after two polls.
        click(260, 54)
        click(190, 94)
        wait_for(lambda: "clipboard_pause_until" in settings.read_text(), "privacy was not enabled")
        click(280, 94)
        click(160, 54)
        click(232, 143)
        click(260, 54)
        click(190, 94)
        wait_for(lambda: "clipboard_pause_until" not in settings.read_text(), "clipboard did not resume")
        observe(2.3)
        click(46, 155)
        assert not read_memo().get("saved_clips"), "a paused clipboard change was read on resume"
        click(160, 54)
        click(232, 143)
        click(260, 54)
        observe(2.3)
        click(46, 155)
        wait_for(lambda: read_memo().get("saved_clips") == ["桥梁温度\nnotes"], "favorite not written")
        click(280, 94)
        assert len(read_memo()["saved_clips"]) == 1
        click(46, 155)
        wait_for(lambda: not read_memo().get("saved_clips"), "unstar did not remove the saved text")
        click(280, 94)
        key("ctrl+1")
        height(310)
        for drawer, center in (("CPU", 72), ("Memory", 138)):
            click(145, center)
            height(530 if drawer == "CPU" else 548)
            for grouped in (True, False):
                click(233 if grouped else 278, center + 40)
                setting("group_processes_by_app", str(grouped).lower())
                measure(f"{drawer} grouped={grouped}")
                # Select by label well away from the terminate action. Re-open
                # the pinned item after the ranking has had a chance to change.
                if drawer == "Memory" and grouped:
                    click(48, 219)
                    height(504)
                    click(260, 182)
                    wait_for(lambda: "watched_apps" in settings.read_text(), "app pin was not saved")
                    click(44, 182)
                    height(591)
                    observe(1.3)
                    click(56, 429)
                    height(504)
                    click(260, 182)
                    wait_for(lambda: "watched_apps" not in settings.read_text(), "app unpin failed")
                    click(44, 182)
                    height(548)
            click(145, center)
            height(310)
        key("ctrl+2")
        height(391)
        open_first_note()
        key("ctrl+End")
        entered(".")
        click(297, 19)
        assert app.wait(timeout=5) == 0
        assert read_memo()["notes"][0]["content"] == "桥梁温度\nnotes."
    with process([binary], env=env) as app:
        win = window(app)
        wait_for(is_above, "pin lost after restart")
        wait_for(lambda: abs(alpha(win, 170, 8) - 184) <= 4, "saved opacity lost after restart")
        click(198, 19)
        wait_for(lambda: abs(alpha(win, 170, 8) - day_alpha) <= 2, "saved day opacity lost after restart")
        click(198, 19)
        setting("theme", '"dark"')
        key("ctrl+2")
        height(391)
        open_first_note()
        key("ctrl+End")
        entered(" restored")
        key("ctrl+w")
        assert app.wait(timeout=5) == 0
        assert read_memo()["notes"][0]["content"] == "桥梁温度\nnotes. restored"
    with process([binary], env=env) as app:
        win = window(app)
        key("ctrl+2")
        height(391)
        open_first_note()
        key("ctrl+End")
        entered("!")
        app.terminate()
        assert app.wait(timeout=5) == 0
        assert read_memo()["notes"][0]["content"].endswith(" restored!")
    print(f"Peak VmRSS {peak_rss / 1e6:.2f} MB; kernel VmHWM {peak_hwm / 1e6:.2f} MB")
    assert max(peak_rss, peak_hwm) < 50_000_000


def verify_history(binary, temp):
    """Real window, no alert sampling to mask a stopped history clock."""
    import socket
    config = temp / "history"
    config.mkdir()
    (config / "config.toml").write_text(
        'auto_check_updates = false\nalerts_enabled = false\nrefresh_seconds = 1\n'
        '[network]\nselected = "lo"\n')
    env = dict(os.environ, PULSE_PAD_CONFIG_DIR=str(config), XDG_CONFIG_HOME=str(temp),
               WINIT_X11_SCALE_FACTOR="1")
    env.pop("WAYLAND_DISPLAY", None)
    with process([binary], env=env) as app:
        def window():
            return output("xdotool", "search", "--sync", "--onlyvisible", "--pid",
                          app.pid, "--name", "^PulsePad$").splitlines()[0]

        def continuous():
            pixels = capture(win)
            # Each interior column must contain a stroke above the faint baseline.
            def stroke(rgb):
                return any((rgb >> shift) & 255 > 100 for shift in (0, 8, 16))
            return all(any(stroke(pixels(x, y)) for y in range(top + 9, top + 51))
                       for top in (42, 108, 240) for x in range(23, 91))

        def click(x):
            output("xdotool", "mousemove", "--window", win, x, 18, "click", 1)

        win = window()
        wait_for(continuous, "local charts did not warm up")
        click(81)
        wait_for(lambda: "320x391" in output("xdotool", "getwindowgeometry", win), "pad missing")
        # A loopback burst entirely inside the absence must appear in history.
        # Connecting just the samples before and after the switch would miss it.
        time.sleep(2)
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
            sock.bind(("127.0.0.1", 0))
            sock.settimeout(2)
            for _ in range(32):
                sock.sendto(bytes(32768), sock.getsockname())
                sock.recv(32768)
        time.sleep(3.5)
        click(36)
        wait_for(continuous, "page switch left a hole in a local chart")
        pixels = capture(win)
        assert any((pixels(x, y) & 255) > 100 for x in range(23, 91) for y in range(249, 266)), \
            "missing offscreen loopback traffic"
        subprocess.run([binary], env=env, timeout=5, check=True)
        wait_for(lambda: subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(app.pid)],
                                         stdout=subprocess.DEVNULL).returncode != 0, "hide failed")
        time.sleep(11)
        subprocess.run([binary], env=env, timeout=5, check=True)
        win = window()
        wait_for(continuous, "tray cadence broke a local chart")
        click(297)
        assert app.wait(timeout=5) == 0
        print("CPU, memory and network histories survived page and tray transitions.", flush=True)


def verify_agent(binary, temp):
    import http.client
    import secrets
    import signal
    import socket
    config = temp / "agent-test" / ".config" / "pulse_pad"
    config.mkdir(parents=True)
    key = secrets.token_hex(32)
    private = config / "agent.token"
    private.write_text(key)
    private.chmod(0o600)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address, port = sock.getsockname()
    endpoint = f"{address}:{port}"
    env = dict(os.environ, PULSE_PAD_CONFIG_DIR=str(config), WINIT_X11_SCALE_FACTOR="1")
    env.pop("WAYLAND_DISPLAY", None)
    headless = env.copy()
    headless.pop("DISPLAY", None)
    # The candidate preflight must not need a display, service credential,
    # installation or traffic ledger, even when launched from an SSH session.
    headless.pop("PULSE_PAD_AGENT_TOKEN", None)
    capabilities = subprocess.check_output([binary, "--agent", "--capabilities"],
                                           env=headless, text=True, timeout=5)
    assert capabilities.strip() == "uptime traffic daily"
    assert list(config.iterdir()) == [private]
    command = [binary, "--agent", "--listen", endpoint, "--token-file", private]
    checkpoint = config / "agent-traffic.json"
    with process(command, env=headless) as agent:
        summary = {}
        def get_summary():
            nonlocal summary
            client = http.client.HTTPConnection(address, port, timeout=3)
            try:
                client.request("GET", "/v1/summary", headers={"Authorization": f"Bearer {key}"})
                response = client.getresponse()
                summary = json.loads(response.read())
                assert "traffic" in summary and summary["uptime_secs"] > 0
                assert checkpoint.is_file()
                assert "apps" not in json.loads(checkpoint.read_text())
                assert not summary["traffic"] or set(summary["traffic"]) == {"today", "month", "persistent"}
                if summary["traffic"]:
                    assert 7 <= len(summary["daily"]) <= 31
                    assert summary["daily"][0]["bytes"] == summary["traffic"]["today"]
                    assert all(set(d) == {"date", "bytes"} for d in summary["daily"])
                assert checkpoint.stat().st_mode & 0o077 == 0
                return response.status == 200 and summary["memory"]["total"] > 0
            except ConnectionRefusedError:
                return False
            finally:
                client.close()
        wait_for(get_summary, "headless agent did not serve a summary")
        assert not (config / "config.toml").exists()
        settings = config / "config.toml"
        settings.write_text(f'''auto_check_updates = false
[[remote_hosts]]
name = "Fixture"
url = "http://{endpoint}"
token_file = "{private}"
poll_interval_secs = 1
''')
        with process([binary], env=env) as app:
            win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid", app.pid,
                         "--name", "^PulsePad$").splitlines()[0]

            def height(px):
                wait_for(lambda: f"320x{px}" in output("xdotool", "getwindowgeometry", win),
                         f"multi-host window did not resize to {px}")

            def click(x, y):
                output("xdotool", "mousemove", "--window", win, x, y, "click", 1)

            height(310)
            click(125, 18)
            height(216)
            output("xdotool", "windowactivate", "--sync", win)
            # Add a comparison to an existing token-file host without entering
            # its credential again. The public service sees only a TCP handshake.
            with socket.socket() as public:
                public.bind((address, 0))
                public.listen()
                public.settimeout(5)
                service = f"{address}:{public.getsockname()[1]}"
                click(282, 93)
                height(298)
                click(219, 210)  # Edit in the host menu
                height(398)
                click(135, 270)
                output("xdotool", "type", "--clearmodifiers", service)
                click(285, 55)
                height(216)
                saved = settings.read_text()
                assert f'public_address = "{service}"' in saved and "token_file" in saved
                assert key not in saved
                with public.accept()[0] as connection:
                    connection.settimeout(2)
                    assert connection.recv(1) == b""

                def both_readings(public_up):
                    image = capture(win)
                    def has_reading(center, up):
                        # Check both the separate status dot and the adjacent text.
                        p = image(252, center)
                        r, g = (p >> 16) & 255, (p >> 8) & 255
                        if (g - r if up else r - g) <= 65:
                            return False
                        return any((image(x, y) >> 16 & 255) > 155
                                   for y in range(center - 8, center + 9)
                                   for x in range(191, 245))
                    return has_reading(95, public_up) and has_reading(114, True)
                wait_for(lambda: both_readings(True), "both VPS TCP readings should be visible")
            wait_for(lambda: both_readings(False), "public disconnect must not mark the agent offline")
            click(220, 95)
            height(362)
            click(252, 181)
            def both_columns():
                pixel = capture(win)
                return all(contrast(pixel, (x, 223, 119, 74)) >= 3 for x in (29, 169))
            wait_for(both_columns, "missing 24h public or private observations")
            click(252, 181)
            click(220, 114)
            height(362)
            click(220, 114)
            height(216)
            click(282, 93)
            height(298)
            click(219, 210)
            height(398)
            click(135, 270)
            output("xdotool", "key", "--clearmodifiers", "ctrl+a", "BackSpace")
            click(285, 55)
            height(216)
            assert "public_address" not in settings.read_text()
            click(185, 55)
            height(398)
            click(153, 361)
            click(34, 55)
            height(216)
            click(266, 55)
            height(398)
            click(135, 139)
            output("xdotool", "type", "--clearmodifiers", "Second")
            click(135, 183)
            output("xdotool", "type", "--clearmodifiers", f"localhost:{port}")
            click(285, 55)
            height(307)
            assert 'name = "Second"' in settings.read_text()
            click(281, 186)
            click(219, 219)
            height(398)
            click(264, 362)
            assert 'name = "Second"' in settings.read_text()
            click(264, 362)
            height(216)
            assert 'name = "Second"' not in settings.read_text()
            assert 'token_file' in settings.read_text()
            click(121, 109)
            height(370)
            click(255, 85)
            height(456)
            click(50, 162)
            height(592)
            click(40, 116)
            height(456)
            click(259, 162)
            height(572)
            click(132, 155)
            output("xdotool", "type", "--clearmodifiers", "100")
            click(261, 268)
            # The current agent reports daily totals. The extra row shows
            # the remaining daily allowance even before a forecast exists.
            height(542 if summary.get("daily") and summary.get("traffic") else 520)
            assert "gb = 100" in settings.read_text()
            click(184, 84)
            height(516)
            click(184, 84)
            height(370)
            # The small chart at this point has only a few rightmost samples.
            # Hover well inside the unsampled area. The cursor and "no sample"
            # caption must both be drawn, and then disappear on leaving.
            click(132, 85)
            height(516)
            click(96, 114)
            click(278, 114)
            output("xdotool", "mousemove", "--window", win, 138, 154)

            def resource_cursor():
                pixel = capture(win)
                return any(sum((pixel(x, y) & 255) > 145 for y in range(136, 170)) > 28
                           for x in range(136, 141))

            wait_for(resource_cursor, "no resource chart cursor")
            assert contrast(capture(win), (24, 195, 110, 17)) >= 4.5
            output("xdotool", "mousemove", "--window", win, 202, 229)
            wait_for(lambda: not resource_cursor(), "stuck resource chart cursor")
            click(146, 228)
            height(516)
            wait_for(lambda: contrast(capture(win), (40, 107, 125, 19)) >= 4.5,
                     "diagnosis title missing or overlapping description")
            click(46, 228)
            height(516)
            # Details share one expansion slot so the window stays compact.
            click(244, 56)
            height(370)
            click(244, 56)
            height(516)
            click(150, 344)
            height(608)
            click(231, 239)
            height(608)
            click(278, 239)
            height(608)
            assert "group_processes_by_app = false" not in settings.read_text()
            def online():
                pixel = capture(win)(73, 56)
                rgb = [(pixel >> shift) & 255 for shift in (16, 8, 0)]
                return max(rgb) - min(rgb) > 60  # Healthy or actively reporting an alert.
            wait_for(online, "connected host did not report a status")
            last_write = checkpoint.stat().st_mtime_ns
            agent.terminate()
            assert agent.wait(timeout=5) == 0
            assert checkpoint.stat().st_mtime_ns > last_write, "no final traffic checkpoint"
            assert json.loads(checkpoint.read_text())["boot"] > 0
            # The status dot changes to neutral gray without losing the last readings.
            def offline():
                pixel = capture(win)(73, 56)
                return abs((pixel & 255) - ((pixel >> 16) & 255)) < 40
            wait_for(offline, "offline host was not marked")
            journal = config / "vps-history.json"

            def recorded(kind):
                return journal.is_file() and any(
                    item == kind or (isinstance(item, dict) and kind in item)
                    for record in json.loads(journal.read_text()).values()
                    for _, item in record["entries"])

            wait_for(lambda: recorded("Offline"), "three failed polls did not produce a journal event")
            # A saved monthly total must survive a service restart even if
            # the current boot's network counters are smaller. Only change
            # the isolated test ledger, while its owner is stopped.
            ledger = json.loads(checkpoint.read_text())
            ledger["monthly"]["down"] += 1 << 40
            checkpoint.write_text(json.dumps(ledger))
            # Emulate the installed system service with no login environment.
            system_service = headless.copy()
            for var in ("HOME", "XDG_CONFIG_HOME", "PULSE_PAD_CONFIG_DIR"):
                system_service.pop(var, None)
            with process(command, env=system_service) as restarted:
                wait_for(get_summary, "restarted agent did not serve a summary")
                wait_for(online, "the open VPS drawer did not recover")
                wait_for(lambda: recorded("Restored"), "missing recovery in the 24-hour journal")
                assert journal.stat().st_mode & 0o077 == 0
                assert all(raw not in journal.read_text() for raw in (key, endpoint, "Fixture"))
                restored = json.loads(checkpoint.read_text())
                if restored["month"] == ledger["month"]:
                    assert restored["monthly"]["down"] >= ledger["monthly"]["down"]
                last_write = checkpoint.stat().st_mtime_ns
                restarted.send_signal(signal.SIGINT)
                assert restarted.wait(timeout=5) == 0
                assert checkpoint.stat().st_mtime_ns > last_write
            click(42, 54)
            height(216)
            click(36, 18)
            height(310)
            click(297, 19)
            assert app.wait(timeout=5) == 0
        print("Headless loopback, dual TCP latency, host switch, remote Memory Top 10, "
              "disconnect, recovery and traffic persistence passed.")


def verify_compact_host_menu(binary, temp):
    """Check the action target when two cards open their menu at the same position."""
    import select
    import socket
    from contextlib import ExitStack
    config = temp / "host-menu"
    config.mkdir()
    settings = config / "config.toml"
    env = dict(os.environ, PULSE_PAD_CONFIG_DIR=str(config), XDG_CONFIG_HOME=str(temp),
               WINIT_X11_SCALE_FACTOR="2")
    env.pop("WAYLAND_DISPLAY", None)
    with ExitStack() as stack:
        fixture = "auto_check_updates = false\nui_scale_percent = 85\n"
        services = []
        for name in ("First", "Second", "Third"):
            service = stack.enter_context(socket.socket())
            service.bind(("127.0.0.1", 0))
            service.listen()
            service.settimeout(5)
            services.append(service)
            fixture += (f'[[remote_hosts]]\nname = "{name}"\n'
                        f'url = "127.0.0.1:{service.getsockname()[1]}"\n'
                        'poll_interval_secs = 60\npaused = true\n')
        settings.write_text(fixture)
        app = stack.enter_context(process([binary], env=env))
        win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid",
                     app.pid, "--name", "^PulsePad$").splitlines()[0]

        output("xdotool", "windowactivate", "--sync", win)

        def click(x, y):
            output("xdotool", "mousemove", "--window", win, round(x * 1.7), round(y * 1.7), "click", 1)

        def paused():
            return ["paused = true" in item for item in settings.read_text().split("[[remote_hosts]]")[1:]]

        wait_for(lambda: "544x527" in output("xdotool", "getwindowgeometry", win),
                 "compact monitor did not settle before opening VPS")
        click(125, 18)
        wait_for(lambda: "544x677" in output("xdotool", "getwindowgeometry", win),
                 "compact three-host overview did not keep its logical size")
        click(282, 275)
        click(200, 95)  # Dismiss over the first card's resume button.
        assert paused() == [True] * 3, "menu dismissal passed through to a host"
        for index in (2, 1):
            click(200, 95 + 91 * index)
            with services[index].accept()[0] as connection:
                connection.settimeout(5)
                assert connection.recv(1) == b""
            assert paused() == [i != index for i in range(3)]
            assert not select.select(services, [], [], 0)[0], "a paused host was contacted"
            click(282, 93 + 91 * index)
            click(219, 337)
            wait_for(lambda: paused() == [True] * 3, "pause targeted a different host")
        click(297, 19)
        assert app.wait(timeout=5) == 0
        print("2x compact VPS menus paused and resumed the right loopback hosts.")


def verify_desktop_events(binary, temp):
    """Use a real XFixes selection owner and the same window for every activation."""
    import tkinter
    folder = temp / "events"
    folder.mkdir()
    settings = folder / "config.toml"
    settings.write_text("auto_check_updates = false\nedge_hide = true\n")
    env = dict(os.environ, PULSE_PAD_CONFIG_DIR=str(folder), XDG_CONFIG_HOME=str(folder),
               WINIT_X11_SCALE_FACTOR="1")
    env.pop("WAYLAND_DISPLAY", None)
    with process([binary], env=env) as app:
        win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid", app.pid,
                     "--name", "^PulsePad$").splitlines()[0]
        output("xdotool", "windowactivate", "--sync", win)

        def geometry():
            return dict(line.split("=", 1) for line in output(
                "xdotool", "getwindowgeometry", "--shell", win).splitlines() if "=" in line)

        def click(x, y):
            output("xdotool", "mousemove", "--window", win, x, y, "click", 1)

        # Measure from process launch until the X11 window is actually mapped/unmapped.
        latencies = []
        for turn in range(8):
            start = time.monotonic()
            subprocess.run([binary], env=env, check=True, timeout=4)
            while time.monotonic() - start < 3:
                mapped = "IsViewable" in output("xwininfo", "-id", win, "-stats")
                if mapped == bool(turn % 2):
                    break
                time.sleep(.005)
            else:
                raise AssertionError("singleton action not delivered")
            latencies.append(round(1000 * (time.monotonic() - start), 1))
        print("X11 toggle latency (ms)", latencies, flush=True)
        output("xdotool", "windowmove", "--sync", win, 0, 30)
        click(145, 72)
        wait_for(lambda: geometry()["HEIGHT"] in ("530", "552"), "CPU not expanded")
        output("xdotool", "mousemove", 790, 790)
        wait_for(lambda: int(geometry()["X"]) == -315, "left edge did not tuck")
        time.sleep(.45)
        assert "-315" not in settings.read_text(), "persisted the hidden position"
        output("xdotool", "mousemove", 2, 101)
        wait_for(lambda: geometry()["X"] == "0", "edge hover did not restore")
        wait_for(lambda: geometry()["HEIGHT"] in ("530", "552"), "CPU did not resume after edge hover")
        click(145, 72)
        wait_for(lambda: geometry()["HEIGHT"] == "310", "CPU did not collapse")
        output("xdotool", "windowmove", "--sync", win, 190, 460)
        time.sleep(.5)
        click(145, 72)
        def fitted():
            bounds = geometry()
            return bounds["HEIGHT"] in ("530", "552") and int(bounds["Y"]) + int(bounds["HEIGHT"]) <= 800
        wait_for(fitted, "drawer escaped the screen")
        click(145, 72)
        wait_for(lambda: geometry()["HEIGHT"] == "310" and geometry()["Y"] == "460",
                 "drawer collapse lost the user's anchor")
        output("xdotool", "windowmove", "--sync", win, 100, 100)
        time.sleep(.4)
        click(81, 19)
        click(260, 54)
        owner = tkinter.Tk()
        owner.withdraw()
        try:
            def send(text):
                # Tk's clipboard_append may mutate its own text without
                # announcing a new selection. Explicitly publish each copy,
                # reusing the same owner like an X11 editor.
                owner.selection_handle(lambda offset, size: text[int(offset):int(offset) + int(size)],
                                       selection="CLIPBOARD", type="UTF8_STRING", format="UTF8_STRING")
                owner.selection_own(selection="CLIPBOARD")
                stop = time.monotonic() + .24
                while time.monotonic() < stop:
                    owner.update()
                    time.sleep(.004)

            def received(text):
                # Dispatch the SelectionClear from the other X11 connection
                # before asking Tk for the newly published clipboard.
                owner.update()
                try:
                    return owner.clipboard_get() == text
                except tkinter.TclError:
                    return False

            fixtures = [f"fixture text {i}" for i in range(12)]
            for sample in fixtures + ["123456"]:
                send(sample)
            click(190, 94)  # Pause so our own writes cannot reorder the fixture.
            wait_for(lambda: "clipboard_pause_until" in settings.read_text(), "clipboard pause")
            output("xdotool", "windowactivate", "--sync", win)
            for sample in reversed(fixtures):
                output("xdotool", "key", "Down", "Return")
                wait_for(lambda: received(sample), "clipboard event missed or out of order")
            # Repeatedly tear down and rearm the watch, including a change during pause.
            send("while paused")
            before = len(list(Path(f"/proc/{app.pid}/fd").iterdir()))
            for _ in range(6):
                click(190, 94)
                click(190, 94)
            time.sleep(.3)
            after = len(list(Path(f"/proc/{app.pid}/fd").iterdir()))
            assert after <= before + 1, f"XFixes descriptor growth {before} -> {after}"
            output("xdotool", "key", "Escape", "Down", "Return")
            wait_for(lambda: received(fixtures[-1]), "clipboard pause imported stale text")
            print(f"X11 12/12 clipboard copies at 240 ms, paused FDs {before} -> {after}, edge and anchor passed.", flush=True)
        finally:
            owner.destroy()
        click(298, 19)
        assert app.wait(timeout=5) == 0
        assert not (folder / "memos.json").exists(), "temporary text leaked into the memo store"


def verify_retina(binary, temp):
    config = temp / "retina"
    config.mkdir()
    (config / "config.toml").write_text(
        "auto_check_updates = false\nui_scale_percent = 85\nlight_window_opacity = 0.50\n")
    (config / "memos.json").write_text(json.dumps({"tasks": [{"text": "今日测试文字"}]}))
    env = dict(os.environ, PULSE_PAD_CONFIG_DIR=str(config), WINIT_X11_SCALE_FACTOR="2")
    env.pop("WAYLAND_DISPLAY", None)
    with process([binary], env=env) as app:
        win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid",
                     app.pid, "--name", "^PulsePad$").splitlines()[0]
        wait_for(lambda: "544x527" in output("xdotool", "getwindowgeometry", win),
                 "2x launch did not restore compact dimensions")
        # Check the live ARGB surface at the most transparent daylight setting.
        # Keep the pointer in the toolbar until all four idle cards are sampled.
        output("xdotool", "mousemove", "--window", win, 336, 32, "click", 1)
        wait_for(lambda: abs(alpha(win, 289, 14) - 128) <= 2, "compact daylight panel")
        day = capture(win)
        levels = [day(170, round(y * 1.7)) >> 24 for y in (72, 138, 204, 270)]
        assert all(abs(a - 204) <= 3 for a in levels), levels
        assert contrast(day, (179, 80, 55, 31), 0) >= 4.5
        output("xdotool", "mousemove", "--window", win, 170, 122)
        wait_for(lambda: 211 <= alpha(win, 170, 122) <= 222, "compact daylight hover")
        output("xdotool", "mousemove", "--window", win, 336, 32, "click", 1)
        wait_for(lambda: abs(alpha(win, 289, 14) - 230) <= 2, "compact night panel")
        print(f"2x daylight at 50%: collapsed card alpha {levels} / 255", flush=True)
        output("xdotool", "mousemove", "--window", win, 420, 32, "click", 1)
        wait_for(lambda: "544x728" in output("xdotool", "getwindowgeometry", win), "2x compact settings")
        output("xdotool", "mousemove", "--window", win, 340, 92, "click", 1)
        wait_for(lambda: "640x856" in output("xdotool", "getwindowgeometry", win), "2x standard settings")
        output("xdotool", "mousemove", "--window", win, 72, 38, "click", 1)
        wait_for(lambda: "640x620" in output("xdotool", "getwindowgeometry", win),
                 "2x monitor did not keep its logical dimensions")
        def readable():
            pixels = capture(win)
            # CPU title and the NETWORK title occupy the same header column.
            return all(contrast(pixels, (210, y, 112, 38)) >= 4.5 for y in (94, 490))
        wait_for(readable, "2x CPU or NETWORK heading missing")
        output("xdotool", "mousemove", "--window", win, 162, 38, "click", 1)
        wait_for(lambda: "640x782" in output("xdotool", "getwindowgeometry", win),
                 "2x pad did not resize")
        def task_readable():
            # Six dynamic CJK glyphs must occupy six 26px cells at 2x.
            # A fixed 13px mask leaves the far half empty.
            image = capture(win)
            return contrast(image, (197, 269, 47, 40)) >= 4.5
        wait_for(task_readable, "2x task text did not scale with the window")
        # The far right of the full-width Notes segment must take the click.
        output("xdotool", "mousemove", "--window", win, 380, 112, "click", 1)
        wait_for(lambda: contrast(capture(win), (503, 161, 106, 52)) >= 4.5,
                 "2x notes toolbar missing its New button")
        output("xdotool", "mousemove", "--window", win, 594, 38, "click", 1)
        assert app.wait(timeout=5) == 0
        print("2x software window: monitor, scaled task text, Notes segment and New button passed.")


if __name__ == "__main__":
    # Xvfb isolates the display but inherits the real session bus, including
    # the host's GNOME lock signal. Never pause this fixture, register a tray
    # item or deliver notifications on the developer's desktop. Portal and
    # lock integration run separately against a private bus in check_portal.
    os.environ["DBUS_SESSION_BUS_ADDRESS"] = "disabled:"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/pulse_pad").resolve()
    with tempfile.TemporaryDirectory(prefix="pulse_pad_check_") as directory:
        temp = Path(directory)
        wm_config = temp / "jwm.xml"
        wm_config.write_text("<JWM><Desktops width='1' height='1'/><FocusModel>click</FocusModel></JWM>")
        # xvfb-run can hand over the display before its first client can connect.
        # Keep the WM connected before starting the compositor (X server reset).
        wait_for(lambda: subprocess.run(["xprop", "-root"], stdout=subprocess.DEVNULL,
                                        stderr=subprocess.DEVNULL, timeout=3).returncode == 0,
                 "Xvfb display did not accept connections")
        with process(["jwm", "-f", wm_config]):
            wait_for(lambda: "window id" in output("xprop", "-root", "_NET_SUPPORTING_WM_CHECK"), "WM did not start")
            with process(["xcompmgr", "-n"]) as compositor:
                wait_for(lambda: compositor_ready(compositor), "X11 compositor never took the selection")
                verify_history(binary, temp)
                verify_agent(binary, temp)
                verify_compact_host_menu(binary, temp)
                verify_retina(binary, temp)
                verify(binary, temp)
                verify_resident(binary, temp)
                # Tk can keep its X11 selection owner alive after destroy().
                # Keep that client out of the compositor's resource measurements.
                verify_desktop_events(binary, temp)
