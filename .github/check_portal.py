"""Exercise Linux system appearance on a private message bus and Xvfb."""
import os
from pathlib import Path
import subprocess
import tempfile
import time

import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

from check_desktop import capture, output, process, wait_for

INTERFACE = "org.freedesktop.portal.Settings"
KEYS = ("org.freedesktop.appearance", "color-scheme")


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


def check(settings, folder, address):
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
        change(1)
        wait_for(lambda: not light(), "dark signal was ignored")
        change(0)
        wait_for(light, "desktop default did not restore day palette")
        change(1)
        wait_for(lambda: not light(), "second dark signal was ignored")
        click(213, 19)
        wait_for(lambda: light() and 'theme = "light"' in config.read_text(), "manual override")
        change(2)
        change(1)
        time.sleep(0.2)
        assert light(), "manual selection overwritten by system preference"
        click(269, 19)
        click(105, 95)
        click(249, 138)
        wait_for(lambda: not light() and 'theme = "system"' in config.read_text(), "resume following")
        change(2)
        wait_for(light, "live portal change after override")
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
            for settings.legacy in [False, True]:
                settings.reads = 0
                check(settings, root / ("legacy" if settings.legacy else "current"), address)
            bus.close()
    print("Isolated XDG portal: initial theme, live updates, manual override and legacy Read passed.")
