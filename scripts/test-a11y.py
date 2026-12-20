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


def accessible_nodes(node, depth=0):
    if depth > 12:
        return
    name = node.get_name()
    if name:
        yield node
    for index in range(min(300, node.get_child_count())):
        child = node.get_child_at_index(index)
        if child:
            yield from accessible_nodes(child, depth + 1)


def names():
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    try:
        # Only the test process and the AT-SPI registry use this private bus.
        return [n.get_name() for n in accessible_nodes(Atspi.get_desktop(0))]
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


def find_node(label, detail=""):
    deadline = time.monotonic() + 8
    seen = []
    while time.monotonic() < deadline:
        try:
            names()
            for node in accessible_nodes(Atspi.get_desktop(0)):
                if node.get_name().startswith(label):
                    seen = [node.get_name(), node.get_description() or ""]
                    if detail in seen[1]:
                        return node
        except GLib.Error:
            pass
        time.sleep(.2)
    raise AssertionError((label, detail, seen))


def activate(node):
    rect = node.get_extents(Atspi.CoordType.WINDOW)
    assert rect.width > 0 and rect.height > 0, (node.get_name(), rect.width, rect.height)
    print(node.get_name(), node.get_description(), rect.width, rect.height, flush=True)
    assert node.get_n_actions() and node.do_action(0)
    time.sleep(.5)


def key(chord, delay=100):
    sp.run(["xdotool", "key", "--delay", str(delay), chord], check=True)
    time.sleep(.45)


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
    expect(["Objects on this floor", "Room #20", "Furniture #23", "Door #15", "Window #12", "3D view · Orbit"])
    activate(find_node("Furniture #23", "X 655 mm"))
    expect(["Width", "Height", "Elevation", "Angle"])
    key("F1")
    expect(["Using Open Home 3D", "Search help", "Your first edit", "Keyboard shortcuts"])
    sp.run(["xdotool", "type", "--delay", "60", "PDF"], check=True)
    expect(["Search results", "Trace a drawing", "Print and share"])
    assert "Your first edit" not in names()
    key("ctrl+a")
    sp.run(["xdotool", "type", "--delay", "60", "Ctrl+k"], check=True)
    expect(["Search results", "Insert by measurement"])
    key("Escape")
    key("Right")
    find_node("Furniture #23", "X 665 mm")
    key("ctrl+z")
    find_node("Furniture #23", "X 655 mm")
    activate(find_node("Door #15", "Centre"))
    expect(["Reverse swing", "Sill"])
    key("Escape")
    key("F6")
    assert "Room #19" in find_node("1/").get_name()
    key("F6")
    assert "Room #20" in find_node("2/").get_name()
    key("shift+F6", delay=1)
    assert "Room #19" in find_node("1/").get_name()
    key("F7")
    expect(["Room name"])
    key("ctrl+a")
    sp.run(["xdotool", "type", "--delay", "60", "Salon"], check=True)
    key("Return")
    assert "Salon" in find_node("Room #19").get_name()
    key("ctrl+f")
    expect(["Find object", "Bedroom"])
    # Correct a typo inside a freshly focused field. On X11 the input method
    # used to suppress Backspace and horizontal arrows until a focus change.
    sp.run(["xdotool", "type", "--delay", "70", "Bedroxm"], check=True)
    expect(["No matches"])
    key("Left")
    key("BackSpace")
    sp.run(["xdotool", "type", "--delay", "80", "o"], check=True)
    time.sleep(.5)
    expect(["Find object", "Bedroom"])
    assert "No matches" not in names()
    key("Escape")
    key("ctrl+k")
    expect(["Insert by measurement", "Search", "X mm", "Y mm", "Angle"])
    sp.run(["xdotool", "type", "--delay", "60", "Stool"], check=True)
    expect(["1/3  Stool"])
    key("Return")
    expect(["Furniture name", "Price", "Stool"])
    print("Selected canvas controls, undid a measured edit, renamed a room and added a stool.")
finally:
    app.terminate()
    app.wait(timeout=10)
    Atspi.exit()
