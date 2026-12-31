"""Exercise Linux appearance, tray localization and lock on a private bus and Xvfb."""
import os
from pathlib import Path
import subprocess
import tempfile
import time

import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

from check_desktop import capture, output, process, wait_for
from linux_resources import read_stats

INTERFACE = "org.freedesktop.portal.Settings"
KEYS = ("org.freedesktop.appearance", "color-scheme")
SCREENSAVER = "org.gnome.ScreenSaver"
FILE_MANAGER = "org.freedesktop.FileManager1"
WATCHER = "org.kde.StatusNotifierWatcher"
MENU = "com.canonical.dbusmenu"


class TrayWatcher(dbus.service.Object):
    client = None

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, key):
        assert interface == WATCHER and key == "IsStatusNotifierHostRegistered"
        return dbus.Boolean(True)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        assert interface == WATCHER
        return {"IsStatusNotifierHostRegistered": dbus.Boolean(True)}

    @dbus.service.method(WATCHER, in_signature="s", out_signature="", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, path, sender=None):
        assert path == "/StatusNotifierItem"
        self.client = sender


def check_tray(watcher, click, pump, config):
    wait_for(lambda: pump() and watcher.client, "missing tray registration")
    bus = watcher.connection
    menu = dbus.Interface(bus.get_object(watcher.client, "/Menu"), MENU)
    revisions = []
    subscription = menu.connect_to_signal(
        "LayoutUpdated", lambda revision, item: revisions.append((revision, item)))

    def read(code):
        rows = Path(f"locales/{code}.tsv").read_text(encoding="utf-8").splitlines()
        labels = dict(row.split("\t", 1) for row in rows if row.startswith("tray."))
        version, (_, _, items) = menu.GetLayout(0, -1, [])
        assert [row[0] for row in items] == [1, 2, 3]
        assert [row[1]["label"] for row in items] == [
            labels["tray.toggle"], labels["tray.mini"], labels["tray.quit"]]
        return version

    try:
        previous = read("en")
        for i, code in enumerate(("zh-CN", "zh-TW", "ja", "ko", "es", "fr", "pt-BR", "en"), 1):
            click(123, 90)
            click(125, 133 + (i % 8) * 33)
            wait_for(lambda: f'language = "{code}"' in config.read_text(), f"selection failed: {code}")
            wait_for(lambda: pump() and len(revisions) >= i, f"tray did not refresh: {code}")
            current = read(code)
            assert current == previous + 1 and revisions[-1] == (current, 0)
            previous = current
    finally:
        subscription.remove()


class FileManager(dbus.service.Object):
    opens = 0

    @dbus.service.method(FILE_MANAGER, in_signature="ass", out_signature="")
    def ShowFolders(self, uris, startup_id):
        assert list(uris) == ["file:///"] and not startup_id
        self.opens += 1


class ScreenSaver(dbus.service.Object):
    reads = 0

    @dbus.service.method(SCREENSAVER, in_signature="", out_signature="b")
    def GetActive(self):
        self.reads += 1
        return False

    @dbus.service.signal(SCREENSAVER, signature="b")
    def ActiveChanged(self, active):
        pass


class Settings(dbus.service.Object):
    legacy = False
    reads = 0

    @dbus.service.method(INTERFACE, in_signature="ss", out_signature="v")
    def ReadOne(self, namespace, key):
        assert (namespace, key) == KEYS
        if self.legacy:
            raise dbus.exceptions.UnknownMethodException("ReadOne")
        self.reads += 1
        return dbus.UInt32(2)

    @dbus.service.method(INTERFACE, in_signature="ss", out_signature="v")
    def Read(self, namespace, key):
        assert self.legacy and (namespace, key) == KEYS
        self.reads += 1
        return dbus.UInt32(2, variant_level=2)

    @dbus.service.signal(INTERFACE, signature="ssv")
    def SettingChanged(self, namespace, key, value):
        pass


