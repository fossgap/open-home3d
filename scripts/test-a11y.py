#!/usr/bin/env python3
"""Read the real app's AT-SPI tree on isolated X11 and D-Bus displays.

Uses python3-gi, gir1.2-atspi-2.0, gdbus, Xvfb, xauth, xdotool and at-spi2-core.
"""
from pathlib import Path
import argparse
import os
import subprocess as sp
import sys
import tempfile
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
parser.add_argument("--language", choices=["en", "fr", "de", "es"], default="en")
args = parser.parse_args()
translations = {}
if args.language != "en":
    table = Path(__file__).resolve().parents[1] / "assets/locales" / (args.language + ".tsv")
    translations = dict(line.split("\t", 1) for line in table.read_text().splitlines() if "\t" in line)


def tr(word):
    return translations.get(word, word)


def object_name(kind, id_):
    return f"{tr(kind)} #{id_}"


if not os.environ.get("OH3D_ISOLATED_ATSPI"):
    with tempfile.TemporaryDirectory() as tmp:
        env = os.environ.copy()
        for key in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "AT_SPI_BUS_ADDRESS",
                    "DBUS_SESSION_BUS_ADDRESS", "NO_AT_BRIDGE"]:
            env.pop(key, None)
        env.update({"OH3D_ISOLATED_ATSPI": "1", "OH3D_LANG": args.language, "OH3D_SIZE":"1440x900",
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


def expect(words, timeout=14, *, absent_prefixes=()):
    words = [tr(word) for word in words]
    start = time.monotonic()
    while time.monotonic()-start < timeout:
        items = names()
        if (all(any(word in item for item in items) for word in words)
                and not any(item.startswith(absent_prefixes) for item in items)):
            print("AT-SPI found", ", ".join(words), "in", len(items), "named nodes")
            return
        time.sleep(.25)
    raise AssertionError((words, absent_prefixes, items[:80]))


def find_node(label, detail="", *, exact=False):
    deadline = time.monotonic() + 8
    seen = []
    while time.monotonic() < deadline:
        try:
            names()
            for node in accessible_nodes(Atspi.get_desktop(0)):
                name = node.get_name()
                if name == label or (not exact and name.startswith(label)):
                    seen = [name, node.get_description() or ""]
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


binary = args.binary.resolve()
enable()
Atspi.init()
# Isolate discovery from any provider variables in the user's shell.
env = {k: v for k, v in os.environ.items() if not k.startswith(("OPENAI_", "OH3D_AI_"))}
app = sp.Popen([binary], env=env)
try:
    window = sp.check_output(["xdotool", "search", "--onlyvisible", "--all", "--sync",
                              "--pid", str(app.pid), "--name", "^Open Home 3D"], text=True, timeout=25).splitlines()[0]
    sp.run(["xdotool", "windowfocus", window], check=True)
    time.sleep(2)
    enable()
    expect(["File", "Save", "Lounge sofa", "Wall", "Inspect", "Walk"])
    expect(["Rectangle selection"])
    activate(find_node(tr("Rectangle selection")))
    key("Escape")
    key("t")
    expect([tr("Font") + " · Lato", "Font size", tr("Text colour") + " · #1F3043"])
    activate(find_node(tr("Font") + " · Lato"))
    expect(["Search fonts", "Included fonts", "Liberation Serif"])
    sp.run(["xdotool", "type", "--delay", "60", "liberation mono"], check=True)
    time.sleep(.45)
    key("Return")
    expect([tr("Font") + " · Liberation Mono"])
    key("Escape")
    print("Activated rectangle selection and chose a text family through the accessible font picker.")
    activate(find_node(tr("Project")))
    expect(["Project name", "Levels", "Layers", "Show all levels in 3D", "Import blueprint", "Project tools"])
    activate(find_node(tr("Edit level") + " · "))
    expect(["Level settings", "Level name", "Slab thickness", "Follow wall heights", "Remove floor"])
    activate(find_node(tr("Back to project")))
    expect(["Layers", "Import blueprint"])
    activate(find_node(tr("Costs & shopping list")))
    expect(["Project budget", "Budget target", "Currency", "Cost breakdown", "Apply changes"])
    activate(find_node(tr("Rates")))
    expect(["Floor / m²", "Include outside faces", "Material rates"])
    activate(find_node(tr("Measurements")))
    expect(["Expand all", "Baseboard"])
    activate(find_node(tr("Expand all")))
    expect(["Collapse all", "Edit rate"])
    activate(find_node(tr("Shopping list")))
    expect(["All items", "All statuses", "Purchase status", "Add expense"])
    activate(find_node(tr("Add expense")))
    expect(["Expense name"])
    activate(find_node(tr("Supplier prices")))
    expect(["Go to shopping list", "Find with AI"])
    activate(find_node(tr("Find with AI")))
    expect(["Find local prices", "Country", "City (optional)", "Only items without a price", "Search prices"])
    current = "Mid-range"
    for choice, hint in (("Premium", "Higher-end materials, construction or finish."),
                         ("Compare all", "Choose from up to three offers for each product.")):
        picker = find_node(tr("Price range") + " · " + tr(current), exact=True)
        assert picker.get_role() == Atspi.Role.COMBO_BOX, picker.get_role()
        activate(picker)
        expect(["Entry-level", "Mid-range", "Premium", "Compare all"])
        activate(find_node(tr(choice), exact=True))
        expect([tr("Price range") + " · " + tr(choice), hint], absent_prefixes=(tr("Entry-level"),))
        current = choice
    assert find_node(tr("Search prices"), exact=True).get_role() == Atspi.Role.PUSH_BUTTON
    assert find_node(tr("Only items without a price"), exact=True).get_role() == Atspi.Role.CHECK_BOX
    key("Escape")
    expect(["Go to shopping list"])
    activate(find_node(tr("Scenarios")))
    expect(["Save current budget", "Scenario name"])
    key("Escape")
    expect(["Project tools"], absent_prefixes=(tr("Scenario name"),))
    print("Navigated the budget and checked measurements, shopping and optional price discovery.")
    # Inspect the values of a locked selection without unlocking the layer.
    for layer in ("Structure", "Notes"):
        activate(find_node(tr(layer) + " · " + tr("Visible")))
    activate(find_node(tr("Furniture") + " · " + tr("Lock")))
    key("ctrl+a")
    expect(["Open layers", "Group", "Dimensions", "Width", "Height", "Price", "Finish"])
    activate(find_node(tr("Actions")))
    expect(["Duplicate", "Rotate 90°", "Save to custom library", "Delete selection"])
    key("Escape")
    activate(find_node(tr("Open layers")))
    for _ in range(3):
        key("ctrl+z")
    key("Escape")
    expect(["Layers", "Import blueprint", object_name("Wall", 2)])
    print("Inspected a locked furniture layer and restored the original layer state.")
    activate(find_node(tr("Export")))
    expect(["Walkthrough", "Images and video", "Drawings", "3D model", "Project details", "Save walkthrough"])
    activate(find_node(tr("Project details")))
    expect(["Shopping list   CSV", "Project data   JSON"])
    activate(find_node(tr("Drawings")))
    expect(["Floor plan picture", "Scale drawing"])
    activate(find_node(tr("3D model")))
    expect([tr("Format") + " · GLB", "Alder apartment.glb"])
    activate(find_node(tr("Images and video")))
    expect(["Saved viewpoints", "Preview", "Render PNG", tr("Width") + " · 1280 px"])
    activate(find_node(tr("Cancel") + " · " + tr("Export")))
    print("Opened a level and switched export formats through accessible controls.")
    sofa = object_name("Furniture", 23)
    door = object_name("Door", 15)
    living = object_name("Room", 19)
    bedroom = object_name("Room", 20)
    expect(["Objects on this floor", bedroom, sofa, door, object_name("Window", 12),
            tr("3D view") + " · " + tr("Orbit")])
    activate(find_node(sofa, "X 655 mm"))
    expect(["Dimensions", "Position", "Finish", "Width", "Height", "Elevation", "Angle", tr("Material") + " · " + tr("Linen"),
            tr("Tint") + " · #699087"])
    key("F1")
    expect(["Using Open Home 3D", "Search help", "Your first edit", "Keyboard shortcuts"])
    sp.run(["xdotool", "type", "--delay", "60", "PDF"], check=True)
    expect(["Search results", "Trace a drawing", "Print and share"])
    assert tr("Your first edit") not in names()
    key("ctrl+a")
    sp.run(["xdotool", "type", "--delay", "60", "Ctrl+k"], check=True)
    expect(["Search results", "Insert by measurement"])
    key("Escape")
    key("Right")
    find_node(sofa, "X 665 mm")
    key("ctrl+z")
    find_node(sofa, "X 655 mm")
    activate(find_node(tr("Hide")))
    # The pinned heading can remain for one frame after the object is hidden.
    # Check the plan and the absence of the object in the same tree snapshot.
    expect(["Objects on this floor", bedroom, door], absent_prefixes=(sofa,))
    key("shift+h")
    find_node(sofa, "X 655 mm")
    key("ctrl+a")
    expect(["Actions", "Hide"])
    activate(find_node(tr("Actions")))
    expect(["Copy", "Rotate 15°", "Delete selection", "Hide"])
    key("Escape")
    key("Escape")
    activate(find_node(tr("Walk")))
    activate(find_node(tr("Visitor")))
    expect(["Visitor height", "Eye height", "Reset"])
    key("Escape")
    activate(find_node(tr("Orbit")))
    print("Verified hiding, restoring, selecting the whole floor and opening visitor settings.")
    activate(find_node(door, tr("Centre")))
    expect(["Reverse swing", "Sill"])
    key("Escape")
    key("F6")
    assert living in find_node("1/").get_name()
    key("F6")
    assert bedroom in find_node("2/").get_name()
    key("shift+F6", delay=1)
    assert living in find_node("1/").get_name()
    key("F7")
    expect(["Room name"])
    key("ctrl+a")
    sp.run(["xdotool", "type", "--delay", "60", "Salon"], check=True)
    key("Return")
    # The object button has a name after its ID. The pinned heading ends at the ID.
    assert "Salon" in find_node(living + " ").get_name()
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
    assert tr("No matches") not in names()
    key("Escape")
    key("ctrl+k")
    expect(["Insert by measurement", "Search", "X mm", "Y mm", "Angle"])
    sp.run(["xdotool", "type", "--delay", "60", "Stool"], check=True)
    expect(["1/3  " + tr("Stool")])
    key("Return")
    expect(["Furniture name", "Price", "Stool"])
    print("Selected canvas controls, undid a measured edit, renamed a room and added a stool.")
    activate(find_node(tr("Assistant")))
    expect(["Connect a model", "OpenAI", "Ollama", "API key", "Model ID", "List models",
            "Enable editor tools", "Use model"])
    activate(find_node("Ollama"))
    expect(["http://localhost:11434/v1", "Model ID", "List models", "Use model"])
    assert tr("API key") not in names()
    # Use a dummy model ID to reach the composer without a model list or a
    # network request. Settings live in the isolated XDG config directory.
    model = find_node(tr("Model ID")).get_extents(Atspi.CoordType.WINDOW)
    window = sp.check_output(["xdotool", "getwindowfocus"], text=True).strip()
    sp.run(["xdotool", "mousemove", "--window", window, str(model.x+45),
            str(model.y+model.height+18), "click", "1"], check=True)
    time.sleep(.35)
    sp.run(["xdotool", "type", "--delay", "45", "fixture-chat"], check=True)
    time.sleep(.45)
    activate(find_node(tr("Use model")))
    expect(["Read only", "Live", "Web search", "Attach image", "Send"])
    web = find_node(tr("Web search"), exact=True)
    assert web.get_role() == Atspi.Role.CHECK_BOX and not web.get_state_set().contains(Atspi.StateType.CHECKED)
    activate(web)
    assert find_node(tr("Web search"), exact=True).get_state_set().contains(Atspi.StateType.CHECKED)
    activate(find_node(tr("Attach image")))
    expect(["File name or absolute path", "Cancel"])
    sp.run(["xdotool", "type", "--delay", "45", "oh3dnofilexyz"], check=True)
    expect(["Clear filter", "No matching files here."])
    activate(find_node(tr("Clear filter")))
    assert tr("Clear filter") not in names()
    key("Escape")
    expect(["Read only", "Live", "Attach image"])
    print("Verified provider settings, web search, live preview and the attachment picker without connecting.")
finally:
    app.terminate()
    app.wait(timeout=10)
    Atspi.exit()
