#!/usr/bin/env python3
"""Read the real app's AT-SPI tree on isolated X11 and D-Bus displays.

Uses python3-gi, gir1.2-atspi-2.0, gdbus, Xvfb, xauth, xdotool and at-spi2-core.
"""
from pathlib import Path
import os
import subprocess as sp
import sys
import tempfile
import time

if not os.environ.get("OH3D_ISOLATED_ATSPI"):
    with tempfile.TemporaryDirectory() as tmp:
        env = os.environ.copy()
        for key in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "AT_SPI_BUS_ADDRESS",
                    "DBUS_SESSION_BUS_ADDRESS", "NO_AT_BRIDGE"]:
            env.pop(key, None)
        env.update({"OH3D_ISOLATED_ATSPI": "1", "OH3D_LANG": "en", "OH3D_SIZE":"1440x900",
                    "XDG_STATE_HOME": tmp, "XDG_RUNTIME_DIR": tmp, "XDG_CONFIG_HOME": tmp+"/config",
                    "ATSPI_DBUS_IMPLEMENTATION":"dbus-daemon","GSETTINGS_BACKEND":"memory"})
        sys.exit(sp.call(["dbus-run-session", "--", "xvfb-run", "-a", "-s",
                          "-screen 0 1600x1000x24 -nolisten tcp", sys.executable, *sys.argv], env=env))

import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def accessible_names(node, depth=0):
    if depth > 12:
        return
    name = node.get_name()
    if name:
        yield name
    for index in range(min(300, node.get_child_count())):
        child = node.get_child_at_index(index)
        if child:
            yield from accessible_names(child, depth + 1)


def names():
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    try:
        # Only the test process and the AT-SPI registry use this private bus.
        return list(accessible_names(Atspi.get_desktop(0)))
    except GLib.Error:
        return []


def expect(words, timeout=14):
    start = time.monotonic()
    while time.monotonic()-start < timeout:
        items = names()
        if all(any(word in item for item in items) for word in words):
            print("AT-SPI found", ", ".join(words), "in", len(items), "named nodes")
            return
        time.sleep(.25)
    raise AssertionError((words, items[:80]))


def enable():
    sp.run(["gdbus", "call", "--session", "--dest", "org.a11y.Bus",
            "--object-path", "/org/a11y/bus", "--method", "org.freedesktop.DBus.Properties.Set",
            "org.a11y.Status", "IsEnabled", "<true>"], check=True, stdout=sp.DEVNULL)


binary = Path(sys.argv[1] if len(sys.argv)>1 else "target/release/open-home3d").resolve()
enable()
Atspi.init()
app = sp.Popen([binary])
try:
    window = sp.check_output(["xdotool", "search", "--onlyvisible", "--all", "--sync",
                              "--pid", str(app.pid), "--name", "^Open Home 3D"], text=True, timeout=25).splitlines()[0]
    sp.run(["xdotool", "windowfocus", window], check=True)
    time.sleep(2)
    enable()
    expect(["File", "Save", "Lounge sofa", "Wall", "Inspect", "Walk"])
    sp.run(["xdotool", "key", "--delay", "100", "ctrl+f"], check=True)
    expect(["Find object","Bedroom"])
finally:
    app.terminate()
    app.wait(timeout=10)
    Atspi.exit()