def check(settings, saver, manager, watcher, folder, address):
    folder.mkdir()
    config = folder / "config.toml"
    config.write_text('auto_check_updates = false\ntheme = "system"\n')
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=address, PULSE_PAD_CONFIG_DIR=str(folder),
               XDG_CONFIG_HOME=str(folder), WINIT_X11_SCALE_FACTOR="1")
    env.pop("WAYLAND_DISPLAY", None)
    with process(["./target/release/pulse_pad"], env=env) as app:
        win = output("xdotool", "search", "--sync", "--onlyvisible", "--pid", app.pid,
                     "--name", "^PulsePad$").splitlines()[0]

        def light():
            while GLib.MainContext.default().iteration(False):
                pass
            return (capture(win)(175, 9) & 255) > 128

        def change(value):
            settings.SettingChanged(*KEYS, dbus.UInt32(value))

        def click(x, y):
            output("xdotool", "mousemove", "--window", win, x, y, "click", 1)

        wait_for(light, "portal did not provide initial day preference")
        if not settings.legacy:
            wait_for(lambda: light() and saver.reads == 1, "missing screen lock subscription")
            click(144, 138)
            wait_for(lambda: read_stats(app.pid)["pid_files"] > 0, "no memory ranking")
            saver.ActiveChanged(True)
            wait_for(lambda: not read_stats(app.pid)["pid_files"], "still scanning on lock")
            time.sleep(1.25)
            assert not read_stats(app.pid)["pid_files"], "resumed scanning while locked"
            saver.ActiveChanged(False)
            wait_for(lambda: read_stats(app.pid)["pid_files"] > 0, "ranking did not resume")
            click(144, 138)
            wait_for(lambda: not read_stats(app.pid)["pid_files"], "ranking did not close")
            assert saver.reads == 1, "polled the session lock"
            wait_for(lambda: "320x310" in output("xdotool", "getwindowgeometry", win),
                     "drawer transition")
            click(144, 204)
            wait_for(lambda: "320x452" in output("xdotool", "getwindowgeometry", win),
                     "root directory view")
            click(221, 246)
            wait_for(lambda: light() and manager.opens == 1, "native file manager action")
            click(144, 204)
        change(1)
        wait_for(lambda: not light(), "dark signal was ignored")
        change(0)
        wait_for(light, "desktop default did not restore day palette")
        change(1)
        wait_for(lambda: not light(), "second dark signal was ignored")
        click(198, 19)
        wait_for(lambda: light() and 'theme = "light"' in config.read_text(), "manual override")
        change(2)
        change(1)
        time.sleep(0.2)
        assert light(), "manual selection overwritten by system preference"
        click(247, 19)
        click(105, 131)
        click(249, 138)
        wait_for(lambda: not light() and 'theme = "system"' in config.read_text(), "resume following")
        change(2)
        wait_for(light, "live portal change after override")
        if not settings.legacy:
            click(105, 90)  # Collapse Appearance to reveal the language picker.
            check_tray(watcher, click, light, config)
        assert settings.reads == 1, "repeated portal queries"
        click(297, 19)
        assert app.wait(timeout=5) == 0


if __name__ == "__main__":
    DBusGMainLoop(set_as_default=True)
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        # No connection to the user's desktop or activation of installed portals.
        bus_config = root / "bus.conf"
        bus_config.write_text(
            '<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>'
            '<policy context="default"><allow own="*"/><allow send_destination="*"/>'
            '<allow receive_sender="*"/></policy></busconfig>')
        with process(["dbus-daemon", "--nofork", "--print-address=1", "--config-file", bus_config],
                     stdout=subprocess.PIPE, text=True) as daemon:
            address = daemon.stdout.readline().strip()
            assert address.startswith("unix:")
            bus = dbus.bus.BusConnection(address)
            name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus=bus)
            settings = Settings(name, "/org/freedesktop/portal/desktop")
            saver_name = dbus.service.BusName(SCREENSAVER, bus=bus)
            saver = ScreenSaver(saver_name, "/org/gnome/ScreenSaver")
            manager_name = dbus.service.BusName(FILE_MANAGER, bus=bus)
            manager = FileManager(manager_name, "/org/freedesktop/FileManager1")
            watcher_name = dbus.service.BusName(WATCHER, bus=bus)
            watcher = TrayWatcher(watcher_name, "/StatusNotifierWatcher")
            for settings.legacy in [False, True]:
                settings.reads = 0
                check(settings, saver, manager, watcher,
                      root / ("legacy" if settings.legacy else "current"), address)
            bus.close()
    print("Private bus checks passed for eight tray locales, file manager, lock and theme updates.")
