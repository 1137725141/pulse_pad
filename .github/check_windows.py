"""Exercise the Windows release binary on the CI desktop using a disposable profile."""
import ctypes as ct
from ctypes import wintypes as wt
import msvcrt
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


user = ct.WinDLL("user32", use_last_error=True)
kernel = ct.WinDLL("kernel32", use_last_error=True)
kernel.CreateFileW.argtypes = (wt.LPCWSTR, wt.DWORD, wt.DWORD, wt.LPVOID,
                              wt.DWORD, wt.DWORD, wt.HANDLE)
kernel.CreateFileW.restype = wt.HANDLE
callback = ct.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
user.EnumWindows.argtypes = (callback, wt.LPARAM)
user.GetWindowThreadProcessId.argtypes = (wt.HWND, ct.POINTER(wt.DWORD))
user.GetClientRect.argtypes = (wt.HWND, ct.POINTER(wt.RECT))
user.GetWindowLongW.argtypes = (wt.HWND, ct.c_int)
user.IsWindowVisible.argtypes = (wt.HWND,)
user.PostMessageW.argtypes = (wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
user.SetProcessDPIAware()


class Memory(ct.Structure):
    _fields_ = [("size", wt.DWORD), ("faults", wt.DWORD),
                ("peak", ct.c_size_t), ("working", ct.c_size_t),
                ("other", ct.c_size_t * 6)]


def counters(app):
    handle = wt.HANDLE(app._handle)
    cpu = [ct.c_ulonglong() for _ in range(4)]
    memory = Memory()
    memory.size = ct.sizeof(memory)
    if not kernel.GetProcessTimes(handle, *(ct.byref(t) for t in cpu)):
        raise ct.WinError(ct.get_last_error())
    if not kernel.K32GetProcessMemoryInfo(handle, ct.byref(memory), memory.size):
        raise ct.WinError(ct.get_last_error())
    return (cpu[2].value + cpu[3].value) / 10_000_000, memory.working, memory.peak


def window(app):
    found = []

    @callback
    def visit(hwnd, _):
        pid, rect = wt.DWORD(), wt.RECT()
        user.GetWindowThreadProcessId(hwnd, ct.byref(pid))
        if pid.value == app.pid and user.IsWindowVisible(hwnd) and user.GetClientRect(hwnd, ct.byref(rect)):
            if rect.right >= 250 and rect.bottom > 20:
                found.append((hwnd, rect.right, rect.bottom))
        return True

    user.EnumWindows(visit, 0)
    return found[0] if found else (None, 0, 0)


def wait_for(app, condition, label):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"App exited during {label} ({app.returncode})")
        result = window(app)
        if condition(*result):
            return result
        time.sleep(.1)
    raise RuntimeError(f"Timed out during {label}, client size {window(app)[1:]}")


def post(hwnd, msg, w=0, l=0):
    if not user.PostMessageW(hwnd, msg, w, l):
        raise ct.WinError(ct.get_last_error())


def click(hwnd, scale, x, y, *, double=False):
    point = (round(y * scale) << 16) | round(x * scale)
    # PostMessage doesn't move the physical cursor. Queue the whole gesture
    # before TrackMouseEvent can report a leave on the unattended desktop.
    # Winit de-duplicates identical moves, even after WM_MOUSELEAVE.
    post(hwnd, 0x200, 0, point)
    for _ in range(2 if double else 1):
        post(hwnd, 0x201, 1, point)
        post(hwnd, 0x202, 0, point)
    time.sleep(.08)


def language_saved(config, code):
    # Python's default sharing mode can block MoveFileExW during a save.
    # Read one snapshot with FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE.
    handle = kernel.CreateFileW(str(config), 0x80000000, 7, None, 3, 0, None)
    if handle == wt.HANDLE(-1).value:
        error = ct.get_last_error()
        if error in (2, 5, 32):  # Retry transient replacement races within wait_for's deadline.
            return False
        raise ct.WinError(error)
    try:
        fd = msvcrt.open_osfhandle(handle, os.O_RDONLY | os.O_BINARY)
    except OSError:
        kernel.CloseHandle(wt.HANDLE(handle))
        raise
    with os.fdopen(fd, encoding="utf-8") as snapshot:
        return f'language = "{code}"' in snapshot.read().splitlines()


