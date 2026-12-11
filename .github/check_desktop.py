"""Run inside an isolated X11 display with JWM and xcompmgr installed."""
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


def contrast_on_white(pixel, bounds):
    # X11 ARGB is premultiplied. Composite the captured widget on pure white
    # and compare the brightest glyph interior with its adjacent card surface.
    def luminance(x, y):
        argb = pixel(x, y)
        white = 255 - (argb >> 24)
        rgb = [min(255, ((argb >> shift) & 255) + white) / 255 for shift in (16, 8, 0)]
        linear = [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in rgb]
        return sum(v * weight for v, weight in zip(linear, (.2126, .7152, .0722)))

    x, y, width, height = bounds
    values = [luminance(i, j) for i in range(x, x + width) for j in range(y, y + height)]
    return (max(values) + .05) / (min(values) + .05)


def verify(binary, temp):
    config = temp / "pulse_pad"
    config.mkdir()
    settings, notes = config / "config.toml", config / "memos.json"
    settings.write_text('auto_check_updates = false\n[network.aliases]\nlo = "本地回环"\n')
    notes.write_text(json.dumps({"tasks": [], "scratch": "桥梁温度\n"}, ensure_ascii=False))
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
        wait_for(lambda: int(geometry()["HEIGHT"]) == px, f"expected window height {px}, got {geometry()}")

    def tenth_row(card_center):
        # Sample both text columns in row ten, below the segmented control.
        y = card_center - 34 + 68 + 23 + 9 * 20
        pixel = capture(win)
        return all(contrast_on_white(pixel, (x, y, width, 18)) >= 2.5
                   for x, width in [(21, 184), (224, 75)])

    def click(x, y):
        output("xdotool", "mousemove", "--window", win, x, y, "click", 1)

    def key(keys):
        output("xdotool", "key", keys)

    def entered(text):
        output("xdotool", "type", "--clearmodifiers", text)

    def open_first_note():
        click(131, 54)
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

    def setting(key, value):
        wait_for(lambda: f"{key} = {value}" in settings.read_text(), f"{key} did not persist")

    with process([binary], env=env) as app:
        win = window(app)
        height(348)
        wait_for(is_above, "window manager did not apply default pin")
        wait_for(lambda: abs(alpha(win, 151, 8) - 230) <= 2, "default glass opacity")
        cpu_contrast = contrast_on_white(capture(win), (110, 51, 31, 17))
        click(81, 19)
        height(391)
        pad = capture(win)
        hint_contrast = contrast_on_white(pad, (22, 81, 175, 24))
        count_contrast = contrast_on_white(pad, (18, 352, 96, 27))
        print(f"Contrast over white: CPU {cpu_contrast:.1f}, input {hint_contrast:.1f}, task count {count_contrast:.1f}", flush=True)
        assert min(cpu_contrast, hint_contrast, count_contrast) >= 4.5
        click(36, 19)
        height(348)
        initial_card = alpha(win, 151, 50)
        output("xdotool", "windowmove", "--sync", win, 40, 40)
        before = geometry()
        output("xdotool", "mousemove", "--window", win, 150, 19, "mousedown", 1, "sleep", ".2",
               "mousemove_relative", "--", 55, 35, "sleep", ".2", "mouseup", 1)
        wait_for(lambda: int(geometry()["X"]) >= int(before["X"]) + 40, "native toolbar drag failed")
        click(211, 19)
        wait_for(lambda: not is_above(), "native unpin failed")
        setting("always_on_top", "false")
        click(269, 19)
        height(428)
        click(284, 140)
        wait_for(is_above, "settings did not restore native pin")
        setting("always_on_top", "true")
        output("xdotool", "mousemove", "--window", win, 237, 110, "mousedown", 1,
               "mousemove", "--window", win, 145, 110, "mouseup", 1)
        wait_for(lambda: abs(alpha(win, 151, 8) - 184) <= 4, "slider drag did not update window alpha")
        click(247, 178)
        setting("refresh_seconds", "2")
        click(286, 178)
        setting("refresh_seconds", "3")
        click(213, 178)
        setting("refresh_seconds", "1")
        click(131, 246)
        setting("hidden", '["cpu"]')
        click(131, 246)
        setting("hidden", "[]")
        # Choose the first detected device, then return to automatic selection.
        click(150, 373)
        wait_for(lambda: "selected = " in settings.read_text(), "interface selection failed")
        click(150, 345)
        wait_for(lambda: "selected = " not in settings.read_text(), "automatic interface selection failed")
        # Scroll the outer settings view, clear of the nested interface list.
        output("xdotool", "mousemove", "--window", win, 14, 205, "click", "--repeat", 18, "5")
        time.sleep(.3)
        autostart = temp / "autostart" / "pulse_pad.desktop"
        click(281, 231)
        wait_for(autostart.exists, "autostart toggle failed")
        assert 'StartupWMClass=pulse_pad' in autostart.read_text()
        click(281, 231)
        wait_for(lambda: not autostart.exists(), "autostart entry survived toggle")
        click(281, 295)
        setting("auto_check_updates", "true")
        click(281, 295)
        setting("auto_check_updates", "false")
        click(105, 326)
        key("ctrl+a")
        entered("invalid-repository")
        setting("github_repo", '"invalid-repository"')
        def status_pixels():
            pixel = capture(win)
            return tuple(pixel(x, y) for y in range(343, 364) for x in range(23, 216))
        before_check = status_pixels()
        click(61, 378)
        wait_for(lambda: status_pixels() != before_check, "update card did not show repository error")
        click(36, 19)
        height(348)
        assert alpha(win, 151, 50) < initial_card - 20
        print("Native drag, pin, settings and live opacity passed.", flush=True)
        for y in (76, 152, 228, 304):
            click(297, y - 17)
            height(578 if y in (76, 152) else 470)
            observe(2.3)
            if y in (76, 152):
                assert tenth_row(y), "tenth application name or value is missing"
                click(278, y + 44)
                setting("group_processes_by_app", "false")
                height(578)
                wait_for(lambda: tenth_row(y), "tenth process name or value is missing")
                click(233, y + 44)
                setting("group_processes_by_app", "true")
            if y == 228:
                click(275, 278)
                observe(0.3)
            click(145, y)
            height(348)
        click(239, 19)
        height(550)
        click(48, 123)
        setting("hidden", '["cpu"]')
        click(284, 123)
        assert settings.read_text().index('"memory"') < settings.read_text().index('"cpu"')
        click(239, 19)
        height(272)
        click(239, 19)
        height(550)
        click(48, 228)
        click(255, 228)
        click(239, 19)
        height(348)
        click(81, 19)
        height(391)
        click(58, 94)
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
        click(285, 142)
        wait_for(lambda: not read_memo()["tasks"], "delete failed")
        click(269, 19)
        height(428)
        click(81, 19)
        height(391)
        click(131, 54)
        assert read_memo()["notes"][0]["content"] == "桥梁温度\n"
        click(232, 143)  # Copy the migrated card without opening it.
        click(260, 89)
        click(57, 145)
        key("ctrl+v")
        wait_for(lambda: len(read_memo()["notes"]) == 2, "clipboard paste into new note failed")
        assert read_memo()["notes"][1]["content"] == "桥梁温度\n"
        click(295, 89)
        wait_for(lambda: len(read_memo()["notes"]) == 1, "editor delete failed")
        open_first_note()
        key("ctrl+End")
        entered("notes")
        key("ctrl+1")
        height(348)
        click(297, 59)
        height(578)
        output("xdotool", "mousemove", 795, 796)
        observe(3)
        def cpu_ticks():
            fields = Path(f"/proc/{app.pid}/stat").read_text().rsplit(")", 1)[1].split()
            return int(fields[11]) + int(fields[12])
        print("Sampling CPU Top 10 at the 1 s interval for 60 s.", flush=True)
        start, ticks = time.monotonic(), cpu_ticks()
        observe(60)
        cpu = (cpu_ticks() - ticks) * 100 / (os.sysconf("SC_CLK_TCK") * (time.monotonic() - start))
        print(f"CPU drawer: {cpu:.2f}% of one core", flush=True)
        assert cpu < 3.0, "CPU drawer exceeded its single-core budget"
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
        wait_for(lambda: abs(alpha(win, 151, 8) - 184) <= 4, "saved opacity lost after restart")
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


if __name__ == "__main__":
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/pulse_pad").resolve()
    with tempfile.TemporaryDirectory(prefix="pulse_pad_check_") as directory:
        temp = Path(directory)
        wm_config = temp / "jwm.xml"
        wm_config.write_text("<JWM><Desktops width='1' height='1'/><FocusModel>click</FocusModel></JWM>")
        with process(["jwm", "-f", wm_config]), process(["xcompmgr", "-n"]):
            wait_for(lambda: "window id" in output("xprop", "-root", "_NET_SUPPORTING_WM_CHECK"), "WM did not start")
            verify(binary, temp)
