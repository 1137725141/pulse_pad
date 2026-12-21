"""Counters shared by the X11 desktop and optional longevity checks."""
import os
from pathlib import Path


def cpu_percent(first, last, seconds):
    # Both utime and stime, relative to one logical core.
    return (last["ticks"] - first["ticks"]) * 100 / (os.sysconf("SC_CLK_TCK") * seconds)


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