def check_languages_and_mini(app, hwnd, width, profile):
    scale = width / 320

    def check_size(height, label):
        wait_for(app, lambda h, w, size: h == hwnd and w == width and
                 abs(size - height * scale) <= 1, label)

    click(hwnd, scale, 247, 19)
    check_size(428, "settings")
    for i, code in enumerate(("zh-CN", "zh-TW", "ja", "ko", "es", "fr", "pt-BR", "en"), 1):
        click(hwnd, scale, 123, 90)
        click(hwnd, scale, 125, 133 + (i % 8) * 33)
        wait_for(app, lambda *_: language_saved(profile / "config.toml", code), f"save {code}")
        check_size(428, code)
    click(hwnd, scale, 110, 397)
    click(hwnd, scale, 95, 311)
    click(hwnd, scale, 272, 19)
    check_size(36, "Mini from license reader")
    click(hwnd, scale, 103, 18, double=True)
    check_size(428, "settings restored")
    click(hwnd, scale, 39, 19)
    check_size(310, "dashboard restored")
    print("Windows settings, eight languages and Mini retained the same layered window.")


def measure(app, name):
    time.sleep(10)
    start = time.monotonic()
    before, peak, _ = counters(app)
    while time.monotonic() - start < 61:
        time.sleep(1)
        if app.poll() is not None or not window(app)[0]:
            raise RuntimeError(f"Window disappeared during {name}")
        cpu, working, lifetime = counters(app)
        peak = max(peak, working)
    percent = (cpu - before) * 100 / (time.monotonic() - start)
    print(f"{name} CPU={percent:.3f}% working-set={peak} lifetime-peak={lifetime}", flush=True)
    if lifetime >= 50_000_000 or percent >= 3:
        raise RuntimeError("Windows resource limit exceeded")


def exercise(binary, folder):
    profile = folder / "profile"
    profile.mkdir()
    env = dict(os.environ, PULSE_PAD_CONFIG_DIR=str(profile))
    exe = folder / "PulsePad CI.exe"
    shutil.copyfile(binary, exe)
    subprocess.run([exe, "--update-check"], env=env, check=True, timeout=15)
    if list(profile.iterdir()):
        raise RuntimeError("Preflight wrote to the profile")
    (profile / "config.toml").write_text(
        f"auto_check_updates = false\nclose_to_tray = false\nclipboard_pause_until = {int(time.time() * 1000) + 600_000}\n", encoding="utf8")
    app = subprocess.Popen([exe], env=env)
    try:
        def ready(hwnd, width, height):
            return hwnd and user.GetWindowLongW(hwnd, -20) & 0x80000 and abs(320 * height / width - 310) < 2

        wait_for(app, ready, "layered software window")
        subprocess.run([exe], env=env, timeout=8, check=True)
        wait_for(app, lambda hwnd, w, h: not hwnd, "single instance hide")
        subprocess.run([exe], env=env, timeout=8, check=True)
        hwnd, width, _ = wait_for(app, ready, "single instance restore")
        # Check that the installed image can move while mapped, and restore
        # it without overwriting either file. Rust tests exercise the updater.
        old = exe.with_suffix(".previous")
        exe.rename(old)
        old.rename(exe)
        scale = width / 320
        measure(app, "dashboard")
        for name, y in [("cpu", 70), ("memory", 138)]:
            click(hwnd, scale, 145, y)
            wait_for(app, lambda h, w, height: height > 485 * scale, name + " Top 10")
            measure(app, name)
            click(hwnd, scale, 145, y)
            wait_for(app, ready, "drawer close")
        check_languages_and_mini(app, hwnd, width, profile)
        post(hwnd, 0x10)
        if app.wait(timeout=10) != 0:
            raise RuntimeError("Window failed to close normally")
    finally:
        if app.poll() is None:
            app.kill()
            app.wait(timeout=10)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="pulsepad-check-") as path:
        exercise(Path(sys.argv[1]).resolve(strict=True), Path(path))
