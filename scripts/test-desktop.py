#!/usr/bin/env python3
"""Exercise the editor with real mouse events in a private X server.

Requires Pillow, xdotool, ImageMagick import, mutool, Xvfb and xauth.
The systemfonts case also needs Fontconfig's fc-list.
Only sends events to the window of a process this test started.
"""
import argparse
import base64
import contextlib
import csv
from decimal import Decimal
import json
import math
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile
import time
import zipfile

from PIL import Image, ImageChops, ImageStat

from graphics import check_log
from chat_fixture import Provider, KEY, MODEL, READ, clear_provider


parser = argparse.ArgumentParser()
parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
parser.add_argument("--out", type=Path, default=Path("target/desktop-tests"))
parser.add_argument("--cold", action="store_true",
                    help="Start with a temporary empty driver cache for this invocation.")
tests = ["example", "menus", "library", "batch", "batch_arch", "rectangle", "filefilter", "picture", "visibility", "visitor", "handles", "rulers", "graphics", "systemfonts", "lettering", "measured", "insert", "openings", "slabs", "treads", "clipboard", "architecture", "fittings", "inspector", "finishes", "surfaces", "maps", "trim", "blueprint", "ink", "pages", "editing", "history", "layouts", "styles", "chat", "chat_web", "chat_live", "chat_continue", "furniture_chat", "furniture_set", "finish_chat", "attachments", "chat_sheets", "chat_storage", "chat_retry", "provider", "profiles", "commands", "agent", "live", "recovery", "readonly", "concurrent", "model", "outputs", "exchange", "photo", "multiview", "depth", "panorama", "preview", "movie", "cameras", "navigation", "dense", "duplex", "structure", "cabinet", "support", "project", "costs", "shopping", "localprices", "priceranges", "sheets", "help", "locale", "migration"]
parser.add_argument("--test", action="append", choices=["all", "language", *tests],
                    help="Run a case. Repeat for a group, or omit to run the full suite.")
args = parser.parse_args()
selected = set(args.test or ["all"])
if "language" in selected:
    selected.add("chat")
binary = args.binary.resolve()
out = args.out.resolve()
out.mkdir(parents=True, exist_ok=True)
if not os.environ.get("OH3D_ISOLATED_X11"):
    env = os.environ.copy()
    env.pop("WAYLAND_DISPLAY", None)
    env.pop("WAYLAND_SOCKET", None)
    env["OH3D_ISOLATED_X11"] = "1"
    env["OH3D_SIZE"] = "1440x900"
    env["OH3D_LANG"] = "en"
    env["WINIT_UNIX_BACKEND"] = "x11"
    env["X11_SCALE_FACTOR"] = "1"
    sys.exit(sp.call(["xvfb-run", "-a", "-s", "-screen 0 1920x1080x24 -nolisten tcp",
                      sys.executable, *sys.argv], env=env))


def xdo(*commands):
    return sp.check_output(["xdotool", *(str(c) for c in commands)], text=True, timeout=25).strip()


class Window:
    def __init__(self, process):
        self.process = process
        deadline = time.monotonic() + 25
        while time.monotonic() < deadline:
            if process.poll() is not None:
                raise RuntimeError(f"Editor exited before mapping the window ({process.returncode})")
            try:
                self.id = xdo("search", "--onlyvisible", "--all", "--pid", process.pid,
                              "--name", "^Open Home 3D").splitlines()[0]
                break
            except (sp.CalledProcessError, IndexError):
                time.sleep(.15)
        else:
            raise TimeoutError("Editor did not open a window in 25 seconds")
        xdo("windowfocus", self.id)
        self.move(1, 150)
        time.sleep(float(os.environ.get("OH3D_SETTLE", "4")))

    def shot(self, label):
        assert self.process.poll() is None, "Application exited early"
        path = out / (label + ".png")
        sp.run(["import", "-window", self.id, path], check=True, timeout=15)
        return Image.open(path).convert("RGB")

    def wait_for(self, label, ready):
        deadline = time.monotonic() + 10
        while True:
            image = self.shot(label)
            if ready(image):
                return image
            if time.monotonic() >= deadline:
                raise AssertionError(f"Editor did not reach {label}")
            time.sleep(.15)

    def export(self, page):
        """Open a category even when the editor remembers the previous selection."""
        self.click(1357, 27)
        rows = {"tour": 295, "render": 362, "drawings": 429, "model": 496, "details": 563}
        self.click(430, rows[page])

    def export_primary(self):
        self.click(1035, 664)

    def wait_file_field(self, label):
        # The file chooser can take an extra frame to measure its contents
        # and transfer focus. Type only when the field has its blue outline.
        def focused(image):
            def blue(x, y):
                r, _, b = image.getpixel((x, y))
                return b > r + 90

            middle = image.width // 2
            lines = [y for y in range(image.height // 2, image.height // 2 + 205)
                     if all(blue(x, y) for x in range(middle - 230, middle + 231, 25))]
            return len(lines) >= 2 and lines[-1] - lines[0] >= 16
        self.wait_for(label, focused)

    def move(self, x, y):
        xdo("mousemove", "--window", self.id, x, y)

    def click(self, x, y):
        self.move(x, y)
        xdo("click", "1")
        time.sleep(.45)

    def drag(self, x, y, dx, dy):
        self.move(x, y)
        time.sleep(.25)
        xdo("mousedown", "1")
        time.sleep(.2)
        for step in (0.25, 0.6, 1):
            self.move(round(x+dx*step), round(y+dy*step))
            time.sleep(.2)
        xdo("mouseup", "1")
        time.sleep(.5)

    def key(self, key):
        xdo("key", "--delay", "100", key)
        time.sleep(.65)


@contextlib.contextmanager
def editor(name, *files):
    with (out / (name + ".log")).open("w") as log:
        proc = sp.Popen([binary, *files], stdout=log, stderr=log)
        try:
            yield Window(proc)
            assert proc.poll() is None
        finally:
            proc.terminate()
            proc.wait(timeout=10)
    check_log(out / (name + ".log"))


def read(path):
    with zipfile.ZipFile(path) as archive:
        return json.loads(archive.read("project.json"))["levels"][0]


def verify_project(path, dx):
    level = read(path)
    partition = next(w for w in level["walls"] if w["id"] == 8)
    assert partition["a"] == [4120+dx, 0], partition
    assert partition["b"] == [4120+dx, 3120]
    door, = partition["openings"]
    assert door["id"] == 9 and door["width"] == 900 and door["offset"] == 1560
    areas = {}
    for room in level["rooms"]:
        points = room["points"]
        areas[room["name"]] = abs(sum(x*v-y*u for (x,y),(u,v) in zip(points, points[1:]+points[:1]))) / 2e6
    assert areas == {"Living room": 12+dx*.003, "Bedroom": 9-dx*.003}, areas
    sp.run([binary, "check", path], stdout=sp.DEVNULL, check=True)


def prototype(root, name):
    file = root / (name + ".oh3d")
    sp.run([binary, "example", file, "--prototype"], check=True)
    verify_project(file, 0)
    return file


def choose_path(window, path, label):
    window.wait_file_field(label)
    window.key("ctrl+a")
    xdo("type", "--delay", "28", str(path))
    window.key("Return")


def exercise_menus(root):
    """Open the four templates, reopen recent files and guard unsaved work."""
    path = prototype(root, "first")
    recent = root / "state/open-home3d/recent.json"
    with editor("menus", path) as window:
        assert json.loads(recent.read_text()) == [str(path)]
        window.click(258, 26)
        window.click(310, 424)  # Edit > Select all
        window.shot("menu-selected")
        window.key("Delete")
        window.key("ctrl+s")
        assert not read(path)["walls"] and not read(path)["rooms"]
        window.key("ctrl+z")
        window.key("ctrl+s")
        verify_project(path, 0)
        for index, (name, count) in enumerate([
            ("Alder apartment", 1), ("Adjoining rooms", 1),
            ("Willow house", 2), ("Rowan townhouse", 3)
        ]):
            window.click(210, 26)
            window.move(320, 100)
            time.sleep(.65)
            if not index:
                window.shot("menu-templates")
            window.move(465, 100)
            time.sleep(.25)
            window.click(491, 100 + 36 * index)
            window.key("ctrl+shift+s")
            saved = root / f"home-{index}.oh3d"
            choose_path(window, saved, f"menu-save-{index}")
            with zipfile.ZipFile(saved) as archive:
                model = json.loads(archive.read("project.json"))
            assert model["name"] == name and len(model["levels"]) == count, model["name"]
        assert json.loads(recent.read_text()) == [str(root / f"home-{i}.oh3d") for i in [3, 2, 1, 0]] + [str(path)]
    with editor("recent") as window:
        window.click(210, 26)
        window.move(315, 135)
        time.sleep(.7)
        window.shot("menu-recent")
        window.move(470, 135)
        time.sleep(.25)
        window.click(482, 135 + 4 * 36)  # Open the initial project after restart.
        assert json.loads(recent.read_text())[0] == str(path)
        window.drag(581, 442, 16, 0)
        window.click(210, 26)
        window.move(335, 135)
        time.sleep(.65)
        window.move(455, 135)
        time.sleep(.25)
        window.click(482, 171)
        window.shot("menu-unsaved")
        window.key("Escape")
        window.key("ctrl+s")
        verify_project(path, 250)
        assert json.loads(recent.read_text())[0] == str(path)
        window.click(210, 26)
        window.move(310, 135)
        time.sleep(.65)
        window.move(470, 135)
        time.sleep(.25)
        window.click(503, 329)  # Clear recent projects
        assert json.loads(recent.read_text()) == [] and saved.is_file()
        verify_project(path, 250)


def visitor_marker(image, x, y):
    pixels = [image.getpixel((u, v)) for u in range(x-8, x+9) for v in range(y-8, y+9)]
    return sum(b > r + 95 and b > g + 55 for r, g, b in pixels)


def exercise_library(root):
    """Choose nonadjacent pieces, place, undo, drag a range and insert at centre."""
    path = prototype(root, "library")

    def modified_click(modifier, x, y):
        xdo("keydown", modifier)
        try:
            window.click(x, y)
        finally:
            xdo("keyup", modifier)

    def verify(*keys):
        window.key("ctrl+s")
        items = read(path)["items"]
        assert [i["kind"] for i in items] == list(keys), items
        for index, a in enumerate(items):
            for b in items[:index]:
                assert any(abs(a["pos"][k] - b["pos"][k]) >= (a[size] + b[size]) / 2
                           for k, size in enumerate(("width", "depth"))), (a, b)

    with editor("library", path) as window:
        window.click(58, 312)
        modified_click("ctrl", 176, 319)
        modified_click("ctrl", 176, 430)
        modified_click("ctrl", 176, 319)
        window.move(450, 499)
        time.sleep(.5)
        window.shot("multi-place")
        window.click(450, 499)
        window.shot("multi-selected")
        verify("sofa", "plant")
        window.key("ctrl+z")
        verify()
        window.key("ctrl+y")
        verify("sofa", "plant")
        window.key("ctrl+z")
        window.click(58, 313)
        modified_click("shift", 181, 430)
        window.shot("multi-range")
        window.drag(181, 430, 950, 88)
        window.shot("multi-3d")
        verify("sofa", "chair", "coffee", "plant")
        window.key("ctrl+z")
        window.click(58, 313)
        window.click(93, 218)  # Keep the first choice while filtering.
        xdo("type", "palm")
        time.sleep(.5)
        modified_click("ctrl", 58, 313)
        window.shot("multi-filtered")
        window.click(44, 848)  # Insert 2
        verify("sofa", "plant")
        window.key("ctrl+z")
        window.click(58, 313)
        window.key("Escape")
        window.click(450, 499)
        verify()


def exercise_batch(root):
    """Mixed properties, locks, snapshots and shared assets must apply to the entire selection."""
    path = prototype(root, "batch")

    def save():
        window.key("ctrl+s")
        return read(path)["items"]

    def number(y, v):
        window.click(182, y)
        window.key("ctrl+a")
        xdo("type", "--delay", "45", str(v))
        window.key("Return")

    with editor("batch", path) as window:
        window.click(58, 312)
        xdo("keydown", "ctrl")
        window.click(64, 434)
        xdo("keyup", "ctrl")
        window.click(447, 488)
        before = save()
        assert [i["kind"] for i in before] == ["sofa", "coffee"]
        window.shot("batch-selected")
        window.click(20, 215)  # Lock both pieces.
        window.click(110, 778)  # Inert while locked.
        assert save() == [{**i, "locked": True} for i in before]
        window.shot("batch-lock")
        window.click(20, 215)
        assert save() == before

        # Create a mixed lock, unlock in one click and use the colour
        # picker itself, in addition to the palette and material controls.
        window.key("Escape")
        window.click(400, 495)
        window.click(19, 215)
        assert [i["locked"] for i in save()] == [True, False]
        xdo("keydown", "shift")
        window.click(505, 488)
        xdo("keyup", "shift")
        window.shot("batch-partly-locked")
        window.click(51, 241)
        assert save() == before
        window.click(221, 711)
        window.shot("batch-colour")
        window.click(418, 445)
        window.key("Escape")
        picked = save()
        color = picked[0]["surface"]["color"]
        assert color not in [i["surface"]["color"] for i in before]
        assert picked == [{**i, "surface": {**i["surface"], "color": color}} for i in before]
        window.key("ctrl+z")
        assert save() == before
        window.click(110, 778)
        blue = save()
        assert blue == [{**i, "surface": {**i["surface"], "color": [64, 102, 155]}} for i in before]
        window.key("ctrl+z")
        assert save() == before
        window.key("ctrl+y")
        assert save() == blue
        number(412, 2200)  # Same as the first piece, different from the second.
        assert save() == [{**i, "width": 2200} for i in blue]
        window.key("ctrl+z")
        number(545, 2350)  # Change the centre without collapsing the arrangement.
        shifted = save()
        assert shifted == [{**i, "pos": [i["pos"][0]+300, i["pos"][1]]} for i in blue], shifted
        window.click(111, 711)
        window.click(111, 615)  # Linen, already the first material.
        linen = save()
        assert linen == [{**i, "surface": {**i["surface"], "finish": "linen"}} for i in shifted]
        window.click(64, 844)
        window.click(92, 769)  # Save current finish
        assert save() == linen
        with zipfile.ZipFile(path) as archive:
            swatch, = json.loads(archive.read("project.json"))["swatches"]
            assert swatch["surface"] == linen[0]["surface"]
        window.click(141, 744)
        window.click(72, 844)
        window.shot("batch-saved")
        window.click(104, 810)
        assert save() == linen
        window.click(66, 811)
        window.move(172, 622)
        xdo("click", "--repeat", "12", "--delay", "100", 5)
        time.sleep(.8)
        window.shot("batch-advanced")
        src = root / "tint.png"
        Image.new("RGB", (37, 29), (75, 141, 65)).save(src)
        window.click(151, 840)
        choose_path(window, src, "batch-texture")
        textured = save()
        tex = textured[0]["surface"]["texture"]
        assert all(i["surface"]["texture"] == tex for i in textured)
        window.key("ctrl+z")
        assert save() == linen
        window.key("ctrl+y")
        assert save() == textured
        window.key("ctrl+g")
        grouped = save()
        assert grouped[0]["group"] and grouped[0]["group"] == grouped[1]["group"]
        window.key("ctrl+shift+g")
        assert save() == textured


def exercise_batch_arch(root):
    """Paint just the selected room or wall surfaces, then change two doors together."""
    path = prototype(root, "arch-batch")
    with zipfile.ZipFile(path) as src:
        project = json.loads(src.read("project.json"))
    walls = project["levels"][0]["walls"]
    door, = walls[6]["openings"]
    walls[0]["openings"].append({**door, "id": project["next_id"], "offset": 2060., "width": 740.})
    project["next_id"] += 1
    with zipfile.ZipFile(path, "w") as out_file:
        out_file.writestr("project.json", json.dumps(project))

    def select_pair(a, b):
        window.click(*a)
        xdo("keydown", "shift")
        window.click(*b)
        xdo("keyup", "shift")

    def number(y, text):
        window.click(182, y)
        window.key("ctrl+a")
        xdo("type", "--delay", "45", str(text))
        window.key("Return")

    def saved():
        window.key("ctrl+s")
        return read(path)

    blue = [64, 102, 155]
    with editor("arch-batch", path) as window:
        before = read(path)
        select_pair((428, 505), (679, 499))
        window.click(181, 409)
        window.shot("batch-ceiling")
        window.click(111, 508)
        painted = saved()
        assert painted["rooms"] == [{**r, "ceiling": {**r["ceiling"], "color": blue}}
                                    for r in before["rooms"]]
        assert painted["walls"] == before["walls"]
        select_pair((336, 405), (662, 405))
        window.click(88, 412)
        window.click(88, 485)  # Left side
        window.shot("batch-left")
        window.click(111, 531)
        left = saved()
        assert left["walls"] == [
            {**w, "left": {**w["surface"], "color": blue}} if i < 2 else w
            for i, w in enumerate(before["walls"])]
        assert left["rooms"] == painted["rooms"]
        select_pair((449, 405), (581, 503))
        number(546, 37)
        window.click(20, 512)
        number(613, 4)
        number(647, 2)
        window.shot("batch-panes")
        result = saved()
        originals = [o for w in left["walls"] for o in w["openings"]]
        changed = [o for w in result["walls"] for o in w["openings"]]
        assert len(changed) == 2 and changed[0]["width"] != changed[1]["width"]
        for a, b in zip(originals, changed):
            assert b == {**a, "joinery": {"style": "hinged", "right": False, "glazed": True,
                                           "columns": 4, "rows": 2, "open": 37, "price": 0.}}, b
        window.key("ctrl+z")
        for wall in saved()["walls"]:
            for fitting in wall["openings"]:
                assert fitting["joinery"]["rows"] == 1
                assert fitting["joinery"]["columns"] == 4
        window.key("ctrl+y")
        assert saved() == result


def exercise_rectangle(root):
    """Preview, modify, cancel and rebind a selection without moving furniture."""
    path = prototype(root, "rectangle")
    config = root / "config/open-home3d/settings.json"

    def selected(*kinds, door=False):
        window.key("h")
        window.key("ctrl+s")
        level = read(path)
        assert [i["kind"] for i in level["items"] if i.get("hidden")] == list(kinds), level["items"]
        assert all(not w.get("hidden") for w in level["walls"] + level["rooms"])
        opening, = level["walls"][6]["openings"]
        assert opening.get("hidden", False) == door, opening
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == before

    def rebind(modifier):
        window.click(258, 26)
        window.click(307, 760)
        window.click(744, 528)
        window.shot("rectangle-choices-" + modifier)
        window.click(730, {"ctrl": 565, "shift": 598, "alt": 637}[modifier])
        window.click(650, 664)
        settings = json.loads(config.read_text())
        assert settings["rectangle_key"] == modifier, settings

    with editor("rectangle", path) as window:
        window.click(58, 312)
        xdo("keydown", "ctrl")
        window.click(64, 434)
        xdo("keyup", "ctrl")
        window.click(447, 488)
        window.key("ctrl+s")
        before = read(path)
        window.key("Escape")
        xdo("keydown", "ctrl")
        window.move(330, 427)
        xdo("mousedown", 1)
        time.sleep(.2)
        window.move(508, 528)
        time.sleep(.25)
        xdo("keyup", "ctrl")  # Capture lasts until release.
        window.move(569, 546)
        time.sleep(.5)
        drag = window.shot("rectangle-drag")
        xdo("mouseup", 1)
        time.sleep(.65)
        done = window.shot("rectangle-selected")
        assert ImageChops.difference(drag, done).crop((337, 430, 567, 545)).getbbox()
        selected("sofa", "coffee")
        xdo("keydown", "ctrl")
        window.drag(330, 422, 156, 122)
        xdo("keydown", "shift")
        window.drag(482, 436, 84, 105)
        xdo("keyup", "shift")
        xdo("keydown", "alt")
        window.drag(330, 422, 156, 122)
        xdo("keyup", "alt")
        xdo("keyup", "ctrl")
        selected("coffee")
        window.click(398, 490)
        xdo("keydown", "ctrl")
        window.move(529, 480)  # Start on a piece, even though it is movable.
        xdo("mousedown", 1)
        time.sleep(.2)
        window.move(447, 501)
        time.sleep(.5)
        window.shot("rectangle-crossing")
        xdo("keyup", "ctrl")
        window.key("Escape")
        xdo("mouseup", 1)
        time.sleep(.35)
        selected("sofa")
        window.click(682, 126)  # Plan toolbar
        window.drag(529, 480, -82, 21)
        selected("sofa", "coffee", door=True)  # The crossing also clips the door swing.
        rebind("shift")

    for modifier, next_key in [("shift", "alt"), ("alt", "ctrl"), ("ctrl", None)]:
        with editor("rectangle-reopen-" + modifier, path) as window:
            xdo("keydown", modifier)
            window.drag(529, 480, -82, 21)
            if modifier == "alt":
                xdo("keydown", "ctrl")  # Subtract with Ctrl when Alt is the trigger.
                window.drag(330, 422, 156, 122)
                xdo("keyup", "ctrl")
            xdo("keyup", modifier)
            if modifier == "alt":
                selected("coffee", door=True)
            else:
                selected("sofa", "coffee", door=True)
            if next_key:
                rebind(next_key)


def exercise_filefilter(root):
    """Filter beyond the visible rows, clear, restore a match and double-click it."""
    path = prototype(root, "first")
    for i in range(12):
        shutil.copyfile(path, root / f"Apartment-{i:02}.oh3d")
    target = root / "Zulu Café.oh3d"
    sp.run([binary, "example", target], check=True)
    (root / "Zulu Café.jpg").write_bytes(b"")
    with editor("filefilter", path) as window:
        window.key("ctrl+o")
        window.wait_file_field("filter-all")
        xdo("type", "--delay", "65", "cAfE")
        time.sleep(.65)
        result = window.shot("filter-result")
        assert result.crop((470, 380, 660, 540)).getextrema()[0][0] > 200
        window.click(790, 290)  # Clear filter, returning focus to the name field.
        all_entries = window.shot("filter-cleared")
        assert all_entries.crop((470, 380, 660, 540)).getextrema()[0][0] < 100
        xdo("type", "--delay", "65", "cAfEx")
        time.sleep(.5)
        empty = window.shot("filter-empty")
        window.key("BackSpace")
        again = window.shot("filter-match")
        row = (470, 338, 680, 370)
        assert ImageChops.difference(result.crop(row), again.crop(row)).getbbox() is None
        assert ImageChops.difference(empty.crop(row), again.crop(row)).getbbox()
        window.move(504, 354)
        xdo("click", "--repeat", 2, "--delay", 125, 1)
        time.sleep(.9)
        recent = root / "state/open-home3d/recent.json"
        assert json.loads(recent.read_text())[0] == str(target)
        original = path.read_bytes()
        window.key("ctrl+shift+s")
        choose_path(window, path, "filter-save")
        window.shot("filter-confirm")
        window.key("Escape")
        assert path.read_bytes() == original


def exercise_picture(root):
    path = root / "picture.oh3d"
    sp.run([binary, "example", path], check=True)
    original = path.read_bytes()
    for scale, box in [(1., (258, 147, 840, 866)), (1.25, (295, 184, 859, 858))]:
        config = root / "config/open-home3d/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text(json.dumps({"zoom": scale, "language": "en", "contrast": False, "rulers": scale != 1.}))
        name = f"picture-{scale}"
        with editor(name, path) as window:
            window.key("ctrl+a")
            window.move(591, 454)
            xdo("click", "--repeat", 3, "--delay", 90, 4)
            time.sleep(.85)
            x, y = round(210 * scale), round(26 * scale)
            window.move(x, y)
            time.sleep(.45)
            reference = window.shot(name + "-reference").crop(box)
            window.click(x, y)
            window.click(round(302 * scale), round(463 * scale))
            output = root / (name + ".png")
            choose_path(window, output, name + "-picker")
            picture = Image.open(output).convert("RGB")
            assert reference.size == picture.size, picture.size
            difference = ImageChops.difference(reference, picture)
            shutil.copyfile(output, out / output.name)
            assert difference.getbbox() is None, (name, difference.getbbox())
            if scale == 1.:
                # The command also works from 3D only. Compare the picture
                # with the full-width plan including a live visitor marker.
                window.click(1008, 124)  # Walk
                window.click(1260, 76)   # Plan
                window.move(x, y)
                time.sleep(.5)
                reference = window.shot("picture-plan-reference").crop((258, 147, 1440, 866))
                # Widening the plan at 205% zoom used to lose both grips.
                x0, y0 = reference.width // 2, reference.height // 2
                assert visitor_marker(reference, x0, y0) > 65
                assert visitor_marker(reference, x0 - 12, y0 - 37) > 25
                window.click(1400, 76)   # 3D only
                window.shot("picture-3d")
                window.click(x, y)
                window.click(302, 463)
                output = root / "picture-from-3d.png"
                choose_path(window, output, "picture-3d-picker")
                picture = Image.open(output).convert("RGB")
                assert reference.size == picture.size, picture.size
                assert ImageChops.difference(reference, picture).getbbox() is None
                shutil.copyfile(output, out / output.name)
            assert path.read_bytes() == original


def exercise_visibility(root):
    """Hide without deleting, find and restore, and reopen a fully hidden floor."""
    path = root / "visibility.oh3d"
    sp.run([binary, "example", path], check=True)
    before = read(path)
    sofa = next(i for i in before["items"] if i["kind"] == "sofa")

    def find():
        window.key("ctrl+f")
        xdo("type", "--delay", "45", f"#{sofa['id']}")
        time.sleep(.3)
        window.key("Return")

    def save():
        window.key("ctrl+s")
        return read(path)

    with editor("visibility", path) as window:
        initial = window.shot("visible")
        find()
        window.shot("visibility-inspect")
        window.click(160, 179)  # Hide
        hidden = save()
        assert [i["id"] for i in hidden["items"] if i.get("hidden")] == [sofa["id"]]
        frame = window.shot("visibility-hidden")
        for box in [(258, 147, 840, 866), (867, 147, 1418, 820)]:
            assert ImageChops.difference(initial.crop(box), frame.crop(box)).getbbox()
        window.key("ctrl+z")
        assert save() == before
        window.key("ctrl+y")
        assert save() == hidden
        find()  # A hidden result is explicitly offered as Show and inspect.
        assert save() == before
        window.key("h")
        assert save() == hidden
        window.click(258, 26)
        window.move(332, 497)
        time.sleep(.8)
        window.shot("visibility-restore")
        window.click(566, 547)
        assert save() == before
        window.key("ctrl+a")
        window.shot("visibility-multiple")
        window.key("h")
        all_hidden = save()
        assert all(i["hidden"] for k in ("walls", "rooms", "items") for i in all_hidden[k])
        window.shot("visibility-all-hidden")
    with editor("visibility-reopen", path) as window:
        window.click(170, 125)
        window.shot("visibility-project")
        window.key("ctrl+a")
        window.key("Delete")
        assert save() == all_hidden
        window.key("shift+h")
        assert save() == before
        window.shot("visibility-shown")


def exercise_visitor(root):
    """Grab, turn and resize the visitor without creating project edits."""
    path = prototype(root, "visitor")
    original = path.read_bytes()
    settings = root / "config/open-home3d/settings.json"

    def changes(a, b):
        region = (875, 175, 1400, 780)
        return sum(ImageStat.Stat(ImageChops.difference(a.crop(region), b.crop(region))).mean)

    with editor("visitor", path) as window:
        window.click(1008, 124)  # Walk
        first = window.wait_for("visitor-walk", lambda im: visitor_marker(im, 449, 506) > 65)
        window.drag(449, 506, -40, -47)
        moved = window.shot("visitor-moved")
        assert visitor_marker(moved, 409, 459) > 65 and visitor_marker(moved, 449, 506) < 10
        assert changes(first, moved) > 10
        window.drag(448, 459, -39, 39)
        turned = window.shot("visitor-turned")
        assert visitor_marker(turned, 409, 498) > 25 and visitor_marker(turned, 448, 459) < 10
        assert changes(moved, turned) > 15
        window.click(1327, 123)
        window.click(1301, 161)
        window.key("ctrl+a")
        xdo("type", "--delay", "55", "1.2 m")
        window.key("Return")
        window.shot("visitor-settings")
        assert json.loads(settings.read_text())["visitor_height"] == 1200
        window.click(1122, 125)
        shorter = window.shot("visitor-short")
        assert changes(turned, shorter) > 5
        window.click(1070, 124)  # Follow
        window.drag(409, 459, 35, 44)
        follow = window.shot("visitor-follow")
        assert visitor_marker(follow, 444, 503) > 65
        assert changes(shorter, follow) > 5
        window.move(444, 503)
        xdo("mousedown", "1")
        time.sleep(.3)
        window.move(484, 550)
        time.sleep(.35)
        window.key("Escape")
        xdo("mouseup", "1")
        time.sleep(.4)
        assert visitor_marker(window.shot("visitor-cancelled"), 444, 503) > 65
        assert path.read_bytes() == original
    with editor("visitor-prefs", path) as window:
        window.click(258, 26)
        window.click(307, 760)  # Edit > Preferences
        window.shot("visitor-preferences")
        window.click(865, 613)  # Reset height
        window.click(648, 664)  # Apply
        assert json.loads(settings.read_text())["visitor_height"] == 1740
        assert path.read_bytes() == original


def exercise_handles(root):
    """Resize the rotated Alder sofa across each axis and move it by its body."""
    path = root / "handles.oh3d"
    sp.run([binary, "example", path], check=True)
    before = read(path)
    sofa = next(i for i in before["items"] if i["kind"] == "sofa")
    assert sofa["angle"] == -90

    def save():
        window.key("ctrl+s")
        return read(path)

    with editor("handles", path) as window:
        window.click(350, 447)
        window.shot("handles-selected")
        # Each drag deliberately includes motion perpendicular to the grip.
        # The width of this piece runs north-south, its depth east-west.
        for x, y, dx, dy, dimension, axis, sign in [
            (350, 387, 11, -19, "width", 1, -1),
            (350, 506, -12, 16, "width", 1, 1),
            (326, 447, 10, 9, "depth", 0, -1),
            (375, 447, 17, 11, "depth", 0, 1),
        ]:
            window.drag(x, y, dx, dy)
            level = save()
            (item,) = [b for a, b in zip(before["items"], level["items"]) if a != b]
            change = item[dimension] - sofa[dimension]
            assert change * sign * (dx, dy)[axis] > 0, item
            position = sofa["pos"].copy()
            position[axis] += sign * change / 2
            assert item == {**sofa, dimension: sofa[dimension] + change, "pos": position}, item
            window.key("ctrl+z")
            assert save() == before

        window.drag(375, 387, 12, -16)
        level = save()
        item = next(i for i in level["items"] if i["id"] == sofa["id"])
        assert item["pos"] == sofa["pos"]
        assert item["width"] > sofa["width"] and item["depth"] > sofa["depth"]
        window.key("ctrl+z")
        window.drag(350, 447, 17, 11)
        level = save()
        item = next(i for i in level["items"] if i["id"] == sofa["id"])
        assert item["pos"] != sofa["pos"] and item == {**sofa, "pos": item["pos"]}
        window.key("ctrl+z")
        assert save() == before


def exercise_rulers(root):
    path = root / "rulers.oh3d"
    sp.run([binary, "example", path], check=True)
    config = root / "config/open-home3d/settings.json"
    original = path.read_bytes()
    with editor("rulers", path) as window:
        window.shot("rulers-before")
        window.click(1232, 883)
        window.move(643, 567)
        time.sleep(.5)
        marked = window.shot("rulers-metric")
        # A marker on each ruler follows the pointer over the plan.
        def marker(x, y):
            r, _, b = marked.getpixel((x, y))
            return b > r + 75
        assert any(marker(x, 169) for x in range(641, 646))
        assert any(marker(280, y) for y in range(565, 570))
        assert json.loads(config.read_text())["rulers"]
        window.click(1301, 883)
        feet = window.shot("rulers-feet")
        top = (258, 147, 840, 172)
        assert ImageChops.difference(marked.crop(top), feet.crop(top)).getbbox()[2] > 420
        window.move(640, 511)
        xdo("click", "--repeat", 6, "--delay", 90, 4)
        time.sleep(.85)
        inches = window.shot("rulers-inches")
        assert ImageChops.difference(inches.crop(top), feet.crop(top)).getbbox()[2] > 420
        window.key("ctrl+z")
        # A slow zoom can span the autosave interval. Let the editor clear
        # the undone unit change before this fixture terminates the process.
        journal = Path(str(path) + ".autosave")
        deadline = time.monotonic() + 6
        while journal.exists() and time.monotonic() < deadline:
            time.sleep(.1)
        assert not journal.exists()
        assert path.read_bytes() == original
    with editor("rulers-reopen", path) as window:
        reopened = window.shot("rulers-reopened")
        corner = (258, 147, 283, 172)
        assert not ImageChops.difference(marked.crop(corner), reopened.crop(corner)).getbbox()
        window.click(1232, 883)
        assert not json.loads(config.read_text())["rulers"]
        assert path.read_bytes() == original


def exercise_graphics(root):
    """Pick a real Vulkan device, relaunch a home and protect unsaved edits."""
    path = prototype(root, "graphics")
    original = path.read_bytes()
    config = root / "config/open-home3d/settings.json"
    devices = json.loads(sp.check_output([binary, "render-devices"]))
    override = (os.environ.get("WGPU_BACKEND") == "gl"
                or "WGPU_ADAPTER_NAME" in os.environ
                or os.environ.get("WGPU_FORCE_FALLBACK_ADAPTER", "") not in ("", "false", "0"))

    def buttons(window, label):
        # The number of adapters and driver line lengths vary. Find the
        # first radio and the filled Apply button after layout settles.
        window.move(1100, 326)
        time.sleep(.45)
        frame = window.shot(label)
        radio = next(y for y in range(340, 575)
                     if all(frame.getpixel((x, y + delta)) == (225, 232, 241)
                            for x in [490, 498] for delta in [-3, 0, 3]))
        primary = [y for y in range(500, 822) if frame.getpixel((563, y)) == (30, 93, 196)]
        assert len(primary) > 10, label
        return radio, (primary[0] + primary[-1]) // 2

    if devices:
        with editor("graphics", path) as window:
            window.click(1171, 26)  # Opening unconfigured chat must not block restart.
            window.click(1171, 26)
            window.click(258, 26)
            window.click(307, 760)
            window.click(855, 664)  # Edit > Preferences > Graphics
            auto, apply = buttons(window, "graphics-preferences")
            window.click(494, auto + 36)
            window.shot("graphics-device")
            if override:
                window.click(575, apply)
            else:
                window.click(700, apply)  # Apply and restart
                # exec keeps the PID. Wait for the new window to be created.
                log = out / "graphics.log"
                deadline = time.monotonic() + 25
                while log.read_text().count("Creating new window") < 2:
                    assert time.monotonic() < deadline, "No graphics restart"
                    time.sleep(.15)
                window = Window(window.process)
            assert json.loads(config.read_text())["adapter"] == devices[0]["name"]
            assert original == path.read_bytes()
            window.click(1395, 883)
            auto, apply = buttons(window, "graphics-active")
            window.key("Escape")
            window.key("ctrl+a")
            window.key("Delete")
            window.click(1395, 883)
            window.click(494, auto)
            _, apply = buttons(window, "graphics-unsaved")
            if not override:
                window.click(700, apply)
                assert json.loads(config.read_text())["adapter"] == devices[0]["name"]
            window.click(575, apply)  # Save the preference even with unsaved edits
            assert "adapter" not in json.loads(config.read_text())
            window.key("ctrl+s")
            assert not read(path)["walls"]
            window.key("ctrl+z")
            window.key("ctrl+s")
            verify_project(path, 0)

    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text(json.dumps({"language": "en", "contrast": False, "zoom": 1.0,
                                  "rulers": True, "adapter": "Disconnected GPU"}))
    with editor("graphics-missing", path) as window:
        window.click(1395, 883)
        auto, _ = buttons(window, "graphics-fallback")
        window.click(494, auto)
        _, apply = buttons(window, "graphics-automatic")
        window.click(575, apply)
        data = json.loads(config.read_text())
        assert "adapter" not in data and data["rulers"]


def exercise_systemfonts(root):
    """Search fonts from a private installation, apply to multiple labels and reopen without it."""
    from unittest.mock import patch
    fonts = root / "fonts"
    fonts.mkdir()
    bundled = Path(__file__).resolve().parents[1] / "assets/fonts"
    for family in ("Mono", "Serif"):
        for face in ("Regular", "Bold", "Italic", "BoldItalic"):
            shutil.copy(bundled / f"Liberation{family}-{face}.ttf", fonts)
    config = root / "fontconfig.xml"
    config.write_text(f"""<fontconfig>
    <dir>{fonts}</dir>
    <cachedir>{root}/font-cache</cachedir>
    <match target="scan">
      <test name="family"><string>Liberation Mono</string></test>
      <edit name="family" mode="assign_replace"><string>Studio Mono</string></edit>
    </match>
    <match target="scan">
      <test name="family"><string>Liberation Serif</string></test>
      <edit name="family" mode="assign_replace"><string>Studio Serif</string></edit>
    </match>
    </fontconfig>""")

    path = root / "fonts.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)

    def type_text(text):
        xdo("type", "--delay", "45", text)
        time.sleep(.55)

    with patch.dict(os.environ, FONTCONFIG_FILE=str(config)):
        with editor("font-menu", path) as window:
            window.key("t")
            window.click(570, 474)
            type_text("Reading nook 123")
            initial = window.shot("font-lato")
            window.click(100, 317)
            type_text("stu")
            window.key("Down")
            window.shot("font-families")
            window.key("Return")
            window.key("ctrl+s")
            face = window.shot("font-serif")
            first, = read(path)["notes"]
            assert first["style"]["font"] == {"system": "Studio Serif"}
            assert first["text"] == "Reading nook 123"
            assert ImageChops.difference(initial, face).crop((492, 458, 648, 490)).getbbox()

            # Selecting with Enter in the popup must not submit the measured label.
            window.key("ctrl+k")
            window.key("alt+6")
            type_text("Measured label")
            window.click(100, 445)
            type_text("none")
            window.shot("font-no-results")
            window.key("Escape")
            window.click(100, 445)
            type_text("mono studio")
            window.key("Return")
            window.click(159, 485)
            window.shot("font-measured")
            assert read(path)["notes"] == [first]
            window.click(48, 694)
            window.key("ctrl+s")
            before = read(path)["notes"]
            assert len(before) == 2 and before[0] == first, before
            assert before[1]["style"]["font"] == {"system": "Studio Mono"}
            assert before[1]["style"]["underline"] and not first["style"]["underline"]
            window.key("ctrl+a")
            window.shot("font-mixed")
            window.click(104, 241)
            type_text("studio mono")
            window.key("Return")
            window.key("ctrl+s")
            changed = read(path)["notes"]
            assert changed[0] == {**first, "style": {**first["style"], "font": {"system": "Studio Mono"}}}
            assert changed[1] == before[1]
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert read(path)["notes"] == before
        with editor("fonts-installed", path) as window:
            used = window.shot("fonts-installed")

    with editor("fonts-unavailable", path) as window:
        fallback = window.shot("fonts-fallback")
        assert ImageChops.difference(used, fallback).crop((272, 165, 810, 790)).getbbox()
        window.key("F6")
        window.shot("fonts-missing-family")
        window.key("Right")
        window.key("ctrl+s")
        saved = read(path)["notes"]
        assert [n["style"] for n in saved] == [n["style"] for n in before]
        assert [n["pos"] for n in saved] != [n["pos"] for n in before]
        with zipfile.ZipFile(path) as archive:
            assert not any(n.lower().endswith((".otf", ".ttf", ".ttc")) for n in archive.namelist())


def exercise_lettering(root):
    """Format, rotate, grab a line away from its anchor and edit it again."""
    path = root / "labels.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)
    with editor("labels", path) as window:
        window.key("t")
        window.click(570, 474)
        xdo("type", "--delay", "42", "Reading nook")
        window.key("Return")
        xdo("type", "--delay", "42", "Bright in the morning")
        time.sleep(.65)
        window.click(100, 317)
        window.shot("label-faces")
        xdo("type", "--delay", "45", "liberation serif")
        window.key("Return")
        window.click(120, 356)
        window.click(161, 356)
        window.click(37, 357)
        window.key("ctrl+a")
        xdo("type", "--delay", "55", "24")
        window.key("Return")
        window.click(30, 400)
        window.click(220, 519)
        window.key("ctrl+a")
        xdo("type", "--delay", "55", "45")
        window.key("Return")
        window.key("ctrl+s")
        window.shot("label-styled")
        note, = read(path)["notes"]
        assert note["text"] == "Reading nook\nBright in the morning"
        style = note["style"]
        assert style["font"] == "liberation_serif" and style["size"] == 24
        assert style["bold"] and style["italic"] and style["underline"]
        assert style["align"] == "left" and style["angle"] == 45.
        window.click(362, 263)
        window.drag(630, 550, 40, -61)
        window.key("ctrl+s")
        moved, = read(path)["notes"]
        assert moved["style"] == style and moved["pos"] != note["pos"]
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path)["notes"] == [note]
        window.move(630, 550)
        xdo("click", "--repeat", "2", "--delay", "95", "1")
        time.sleep(.6)
        xdo("type", "--delay", "55", "Desk")
        window.key("Escape")
        window.key("ctrl+s")
        revised, = read(path)["notes"]
        assert revised["text"] == "Desk" and revised["style"] == style
        window.click(585, 490)  # Reselect after Esc cleared the selection.
        window.shot("label-revised")
        window.click(18, 481)
        window.shot("label-transparent")
        window.key("ctrl+s")
        first, = read(path)["notes"]
        assert first["style"]["background"] is None
        window.key("ctrl+k")
        window.key("alt+6")
        xdo("type", "--delay", "45", "Table")
        window.key("Tab")
        window.key("ctrl+a")
        xdo("type", "--delay", "45", "1.25m")
        window.click(160, 484)  # Toggle underline just for the measured label.
        window.shot("label-measured-preview")
        assert read(path)["notes"] == [first]
        window.click(48, 694)
        window.key("ctrl+s")
        original, measured = read(path)["notes"]
        assert original == first
        assert measured["text"] == "Table" and measured["pos"] == [1250, 1500], measured
        assert measured["style"] == {**first["style"], "underline": False}, measured
        xdo("windowsize", window.id, 860, 550)
        time.sleep(.65)
        window.shot("label-compact")


def exercise_insert(root):
    """Complete a measured floor through keyboard events without clicking."""
    path = root / "keyboard.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)

    def replace(text):
        xdo("key", "--delay", "65", "ctrl+a")
        xdo("type", "--delay", "55", text)
        time.sleep(.25)

    with editor("insert", path) as window:
        key = window.key
        key("ctrl+k")
        replace("4.5 m")
        key("Tab")
        replace("320 cm")
        window.shot("insert-room")
        assert not read(path)["walls"]
        key("Return")
        key("ctrl+s")
        floor = read(path)
        assert len(floor["walls"]) == 4 and len(floor["rooms"]) == 1, floor
        room, = floor["rooms"]
        assert max(p[0] for p in room["points"]) == 4560, room
        assert max(p[1] for p in room["points"]) == 3260, room

        key("ctrl+k")
        replace("Stool")
        key("Tab")
        replace("1200")
        key("Tab")
        replace("60 in")
        key("Tab")
        replace("90")
        window.shot("insert-stool")
        key("Return")
        key("ctrl+s")
        furnished = read(path)
        item, = furnished["items"]
        assert item["kind"] == "stool" and item["angle"] == 90, item
        assert item["pos"] == [1200,1524], item
        key("ctrl+z")
        key("ctrl+s")
        assert read(path) == floor
        key("ctrl+y")
        key("ctrl+s")
        assert read(path) == furnished

        key("ctrl+k")
        key("alt+4")
        replace(str(floor["walls"][0]["id"]))
        key("Tab")
        replace("50")
        key("Return")
        window.shot("insert-invalid")
        key("Escape")
        key("ctrl+s")
        assert read(path) == furnished

        key("ctrl+k")
        key("alt+4")
        key("Return")
        key("ctrl+s")
        door, = read(path)["walls"][0]["openings"]
        assert door["kind"] == "door" and door["width"] == 900
        key("F7")
        replace("5 ft")
        key("Return")
        key("ctrl+s")
        door, = read(path)["walls"][0]["openings"]
        assert door["offset"] == 1524, door
        key("ctrl+k")
        # Deliver both ends of a quick chord within one paint interval.
        xdo("key", "--delay", "1", "alt+5")
        time.sleep(.65)
        replace(str(floor["walls"][0]["id"]))
        for field in ("1524", "900", "250", "2200"):
            key("Tab")
            replace(field)
        window.shot("insert-fanlight")
        key("Return")
        key("ctrl+s")
        old, fan = read(path)["walls"][0]["openings"]
        assert old == door and fan["kind"] == "window" and fan["sill"] == 2200
        assert fan["width"] == door["width"] and fan["offset"] == 1524 and fan["height"] == 250
        before_cut = read(path)
        key("ctrl+k")
        key("alt+9")
        replace(str(room["id"]))
        window.shot("insert-cutout")
        key("Return")
        key("ctrl+s")
        opened = read(path)
        hole, = opened["rooms"][0]["voids"]
        assert hole == [[1747.5, 1260], [2872.5, 1260], [2872.5, 2060], [1747.5, 2060]], hole
        key("ctrl+z")
        key("ctrl+s")
        assert read(path) == before_cut
        key("ctrl+y")
        key("ctrl+s")
        assert read(path) == opened
        key("ctrl+k")
        key("alt+6")
        replace("Entrance")
        key("Return")
        key("ctrl+k")
        key("alt+7")
        key("Return")
        key("ctrl+s")
        notes = read(path)["notes"]
        assert len(notes)==2 and notes[0]["text"] == "Entrance" and notes[1]["end"] == [4000,0], notes
        sp.run([binary, "check", path], check=True)


def exercise_measured(root):
    """Build the acceptance floor from an empty file with the real Room tools."""
    path = root / "measured.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)

    def verify(dx):
        level = read(path)
        assert len(level["walls"]) == 7
        wall, = [wall for wall in level["walls"] if wall["openings"]]
        assert wall["a"][0] == wall["b"][0] == 4120 + dx
        opening, = wall["openings"]
        assert opening["kind"] == "door" and opening["width"] == 900
        assert opening["offset"] == 1560
        areas = []
        for room in level["rooms"]:
            points = room["points"]
            areas.append(abs(sum(x*v-y*u for (x,y),(u,v) in zip(points, points[1:]+points[:1]))) / 2e6)
        assert sorted(areas) == [9-dx*.003,12+dx*.003], areas
        return wall["id"], opening["id"]

    with editor("measured", path) as window:
        window.click(257, 77)
        window.shot("room-options")
        window.key("Return")
        window.shot("room-first")
        window.click(257, 77)
        window.shot("room-neighbour")
        window.key("Return")
        window.click(402, 77)
        window.click(581, 506)
        window.key("ctrl+s")
        window.shot("room-door")
        ids = verify(0)
        window.drag(581, 441, 16, 0)
        window.key("ctrl+s")
        assert verify(250) == ids
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert verify(0) == ids
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert verify(250) == ids
    with editor("measured-reopen", path) as window:
        window.shot("room-reopened")
        window.key("ctrl+s")
        assert verify(250) == ids


def exercise_openings(root):
    path = prototype(root, "doors")
    def current():
        door, = [o for w in read(path)["walls"] for o in w["openings"]]
        return door
    with editor("doors", path) as window:
        window.click(581, 506)
        before = window.shot("door-before")
        window.click(130, 467)
        window.click(95, 540)
        window.click(20, 533)
        window.click(20, 566)
        window.key("ctrl+s")
        opened = window.shot("door-glazed")
        door = current()
        assert door["flip"] and door["joinery"]["glazed"] and door["joinery"]["style"] == "double", door
        delta = ImageChops.difference(before, opened)
        for rect in [(478,427,692,588), (1060,380,1280,655)]:
            assert sum(ImageStat.Stat(delta.crop(rect)).mean) > .3, rect
        window.drag(161, 500, -116, 0)
        window.key("ctrl+s")
        window.shot("door-closed")
        assert current()["joinery"]["open"] == 0, current()
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert current() == door
        window.key("ctrl+y")
        window.key("ctrl+s")
        closed = current()
        assert closed["joinery"]["open"] == 0
    with editor("doors-reopen", path) as window:
        window.shot("door-reopened")
        assert closed == current()


def exercise_architecture(root):
    path = prototype(root, "architecture")
    def by_id(level, wall):
        return next(w for w in level["walls"] if w["id"] == wall)
    with editor("architecture", path) as window:
        window.click(492, 77)
        window.click(1096, 395)
        window.key("ctrl+s")
        window.shot("architecture-window")
        first = read(path)
        fixture, = by_id(first, 2)["openings"]
        assert fixture["kind"] == "window" and fixture["offset"] == 2060, fixture
        window.drag(1096, 395, 30, 12)
        window.key("ctrl+s")
        shifted = read(path)
        moved, = by_id(shifted, 2)["openings"]
        assert 400 <= moved["offset"] - fixture["offset"] <= 700
        assert {**fixture,"offset":moved["offset"]} == moved
        window.click(1145, 552)
        window.drag(1145, 552, 26, 9)
        window.key("ctrl+s")
        window.shot("architecture-moved")
        edited = read(path)
        wall = by_id(edited, 8)
        prior = by_id(first, 8)
        for key in ["a","b"]:
            assert wall[key][1] == prior[key][1] and wall[key][0] > prior[key][0], wall
        assert wall["openings"] == prior["openings"]
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == shifted
        before = window.shot("architecture-restored")
        window.drag(1001, 200, 80, 35)
        after = window.shot("architecture-orbit")
        frame = (860,270,1440,800)
        assert sum(ImageStat.Stat(ImageChops.difference(before, after).crop(frame)).mean) > 5
        window.key("ctrl+s")
        assert read(path) == shifted


def exercise_fittings(root):
    path = prototype(root, "fittings")
    library = root / "joinery.sh3f"
    with zipfile.ZipFile(library, "w") as archive:
        archive.writestr("PluginFurnitureCatalog.properties", """name#1=Oak door
model#1=/door.obj
width#1=100
depth#1=20
height#1=210
price#1=198.50
doorOrWindow#1=true
doorOrWindowWallThickness#1=10
doorOrWindowWallDistance#1=5
doorOrWindowSashXAxis#1=5
doorOrWindowSashYAxis#1=10
doorOrWindowSashWidth#1=90
doorOrWindowSashStartAngle#1=0
doorOrWindowSashEndAngle#1=-90
""")
        archive.writestr("door.obj","""v 0 0 0
v 5 0 0
v 5 200 0
v 95 200 0
v 95 0 0
v 100 0 0
v 100 210 0
v 0 210 0
v 0 0 20
v 5 0 20
v 5 0 10
v 95 0 10
v 95 200 10
v 5 200 10
g frame
f 1 2 3 4 5 6 7 8
f 1 9 10 2
g sweethome3d_opening_on_hinge_1
usemtl brown
f 11 12 13 14""")
    def current():
        floor = read(path)
        assert not floor["items"]
        return [o for w in floor["walls"] if w["id"] == 2 for o in w["openings"]]
    with editor("fittings", path) as window:
        window.click(207, 179)
        window.click(263, 295)
        window.click(642, 594)
        xdo("type", "--delay", "20", str(library))
        window.key("Return")
        window.shot("fittings-library")
        window.drag(60, 308, 1036, 87)
        window.shot("fittings-placed")
        window.key("ctrl+s")
        door, = current()
        assert door["source"]["name"] == "Oak door"
        assert door["joinery"]["original"] and door["joinery"]["open"] == 0
        assert door["joinery"]["price"] == 198.5
        window.drag(80, 500, 140, 0)
        window.key("ctrl+s")
        raised, = current()
        assert raised["joinery"]["open"] == 100, raised
        window.click(20, 533)
        window.key("ctrl+s")
        mirrored, = current()
        assert mirrored["joinery"]["right"] and mirrored["source"] == door["source"]
        window.shot("fittings-mirrored")
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert current() == [raised]
        window.key("ctrl+y")
        window.key("ctrl+s")
    with editor("fittings-reopen", path) as window:
        assert current() == [mirrored]
        window.shot("fittings-reopened")


def exercise_clipboard(root):
    path = prototype(root, "clipboard")
    initial = read(path)
    def save():
        window.key("ctrl+s")
        return read(path)

    with editor("clipboard", path) as window:
        window.click(581, 506)
        window.key("ctrl+c")
        window.click(435, 405)
        window.key("ctrl+v")
        window.shot("clipboard-door")
        door, = save()["walls"][0]["openings"]
        assert door["kind"] == "door" and door["width"] == 900 and door["id"] != 9, door
        window.key("ctrl+x")
        assert save() == initial
        window.key("ctrl+v")
        assert sum(len(w["openings"]) for w in save()["walls"]) == 2
        window.key("ctrl+z")
        window.click(455, 521)
        window.key("ctrl+d")
        window.shot("clipboard-room")
        block = save()
        assert len(block["rooms"]) == 3 and len(block["walls"]) == 11, block["rooms"]
        twin, = [r for r in block["rooms"] if r["id"] > 11]
        assert twin["name"] == "Living room" and len(twin["boundary"]) == 4, twin
        assert sum(len(w["openings"]) for w in block["walls"]) == 2
        window.key("Right")
        shifted = save()
        for w, v in zip(block["walls"], shifted["walls"]):
            if w["id"] in twin["boundary"]:
                assert v["a"] == [w["a"][0] + 10, w["a"][1]], v
                assert v["b"] == [w["b"][0] + 10, w["b"][1]], v
                assert v["openings"] == w["openings"]
            else:
                assert v == w
        window.key("r")
        window.shot("clipboard-turned")
        turned = save()
        assert len(turned["rooms"]) == 3 and turned != shifted
        window.key("ctrl+z")
        assert save() == shifted
        window.key("ctrl+y")
        assert save() == turned
        window.key("Delete")
        assert save() == initial
        window.key("ctrl+z")
        assert save() == turned
    with editor("clipboard-reopen", path) as window:
        window.shot("clipboard-reopened")
        assert read(path) == turned


def exercise_editing(root):
    path = prototype(root, "editing")
    with editor("editing", path) as window:
        window.shot("before")
        window.drag(581, 442, 16, 0)
        window.shot("dragged")
        window.key("ctrl+s")
        verify_project(path, 250)
        window.key("ctrl+z")
        window.key("ctrl+s")
        verify_project(path, 0)
        window.key("ctrl+y")
        window.key("ctrl+s")
        verify_project(path, 250)
        window.shot("redone")
    with editor("reopen", path) as window:
        window.shot("reopened")
        window.drag(64, 305, 366, 207)
        window.shot("placed")
        window.key("ctrl+s")
        sofa, = read(path)["items"]
        assert sofa["kind"] == "sofa", sofa
        window.key("ctrl+d")
        window.key("ctrl+s")
        assert len(read(path)["items"]) == 2
        window.key("Delete")
        window.key("ctrl+s")
        assert len(read(path)["items"]) == 1
        verify_project(path, 250)


def exercise_history(root):
    """Preview an older revision without writing. Restore, undo, reopen and inspect a saved copy."""
    path = prototype(root, "history")
    initial = read(path)
    with editor("history", path) as window:
        window.drag(64, 305, 366, 207)
        window.key("ctrl+s")
        one = read(path)
        assert len(one["items"]) == 1
        window.key("ctrl+d")
        window.key("ctrl+s")
        two = read(path)
        assert len(two["items"]) == 2
        window.key("ctrl+h")
        saved = window.shot("current-history")
        window.click(125, 399)
        older = window.shot("prior-edit")
        assert read(path) == two
        delta = ImageChops.difference(saved, older)
        assert sum(ImageStat.Stat(delta.crop((355, 310, 750, 655))).mean) > .5
        window.click(52, 194)
        assert read(path) == two
        window.key("ctrl+s")
        assert read(path) == one
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == two
    with editor("past-saves", path) as window:
        for cancel in (True, False):
            window.key("ctrl+h")
            window.click(164, 327)
            window.shot("past-saves")
            window.click(131, 435)
            time.sleep(.6)
            window.shot("prior-save")
            assert read(path) == two
            if cancel:
                window.key("Escape")
                window.key("ctrl+s")
                assert read(path) == two
            else:
                window.click(42, 193)
                assert read(path) == two
                window.key("ctrl+s")
                assert read(path) == initial
                window.key("ctrl+z")
                window.key("ctrl+s")
                assert read(path) == two
        bad = Path(str(path) + ".history") / "truncated.oh3d"
        bad.write_bytes(path.read_bytes()[:45])
        window.key("ctrl+h")
        window.click(163, 327)
        window.click(125, 363)
        time.sleep(.45)
        window.shot("corrupt-save")
        window.click(38, 193)
        window.key("Escape")
        window.key("ctrl+s")
        assert read(path) == two


def exercise_example():
    with editor("example") as window:
        image = window.shot("example")
        assert image.size == (1440, 900), image.size
        # Both views and the catalogue must contain rendered geometry. This
        # catches empty targets, missing fonts, lost textures and blank frames.
        for left, top, right, bottom in [(8,280,245,700), (300,260,790,746), (860,250,1410,760)]:
            colors = [image.getpixel((x,y)) for x in range(left,right,3) for y in range(top,bottom,3)]
            assert len(set(colors)) > 130, (left,len(set(colors)))
            assert sum(max(color)-min(color)>25 for color in colors) > .05*len(colors), left
        assert max(image.getpixel((400,15))) < 100
        assert min(image.getpixel((400,94))) > 210
        window.key("ctrl+p")
        window.shot("print")
        window.key("Escape")
        xdo("windowsize", window.id, 980, 650)
        time.sleep(1)
        window.shot("compact")


def exercise_migration(root):
    """Review a missing SH3D model and save its editable, dimensioned copy."""
    source = root / "original.sh3d"
    with zipfile.ZipFile(source, "w") as archive:
        archive.writestr("Home.xml", """<home name="Converted house">
    <wall xStart="0" yStart="0" xEnd="400" yEnd="0"/>
    <wall xStart="400" yStart="0" xEnd="400" yEnd="300"/>
    <wall xStart="400" yStart="300" xEnd="0" yEnd="300"/>
    <wall xStart="0" yStart="300" xEnd="0" yEnd="0"/>
    <doorOrWindow name="Door" x="200" y="0" width="90" height="210" depth="12"/>
    <pieceOfFurniture name="Reading chair" x="300" y="150" width="79" depth="68" height="85" model="missing.obj"/>
</home>""")
    original = source.read_bytes()
    with editor("migration", source) as window:
        report = window.shot("migration-report")
        window.key("Escape")
        plan = window.shot("migration-plan")
        region = (515, 360, 925, 535)
        diff = ImageChops.difference(report.crop(region), plan.crop(region))
        assert sum(ImageStat.Stat(diff).mean) > 25
        window.key("ctrl+n")
        guard = window.shot("migration-guard")
        area = (570, 405, 854, 498)
        assert sum(ImageStat.Stat(ImageChops.difference(
            guard.crop(area), plan.crop(area))).mean) > 25
        window.key("Escape")
        resumed = window.shot("migration-resume")
        assert sum(ImageStat.Stat(ImageChops.difference(
            resumed.crop(area), plan.crop(area))).mean) < 3
        window.key("ctrl+s")
        window.shot("migration-save")
        window.click(565, 648)
        path = root / "Converted house.oh3d"
        assert path.exists()
        level = read(path)
        assert len(level["walls"]) == 4 and len(level["rooms"]) == 1
        assert level["walls"][0]["openings"][0]["width"] == 900
        piece, = level["items"]
        assert piece["name"] == "Reading chair"
        assert (piece["width"], piece["depth"], piece["height"]) == (790, 680, 850)
        assert source.read_bytes() == original
        sp.run([binary, "check", path], stdout=sp.DEVNULL, check=True)


def submit_chat(window, query):
    window.click(135, 780)
    for n, line in enumerate(query.splitlines()):
        if n:
            window.key("shift+Return")
        xdo("type", "--delay", "22", line)
    time.sleep(0.25)
    window.key("Return")


def chat_preview(image):
    return (
        sum(
            image.getpixel((x, y))[2] > image.getpixel((x, y))[0] + 90
            for y in range(146, 177, 3)
            for x in range(12, 80, 3)
        )
        > 95
    )


def exercise_chat(root):
    """Ask, stage, refine, compare, discard, approve, undo, stop and start again."""
    path = root / "chat.oh3d"
    sp.run([binary, "example", path], check=True)
    before = read(path)
    original = path.read_bytes()
    with Provider() as provider, provider.configured(), editor("chat", path) as window:
        window.click(1171, 26)
        # On software Vulkan the checkbox background can precede the
        # label and its input region by several frames.
        def ink(im, left, right):
            return sum(im.getpixel((x, y))[0] < 145 for x in range(left, right)
                       for y in range(835, 849))

        window.wait_for("chat-welcome", lambda im: ink(im, 30, 88) > 60)
        assert not provider.requests and not provider.listed
        assert not list(root.glob("home3d-*/live.sock"))
        window.click(19, 842)  # Read only
        window.wait_for("chat-locked", lambda im: ink(im, 12, 26) > 8)
        submit_chat(window, "advice")
        window.shot("chat-advice")
        assert {t["function"]["name"] for t in provider.requests[-1]["tools"]} == READ
        window.click(19, 842)
        submit_chat(window, "move\nsofa")
        window.wait_for("chat-preview", chat_preview)
        assert provider.requests[-1]["messages"][3]["content"] == "move\nsofa"
        assert path.read_bytes() == original
        window.click(216, 162)
        window.wait_for("chat-original", lambda image: not chat_preview(image))
        window.click(220, 162)
        window.wait_for("chat-restored-preview", chat_preview)
        submit_chat(window, "bad edit")
        assert chat_preview(window.shot("chat-rejected-revision"))
        assert provider.requests[-1]["messages"][-1]["role"] == "tool"
        submit_chat(window, "paint it")
        time.sleep(0.3)
        window.wait_for("chat-revised", chat_preview)
        assert len(provider.requests[-1]["messages"]) >= 10
        assert path.read_bytes() == original
        window.click(344, 125)
        window.shot("chat-details")
        window.click(349, 125)
        window.click(114, 160)
        window.key("ctrl+s")
        assert read(path) == before
        submit_chat(window, "Move the sofa 10 cm east.")
        window.wait_for("chat-approve-first", chat_preview)
        submit_chat(window, "Keep that move and make it teal.")
        time.sleep(0.3)
        window.wait_for("chat-approve-both", chat_preview)
        assert read(path) == before
        window.click(44, 160)
        window.key("ctrl+s")
        after = read(path)
        (edited,) = [(a, b) for a, b in zip(before["items"], after["items"]) if a != b]
        a, b = edited
        assert a["id"] == 23 and b["pos"][0] == a["pos"][0] + 100 and b["surface"]["color"] == [60, 110, 120]
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == before
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(path) == after
        submit_chat(window, "check outcome")
        assert "approved" in provider.requests[-1]["messages"][-2]["content"]
        window.click(339, 213)
        submit_chat(window, "fresh")
        assert len(provider.requests[-1]["messages"]) == 2
        submit_chat(window, "slow")
        window.shot("chat-streaming")
        window.click(348, 842)
        provider.unblock.set()
        time.sleep(0.5)
        window.shot("chat-stopped")
        submit_chat(window, "fresh again")
        assert len(provider.requests[-1]["messages"]) == 4
        assert all(m.get("content") != "slow" for m in provider.requests[-1]["messages"])
        assert not list(root.glob("home3d-*/live.sock"))
        assert read(path) == after
    assert not list(root.rglob("*.gguf"))


def exercise_chat_web(root):
    """Open citations, restore history, approve a researched edit, undo and stop a search."""
    from chat_fixture import SOURCE
    from unittest.mock import patch

    path = root / "research.oh3d"
    sp.run([binary, "example", path], check=True)
    original = path.read_bytes()
    opened = root / "citation"
    browser = root / "xdg-open"
    browser.write_text("#!/bin/sh\nprintf '%s\\n' \"$1\" >> \"$XDG_RUNTIME_DIR/citation\"\n")
    browser.chmod(0o700)

    def web_search(window):
        window.move(336, 741)
        time.sleep(.25)
        window.click(336, 741)

    with Provider() as provider, provider.configured(), patch.dict(os.environ, PATH=str(root)+os.pathsep+os.environ["PATH"]):
        with editor("research", path) as window:
            window.click(1171, 26)
            window.wait_for("web-ready", lambda im: im.getpixel((19, 842))[0] < 245)
            window.move(19, 842)
            time.sleep(.25)
            window.click(19, 842)   # Read only
            web_search(window)
            window.shot("web-enabled")
            assert not provider.requests
            submit_chat(window, "look up sofa clearance")
            time.sleep(.8)
            window.shot("web-sources")
            assert len(provider.requests) == 3, (provider.errors, len(provider.requests))
            assert {t["function"]["name"] for t in provider.requests[-1]["tools"]} == READ | {"web_search", "inspect_product_image"}
            assert not opened.exists()
            window.click(319, 402)  # Inline marker
            window.click(83, 452)   # Source title
            assert opened.read_text().splitlines() == [SOURCE, SOURCE]
            if shutil.which("xclip"):
                clipboard = ["xclip", "-selection", "clipboard", "-o"]
                window.click(178, 480)  # Copy answer
                answer = sp.check_output(clipboard, text=True, timeout=5)
                assert SOURCE in answer and "unsourced.example" not in answer
                window.click(38, 210)
                window.click(50, 337)   # Copy chat
                transcript = sp.check_output(clipboard, text=True, timeout=5)
                assert "look up sofa clearance" in transcript and answer in transcript
            assert path.read_bytes() == original
        (record,) = (root / "state").rglob("*.jsonl")
        assert SOURCE.encode() in record.read_bytes() and b"unsourced.example" not in record.read_bytes()
        with editor("research-reopen", path) as window:
            window.click(1171, 26)
            time.sleep(.9)
            window.shot("web-reopened")
            assert len(provider.requests) == 3
            window.click(83, 452)
            assert opened.read_text().splitlines() == [SOURCE, SOURCE, SOURCE]
            submit_chat(window, "what was the source")
            assert len(provider.requests) == 4
            assert {t["function"]["name"] for t in provider.requests[-1]["tools"]} == READ
            window.click(19, 842)
            web_search(window)
            submit_chat(window, "research and move sofa")
            window.wait_for("web-preview", chat_preview)
            assert path.read_bytes() == original
            window.click(42, 159)
            window.key("ctrl+s")
            assert next(i for i in read(path)["items"] if i["id"] == 23)["pos"] == [755, 1850]
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert next(i for i in read(path)["items"] if i["id"] == 23)["pos"] == [655, 1850]
            # A researched floor, four room faces and a refitted basin must
            # apply together and disappear together on one Undo.
            before = read(path)
            submit_chat(window, "research and fit products")
            window.wait_for("products-preview", chat_preview)
            assert read(path) == before
            window.click(42, 159)
            window.key("ctrl+s")
            fitted = read(path)
            rooms = {r["id"]: r for r in fitted["rooms"]}
            assert rooms[20]["surface"]["product"]["name"] == "Light oak"
            assert len(rooms[21]["wall_finishes"]) == 4
            assert next(i for i in fitted["items"] if i["id"] == 48)["name"] == "Ash vanity"
            window.shot("products-applied")
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert read(path) == before
            # Hold the isolated provider request. Stop must cancel it before
            # any result reaches the model or the approved project.
            sent = len(provider.requests)
            submit_chat(window, "wait")
            window.wait_for("web-searching", lambda _: len(provider.requests) == sent + 2)
            assert "web_search_options" in provider.requests[-1]
            window.click(348, 842)
            provider.unblock.set()
            time.sleep(.6)
            assert len(provider.requests) == sent + 2
            window.shot("web-stopped")
            assert "Stopped" in record.read_text()


def exercise_chat_live(root):
    """Keep live stages in both views separate from approval, history and disk."""
    path = root / "blank.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)
    original = path.read_bytes()
    before = read(path)
    plan = (405, 160, 900, 840)
    model = (920, 160, 1435, 830)

    def difference(a, b, bounds):
        return sum(ImageStat.Stat(ImageChops.difference(a.crop(bounds), b.crop(bounds))).mean)

    with Provider() as provider, provider.configured(), editor("chat-live", path) as window:
        window.click(1171, 26)
        empty = window.shot("live-empty")

        def full(image):
            return all(difference(image, empty, box) > 18 for box in (plan, model))

        def blank(image):
            return all(difference(image, empty, box) < 1 for box in (plan, model))

        submit_chat(window, "Create a furnished two-bedroom apartment of 65 square metres.")
        during = window.wait_for("live-building", full)
        time.sleep(0.65)
        window.move(1, 150)
        window.shot("live-furnished")
        assert not chat_preview(during)
        assert provider.requests[-1]["messages"][-1]["role"] == "tool"
        window.key("ctrl+s")
        assert path.read_bytes() == original
        window.key("Escape")
        window.wait_for("live-cancel", blank)
        provider.unblock.set()
        time.sleep(0.3)
        provider.unblock.clear()
        window.click(100, 842)  # Live off
        submit_chat(window, "live")
        assert blank(window.shot("live-off"))
        assert provider.requests[-1]["messages"][-1]["role"] == "tool"
        sent = len(provider.requests)
        window.click(100, 842)  # Opt in while waiting for the same response
        window.wait_for("live-resumed", full)
        window.click(100, 842)
        window.wait_for("live-hidden", blank)
        assert len(provider.requests) == sent
        window.click(348, 842)
        provider.unblock.set()
        time.sleep(0.3)
        window.click(100, 842)
        submit_chat(window, "live failure")
        window.wait_for("live-failure-preview", lambda im: chat_preview(im) and full(im))
        assert path.read_bytes() == original
        window.click(114, 160)
        window.wait_for("live-failure-discarded", blank)
        assert path.read_bytes() == original
        submit_chat(window, "Creer un T3 completement amenage")
        submit_chat(window, "Oui")
        preview = window.wait_for("live-t3", lambda im: chat_preview(im) and full(im))
        assert path.read_bytes() == original
        provider.unblock.clear()
        submit_chat(window, "live revision")
        window.wait_for("live-revision", lambda im: full(im) and difference(im, preview, plan) > 10)
        window.click(348, 842)
        provider.unblock.set()
        window.wait_for("live-prior-preview", lambda im: chat_preview(im) and difference(im, preview, plan) < 1)
        assert path.read_bytes() == original
        window.click(42, 160)
        window.key("ctrl+s")
        level = read(path)
        assert len(level["items"]) == 34 and len(level["rooms"]) == 6
        assert {r["name"] for r in level["rooms"]} >= {"Chambre 1", "Chambre 2", "WC"}
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == before


def exercise_chat_continue(root):
    """Continue reuses a checked prefix without committing or repeating it."""
    path = root / "continued.oh3d"
    sp.run([binary, "example", path], check=True)
    before = read(path)
    with Provider() as provider, provider.configured(), editor("chat-continue", path) as window:
        window.click(1171, 26)
        submit_chat(window, "stall after edit")
        partial = window.wait_for("chat-incomplete", chat_preview)
        assert read(path) == before
        window.click(43, 417)

        def completed(frame):
            # The provider can finish while the old partial preview is still
            # displayed. Wait for the new title as well as an enabled Apply.
            title = (12, 108, 198, 144)
            delta = ImageChops.difference(partial.crop(title), frame.crop(title))
            return (len(provider.requests) == 6 and chat_preview(frame)
                    and sum(ImageStat.Stat(delta).mean) > 8)

        window.wait_for("chat-continued", completed)
        assert provider.requests[-1]["messages"][3]["content"].startswith("Continue the original")
        assert read(path) == before
        window.click(44, 160)
        window.key("ctrl+s")
        after = read(path)
        assert any(r["id"] == 20 and r["name"] == "Den" for r in after["rooms"])
        assert any(i["id"] == 23 and i["name"] == "Seat" for i in after["items"])
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == before


def exercise_attachments(root):
    """Pick, preview, clear, paste and refer to a plan across turns."""
    path = root / "blank.oh3d"
    source = root / "source.oh3d"
    image = root / "private-diagram.png"
    sp.run([binary, "example", path, "--blank"], check=True)
    walls = [
        ([0, 0], [7240, 0], [("window", 5800, 1200)]),
        ([0, 3120], [7240, 3120], [("door", 800, 930)]),
        ([0, 0], [0, 3120], []),
        ([7240, 0], [7240, 3120], []),
        ([4120, 0], [4120, 3120], [("door", 1560, 830)]),
    ]
    commands = root / "walls.json"
    commands.write_text(json.dumps([
        {"op": "add_wall", "a": a, "b": b, "openings": [
            {"kind": kind, "offset": offset, "width": width,
             "swing": {"flip": True, "right": a[1] == b[1]} if kind == "door" else None}
            for kind, offset, width in openings
        ]} for a, b, openings in walls
    ]))
    sp.run([binary, "apply", path, commands, source], check=True)
    sp.run([binary, "export", source, image, "--width", "1100"], check=True)
    original = path.read_bytes()
    before = read(path)

    def attach(window, label):
        window.click(294, 842)
        window.wait_file_field(label)
        xdo("type", "--delay", "18", str(image))
        window.key("Return")

    def attached(frame):
        r, _, b = frame.getpixel((288, 834))
        return b > r + 90

    with Provider() as provider, provider.configured(), editor("chat-image", path) as window:
        window.click(1171, 26)
        attach(window, "chat-image-chooser")
        window.wait_for("chat-image-picked", attached)
        assert not provider.requests and path.read_bytes() == original
        window.key("Return")  # The image-only prompt is shown before sending
        window.wait_for("chat-reference-review", chat_preview)
        assert provider.requests[0]["messages"][1]["content"][0]["text"] == "Build the floor plan or furniture shown in this image."
        assert path.read_bytes() == original
        window.click(120, 160)
        window.click(339, 213)
        sent = len(provider.requests)
        attach(window, "chat-image-new-thread")
        window.wait_for("chat-image-repicked", attached)
        window.click(369, 730)
        assert not attached(window.shot("chat-image-cleared"))
        if shutil.which("xclip"):
            window.click(135, 780)
            with image.open("rb") as src:
                sp.run(["xclip", "-selection", "clipboard", "-t", "image/png", "-i"], stdin=src, check=True)
            window.key("ctrl+v")
        else:
            attach(window, "chat-image-chooser-again")
        window.wait_for("chat-image-reattached", attached)
        assert len(provider.requests) == sent
        submit_chat(window, "use the picture")
        assert len(provider.requests) == sent + 1
        submit_chat(window, "use 7.24 metres")
        window.wait_for("chat-image-built", chat_preview)
        assert path.read_bytes() == original
        # A file dialog inside preview must not let Escape discard it.
        window.click(294, 842)
        window.wait_file_field("chat-image-review-dialog")
        window.key("Escape")
        window.wait_for("chat-image-review-restored", chat_preview)
        window.click(44, 160)
        window.key("ctrl+s")
        level = read(path)
        assert len(level["rooms"]) == 2 and not level.get("blueprint")
        assert sum(len(w["openings"]) for w in level["walls"]) == 3
        assert b"private-diagram" not in path.read_bytes()
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == before


def exercise_chat_sheets(root):
    """Review, apply and undo a coordinated two-image construction draft."""
    path = root / "blank.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)
    original, before = path.read_bytes(), read(path)
    with Provider() as provider, provider.configured(), editor("chat-sheets", path) as window:
        window.click(1171, 26)
        for i, size in enumerate((660, 580)):
            image = root / f"reference-{i}.png"
            shade = (110 + i * 75, 120, 45)
            Image.new("RGB", (size, 450), shade).save(image)
            window.click(294, 842)
            window.wait_file_field(f"sheet-picker-{i}")
            xdo("type", "--delay", "18", str(image))
            window.key("Return")
            window.wait_for(f"sheet-picked-{i}", lambda frame: frame.getpixel((52 + i * 194, 728))[:3] == shade)
        submit_chat(window, "use both sheets")
        window.wait_for("sheets-review", chat_preview)
        assert not provider.errors and len(provider.requests) == 10
        assert path.read_bytes() == original
        window.click(44, 160)
        window.key("ctrl+s")
        level = read(path)
        assert len(level["rooms"]) == 2 and sum(bool(r.get("outdoor")) for r in level["rooms"]) == 1
        assert len(level["items"]) == 4 and len(level["notes"]) == 3
        route, = [n for n in level["notes"] if n.get("connection")]
        x, y = route["pos"]
        assert [[x + dx, y + dy] for dx, dy in route["connection"]["via"]] == [[1600, 2000], [1600, 1500]]
        assert not level.get("blueprint")
        window.shot("sheets-applied")
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == before
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(path) == level
        # The split view can be too narrow for the overlay checkbox.
        window.click(1258, 77)
        window.shot("sheets-plan")
        window.click(1190, 124)
        window.key("ctrl+s")
        architectural = read(path)
        assert architectural.pop("services_hidden", False) is True
        assert architectural == level
        window.shot("sheets-architecture")
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == level


def exercise_chat_storage(root):
    """Continue an image turn after a restart without reading the source file."""
    path = root / "storage.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)
    original = path.read_bytes()
    image = root / "private-reference.png"
    color = (211, 135, 62)
    Image.new("RGB", (1100, 660), color).save(image)
    detail = root / "second-reference.png"
    other_color = (28, 173, 137)
    Image.new("RGB", (880, 528), other_color).save(detail)
    folder = root / "state/open-home3d/chats"

    def contains(frame, x, y):
        return max(abs(a - b) for a, b in zip(color, frame.getpixel((x, y)))) < 6

    with Provider() as provider, provider.configured():
        with editor("chat-record", path) as window:
            window.click(1171, 26)
            window.click(294, 842)
            window.wait_file_field("chat-record-chooser")
            xdo("type", "--delay", "18", str(image))
            window.key("Return")
            window.wait_for("chat-record-picked", lambda frame: contains(frame, 52, 728))
            window.click(52, 728)
            window.wait_for("chat-record-open", lambda frame: contains(frame, 720, 450))
            window.key("Escape")
            assert not contains(window.shot("chat-record-closed"), 720, 450)
            window.click(294, 842)
            window.wait_file_field("chat-detail-chooser")
            xdo("type", "--delay", "18", str(detail))
            window.key("Return")
            def second(frame):
                return max(abs(a - b) for a, b in zip(other_color, frame.getpixel((246, 728)))) < 6
            window.wait_for("chat-record-pair", second)
            window.click(246, 728)
            window.wait_for("chat-detail-open", lambda frame: frame.getpixel((720, 450))[:3] == other_color)
            window.key("Escape")
            assert not provider.requests and not list(folder.rglob("*.jsonl"))
            submit_chat(window, "use the picture")
            window.wait_for("chat-record-sent", lambda frame: contains(frame, 88, 335))
            assert len(provider.requests) == 1
            assert len(provider.requests[0]["messages"][1]["content"]) == 3
        detail.unlink()
        image.unlink()
        (record,) = folder.rglob("*.jsonl")
        assert not record.stat().st_mode & 0o077
        assert KEY.encode() not in record.read_bytes() and image.name.encode() not in record.read_bytes()
        assert detail.name.encode() not in record.read_bytes()
        assert b"What is the width" in record.read_bytes()
        with editor("chat-reopen", path) as window:
            window.click(1171, 26)
            window.wait_for("chat-record-reopened", lambda frame: contains(frame, 88, 335))
            window.click(88, 335)
            window.wait_for("chat-record-zoom", lambda frame: contains(frame, 720, 450))
            assert len(provider.requests) == 1
            window.click(46, 459)
            assert not contains(window.shot("chat-record-back"), 720, 450)
            submit_chat(window, "use 7.24 metres")
            window.wait_for("chat-record-preview", chat_preview)
            assert provider.requests[0]["messages"][1] == provider.requests[-1]["messages"][1]
            assert path.read_bytes() == original
            window.move(110, 306)
            xdo("click", "--repeat", "7", "--delay", "45", "4")
            time.sleep(.65)
            frame = window.shot("chat-record-before-review-open")
            y = next(y for y in range(195, 412) if contains(frame, 88, y))
            window.click(88, y + 6)
            window.wait_for("chat-record-in-review", lambda frame: contains(frame, 720, 450))
            window.key("Escape")
            window.wait_for("chat-record-still-pending", chat_preview)
        with editor("chat-interrupted", path) as window:
            window.click(1171, 26)
            # The restored log scrolls to the last answer. Check the visible
            # pair without assuming a fixed vertical offset for the thumbnails.
            def restored(frame):
                return any(contains(frame, 88, y) and frame.getpixel((246, y))[:3] == other_color
                           for y in range(244, 390, 8))
            frame = window.wait_for("chat-record-interrupted", restored)
            assert not chat_preview(frame)
            assert path.read_bytes() == original
            window.click(38, 210)
            window.shot("chat-record-chats")
            window.click(56, 371)
            assert not record.exists()
            assert path.read_bytes() == original


def exercise_chat_retry(root):
    """Retry a failed local write, migrate on first save, fork on Save as."""
    folder = root / "state/open-home3d/chats"
    first = root / "chat-home.oh3d"
    copy = root / "chat-copy.oh3d"
    with Provider() as provider, provider.configured(), editor("chat-retry") as window:
        window.click(1171, 26)
        folder.parent.mkdir(parents=True, exist_ok=True)
        assert not folder.exists()
        # A regular file temporarily prevents creation of the history directory.
        folder.write_text("temporarily unavailable")
        submit_chat(window, "advice")
        time.sleep(.65)
        window.shot("retry-failed")
        assert len(provider.requests) == 2
        folder.unlink()
        window.click(30, 264)
        window.shot("retry-available")
        record, = folder.rglob("*.jsonl")
        assert record.parent.name == "unsaved" and b"largest room" in record.read_bytes()
        window.key("ctrl+shift+s")
        choose_path(window, first, "first-save")
        path, = folder.rglob("*.jsonl")
        assert first.exists() and not record.exists() and path.parent.name != "unsaved"
        assert b"largest room" in path.read_bytes()
        window.key("ctrl+shift+s")
        choose_path(window, copy, "second-save")
        assert copy.exists() and path.exists()
        files = list(folder.rglob("*.jsonl"))
        assert len(files) == 2 and all(b"largest room" in r.read_bytes() for r in files)
        assert len(provider.requests) == 2


def exercise_finish_chat(root):
    """Review a sampled finish, apply the entire schedule, save and undo once."""
    path = root / "finishes.oh3d"
    sp.run([binary, "example", path], check=True)
    original, starting = path.read_bytes(), read(path)
    photo = root / "private-diagram.png"
    color = (183, 142, 113)
    Image.new("RGB", (240, 180), color).save(photo)
    with Provider() as provider, provider.configured(), editor("finish-chat", path) as window:
        window.click(1171, 26)
        window.click(294, 842)
        window.wait_file_field("finish-image")
        xdo("type", "--delay", "18", str(photo))
        window.key("Return")
        submit_chat(window, "finish from attachment")
        window.wait_for("finish-preview", chat_preview)

        # Apply can appear before the preview scrolls to the three 48 px
        # swatches. Check their column below the attachment and vanity image.
        def samples_visible(frame):
            return sum(max(abs(a - b) for a, b in zip(frame.getpixel((44, y)), color)) < 4
                       for y in range(400, 717, 2)) > 55

        def save_change(label, previous):
            window.key("ctrl+s")
            window.wait_for(label, lambda _: path.read_bytes() != previous)
            return read(path)

        window.wait_for("finish-card", samples_visible)
        assert path.read_bytes() == original and len(provider.requests) == 4
        window.click(341, 124)
        window.wait_for("finish-details", lambda frame: not samples_visible(frame))
        window.click(344, 124)
        window.wait_for("finish-chat-restored", samples_visible)
        window.click(42, 159)
        window.wait_for("finish-applied", lambda frame: not chat_preview(frame))
        saved = save_change("finish-saved", original)
        rooms = {r["id"]: r for r in saved["rooms"]}
        item = next(i for i in saved["items"] if i["id"] == 48)
        assert rooms[20]["surface"]["texture"] == rooms[21]["surface"]["texture"]
        for surface in (rooms[20]["surface"], rooms[21]["wall_finishes"]["10"], item["surface"]):
            assert surface["product"]["sample"] == {"rgb": list(color)}
        applied = path.read_bytes()
        window.key("Escape")
        window.key("ctrl+z")
        assert save_change("finish-undone", applied) == starting
        assert len(provider.requests) == 4


def exercise_furniture_chat(root):
    """Review, turn, revise and approve an assembly with a sampled finish."""
    path = root / "furniture.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)
    original = path.read_bytes()
    photo = root / "private-diagram.png"
    Image.new("RGB", (240, 180), (215, 184, 141)).save(photo)
    with Provider() as provider, provider.configured(), editor("furniture-chat", path) as window:
        window.click(1171, 26)
        window.click(294, 842)
        window.wait_file_field("furniture-image")
        xdo("type", "--delay", "18", str(photo))
        window.key("Return")
        submit_chat(window, "build a chest")
        window.wait_for("furniture-ready", chat_preview)
        time.sleep(0.5)
        window.shot("furniture-closed")
        assert path.read_bytes() == original
        submit_chat(window, "open the bottom drawer")
        window.wait_for("furniture-revised", chat_preview)
        time.sleep(0.5)
        window.shot("furniture-open")
        assert len(provider.requests) == 6 and path.read_bytes() == original
        window.click(341, 124)
        before = window.shot("furniture-details")
        window.drag(175, 296, 78, -8)
        after = window.shot("furniture-orbit")
        assert ImageChops.difference(before, after).crop((10, 200, 360, 390)).getbbox()
        assert len(provider.requests) == 6
        window.click(344, 124)
        window.click(42, 159)
        window.key("ctrl+s")
        with zipfile.ZipFile(path) as archive:
            p = json.loads(archive.read("project.json"))
            item, = p["levels"][0]["items"]
            preset, = p["custom"]
            assert item["model"] == preset["model"] and len(p["assets"]) == 2
            assert [item[k] for k in ("width", "depth", "height")] == [300, 450, 800]
        window.key("ctrl+z")
        window.key("ctrl+s")
        with zipfile.ZipFile(path) as archive:
            p = json.loads(archive.read("project.json"))
            assert not p["levels"][0]["items"] and not p["assets"] and not p["custom"]


def exercise_furniture_set(root):
    """Review two text-built pieces, then discard the entire set."""
    path = root / "set.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)
    original = path.read_bytes()

    def coloured(image, channel):
        pixels = (image.getpixel((x, y)) for y in range(259, 464, 3) for x in range(15, 362, 3))
        return sum(p[channel] > p[2 - channel] + 45 for p in pixels) > 250

    with Provider() as provider, provider.configured(), editor("furniture-set", path) as window:
        window.click(1171, 26)
        submit_chat(window, "build two pieces")
        window.wait_for("set-ready", chat_preview)
        window.click(341, 124)
        window.wait_for("set-second", lambda view: coloured(view, 2))
        window.click(185, 218)
        window.shot("set-picker")
        window.click(92, 250)
        window.wait_for("set-first", lambda view: coloured(view, 0))
        assert len(provider.requests) == 2
        window.click(120, 159)
        assert path.read_bytes() == original


def exercise_provider(root):
    """Set up a previously unknown server, discover a model and store only its settings."""
    path = root / "setup.oh3d"
    sp.run([binary, "example", path], check=True)
    original = path.read_bytes()
    config = root / "config" / "open-home3d" / "providers.json"
    with Provider() as provider, editor("provider", path) as window:
        window.click(1171, 26)
        window.shot("provider-first")
        window.click(111, 210)
        window.shot("provider-ollama")
        window.click(185, 210)
        window.shot("provider-custom")
        window.click(103, 316)
        xdo("type", "--delay", "28", provider.base)
        # Allow the editor to consume the final key before changing focus.
        time.sleep(0.25)
        window.click(79, 386)
        xdo("type", "--delay", "27", KEY)
        time.sleep(0.25)
        window.shot("provider-masked")
        assert not provider.requests and not provider.listed
        window.click(341, 481)
        time.sleep(0.6)
        window.shot("provider-models")
        assert provider.listed == 1
        window.click(94, 510)
        window.shot("provider-selected")
        window.click(53, 829)
        time.sleep(0.6)
        window.shot("provider-ready")
        assert config.is_file() and config.stat().st_mode & 0o077 == 0
        data = json.loads(config.read_text())
        profile = data["profiles"][data["active"]]
        assert profile["model"] == MODEL and profile["auth"] == "session"
        assert KEY not in config.read_text()
        submit_chat(window, "read")
        assert provider.requests and provider.requests[-1]["messages"][-1]["role"] == "tool"
        assert path.read_bytes() == original
        window.shot("provider-chat")
    with editor("provider-restart", path) as window:
        window.click(1171, 26)
        window.shot("provider-reconnect")
        assert KEY not in config.read_text()
    assert all(KEY.encode() not in p.read_bytes() for p in (root / "config").rglob("*") if p.is_file())


def exercise_profiles(root):
    """Two servers with the same model ID cannot share keys, history or editor access."""
    path = root / "profiles.oh3d"
    sp.run([binary, "example", path], check=True)
    original = path.read_bytes()
    config = root / "config" / "open-home3d" / "providers.json"
    config.parent.mkdir(parents=True)
    with Provider() as first, Provider(key=None) as second, first.configured():
        profiles = [
            {"name": "Studio", "base_url": first.base, "model": MODEL, "auth": "environment"},
            {"name": "Workshop", "base_url": second.base, "model": MODEL, "tools": False},
        ]
        config.write_text(json.dumps({"active": 0, "profiles": profiles}))
        with editor("profiles", path) as window:
            window.click(1171, 26)
            submit_chat(window, "advice")
            assert first.requests and not second.requests
            window.click(146, 167)
            window.click(141, 250)
            window.shot("profiles-chat-only")
            assert json.loads(config.read_text())["active"] == 1
            submit_chat(window, "fresh")
            single, = second.requests
            assert len(single["messages"]) == 2 and "tools" not in single
            assert "advice" not in [m.get("content") for m in single["messages"]]
            window.click(146, 167)
            window.click(141, 214)
            window.shot("profiles-restored")
            assert json.loads(config.read_text())["active"] == 0
            submit_chat(window, "back")
            restored = first.requests[-1]["messages"]
            assert len(restored) == 4 and restored[1]["content"] == "advice"
            assert restored[-1]["content"] == "back" and len(second.requests) == 1
            assert KEY not in config.read_text() and path.read_bytes() == original

        # A desktop launcher may not inherit the original shell's API key.
        # Let the user reconnect without changing their URL or model.
        clear_provider()
        count = len(first.requests)
        with editor("profiles-restart", path) as window:
            window.click(1171, 26)
            window.shot("profiles-missing-environment")
            assert json.loads(config.read_text())["profiles"][0]["auth"] == "environment"
            assert len(first.requests) == count
            window.click(79, 386)
            xdo("type", "--delay", "40", KEY)
            time.sleep(.3)
            window.shot("profiles-reentered")
            window.click(53, 829)
            window.wait_for("profiles-reconnected", lambda _: (
                json.loads(config.read_text())["profiles"][0]["auth"] == "session"
            ))
            submit_chat(window, "fresh")
            window.wait_for("profiles-after-restart", lambda _: len(first.requests) > count)
            assert len(first.requests) == count + 1 and len(first.requests[-1]["messages"]) == 2
            assert KEY not in config.read_text() and path.read_bytes() == original


def exercise_commands(root):
    """Review pasted commands without configuring a provider or starting MCP."""
    path = root / "commands.oh3d"
    sp.run([binary, "example", path], check=True)
    before = read(path)
    original = path.read_bytes()
    with editor("commands", path) as window:
        for apply in (False, True):
            window.click(258, 26)
            window.move(340, 689)  # Edit > Design plugins
            time.sleep(.8)
            window.move(486, 689)
            time.sleep(.3)
            window.click(560, 532)  # Review JSON commands
            window.click(124, 328)
            if not apply:
                xdo("type", "--delay", "25", "[]")
                window.click(70, 193)
                rejected = window.shot("commands-empty")
                assert any(
                    rejected.getpixel((x, y))[0] > rejected.getpixel((x, y))[1] + 60
                    for y in range(209, 250) for x in range(12, 294)
                )
                window.click(124, 328)
            window.key("ctrl+a")
            xdo("type", "--delay", "25", '[{"op":"rename","id":20,"name":"Studio"}]')
            window.click(70, 193)
            window.shot("commands-preview")
            assert path.read_bytes() == original
            window.click(46 if apply else 110, 201)
            window.key("ctrl+s")
            if not apply:
                assert read(path) == before
                original = path.read_bytes()
        after = read(path)
        room, = [r for r in after["rooms"] if r["id"] == 20]
        assert room["name"] == "Studio" and after["items"] == before["items"]
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == before
    assert not list(root.glob("home3d-*/live.sock"))
    assert not (root / "config" / "open-home3d" / "providers.json").exists()


def exercise_agent(root):
    path = prototype(root, "agent")
    revision = json.loads(sp.check_output([binary, "check", path]))["revision"]
    messages = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25",
         "capabilities": {}, "clientInfo": {"name": "desktop-test", "version": "1"}}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/call", "params": {"name": "propose_edits", "arguments": {
            "level": 1, "revision": revision, "commands": [{"op":"move", "id":8, "delta":[250,0]}],
            "message":"Shift the shared wall 25 cm to the east."}}},
    ]
    with editor("agent", path) as window:
        request = "".join(json.dumps({"jsonrpc":"2.0", **msg})+"\n" for msg in messages)
        responses = sp.check_output([binary, "mcp", path], input=request, text=True).splitlines()
        assert not json.loads(responses[-1])["result"].get("isError"), responses
        time.sleep(2.8)
        window.click(1174, 26)
        window.shot("inbox")
        window.click(47, 229)
        window.shot("preview")
        verify_project(path, 0)
        window.click(52, 230)
        window.key("ctrl+s")
        window.shot("approved")
        verify_project(path, 250)
        window.key("ctrl+z")
        window.key("ctrl+s")
        verify_project(path, 0)


def exercise_live(root):
    """Check the editor's unsaved revision over the real stdio client bridge."""
    path = prototype(root, "live")
    original = path.read_bytes()
    with editor("live", path) as window:
        window.click(258, 26)
        window.move(340,724)
        time.sleep(.8)
        window.shot("live-start")
        window.click(560,778)
        window.key("Escape")
        window.click(1170,26)
        window.shot("live-enabled")
        sock, = root.glob("home3d-*/live.sock")

        def call(name, **args):
            messages = [
                {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25",
                 "capabilities": {}, "clientInfo": {"name": "desktop-test", "version": "1"}}},
                {"method": "notifications/initialized"},
                {"id": 2, "method": "tools/call", "params": {"name": name, "arguments": args}}
            ]
            data = "".join(json.dumps({"jsonrpc": "2.0", **msg})+"\n" for msg in messages)
            lines = sp.check_output([binary, "mcp", "--live", sock], input=data, text=True, timeout=12)
            result = json.loads(lines.splitlines()[-1])["result"]
            assert not result.get("isError"), result
            return json.loads(result["content"][0]["text"])

        start = call("get_project")
        assert start["live"]
        call("propose_edits", revision=start["revision"], level=1,
             commands=[{"op":"move", "id":8, "delta":[250,0]}],
             message="Move the partition 25 cm east.")
        time.sleep(.65)
        window.shot("live-inbox")
        window.click(47, 229)
        window.shot("live-preview")
        assert call("get_project")["revision"] == start["revision"]
        window.click(52, 230)
        window.shot("live-applied")
        updated = call("get_project", level=1)
        assert updated["revision"] != start["revision"] and path.read_bytes() == original
        def area(points):
            return abs(sum(x*v-y*u for (x,y),(u,v) in zip(points, points[1:]+points[:1]))) / 2e6
        assert sorted(area(r["points"]) for r in updated["floor"]["rooms"]) == [8.25, 12.75]
        assert call("proposal_status")["state"] == "none"
        window.key("ctrl+z")
        assert call("get_project")["revision"] == start["revision"]
        window.shot("live-undone")
        window.click(258,26)
        window.move(340,724)
        time.sleep(.8)
        window.shot("live-disconnect")
        window.click(521,854)
        assert not sock.exists()
        assert path.read_bytes() == original


def exercise_recovery(root):
    file = prototype(root, "recovery")
    journal = Path(str(file)+".autosave")
    with editor("interrupted", file) as window:
        window.drag(581, 442, 16, 0)
        for _ in range(50):
            if journal.exists():
                break
            time.sleep(.2)
        verify_project(file, 0)
        verify_project(journal, 250)
    with editor("recover", file) as window:
        window.shot("recovery")
        window.click(648, 469)
        window.key("ctrl+s")
        window.shot("recovered")
        verify_project(file, 250)
        assert not journal.exists()


def exercise_readonly(root):
    """Recover a home on read-only media, then Save as using only keys."""
    locked = root / "shared-drive"
    locked.mkdir()
    path = prototype(locked, "shared")
    state = root / "state/open-home3d/recovery"
    dest = root / "My changed plan.oh3d"
    before = path.read_bytes()
    path.chmod(0o444)
    locked.chmod(0o555)
    try:
        with editor("readonly", path) as window:
            window.drag(581, 442, 16, 0)
            for _ in range(60):
                if list(state.glob("*.oh3d")):
                    break
                time.sleep(.2)
            checkpoint, = state.glob("*.oh3d")
            verify_project(checkpoint, 250)
            window.key("ctrl+s")
            window.shot("readonly-warning")
            assert path.read_bytes() == before and checkpoint.is_file()
        with editor("readonly-recover", path) as window:
            window.click(648, 469)
            window.key("ctrl+shift+s")
            window.wait_file_field("readonly-picker")
            xdo("type", "--delay", "28", str(dest))
            window.key("Return")
            window.shot("readonly-saved")
            verify_project(dest, 250)
            assert path.read_bytes() == before
            assert not checkpoint.exists()
            assert list(locked.iterdir()) == [path]
    finally:
        locked.chmod(0o755)
        path.chmod(0o644)


def exercise_concurrent(root):
    path = prototype(root, "concurrent")
    first = Path(str(path) + ".autosave")
    second = Path(str(path) + ".autosave.2")
    with editor("first-window", path) as a:
        a.drag(581, 442, 16, 0)
        with editor("second-window", path) as b:
            b.drag(581, 442, -16, 0)
            for _ in range(60):
                if first.is_file() and second.is_file():
                    break
                time.sleep(.2)
            verify_project(first, 250)
            verify_project(second, -250)
            xdo("windowraise", a.id, "windowfocus", a.id)
            a.key("ctrl+s")
            verify_project(path, 250)
            assert not first.exists() and second.exists()
            xdo("windowraise", b.id, "windowfocus", b.id)
            b.key("ctrl+s")
            b.shot("save-conflict")
            verify_project(path, 250)
            verify_project(second, -250)
    # The second window crashed with a journal older than the first save.
    with editor("other-recovery", path) as c:
        c.shot("second-recovery")
        c.click(648, 469)
        c.key("ctrl+s")
        verify_project(path, -250)
        assert not first.exists() and not second.exists()
        backups = list(Path(str(path)+".history").glob("*.oh3d"))
        assert len(backups) == 2, backups


def exercise_outputs(root):
    """Run the new export routes and check actual content, scope and KMZ privacy."""
    from xml.etree import ElementTree
    path = prototype(root, "export-source")
    source = path.read_bytes()
    with zipfile.ZipFile(path) as data:
        original = json.loads(data.read("project.json"))

    def write(filename):
        destination = root / filename
        window.export_primary()
        choose_path(window, destination, "outputs-" + filename + "-chooser")
        deadline = time.monotonic() + 15
        while not destination.exists() and time.monotonic() < deadline:
            time.sleep(.15)
        assert destination.exists(), filename
        return destination

    def coordinates(filename):
        with zipfile.ZipFile(write(filename)) as data:
            kml, = [name for name in data.namelist() if name.endswith(".kml")]
            xml = ElementTree.fromstring(data.read(kml))
            return tuple(float(xml.find(".//{*}" + field).text) for field in ("latitude", "longitude"))

    with editor("outputs", path) as window:
        reference = window.shot("outputs-original").crop((258, 147, 840, 866))
        window.export("drawings")
        window.export_primary()
        window.shot("outputs-print")
        window.key("Escape")  # Back to Drawings, with no new Export click
        window.click(788, 307)  # Exact plan picture
        window.export_primary()
        window.wait_file_field("outputs-cancel-picture")
        window.key("Escape")  # Cancel only the file chooser, keep Picture selected
        picture = Image.open(write("screen.png")).convert("RGB")
        assert picture.size == reference.size
        assert ImageChops.difference(picture, reference).getbbox() is None

        window.export("model")
        window.click(945, 306)
        window.click(681, 524)  # KMZ
        window.click(600, 342)  # Explicitly include coordinates on this export
        window.shot("outputs-located")
        location = coordinates("located.kmz")
        assert location == (original["sun"]["latitude"], original["sun"]["longitude"])
        window.export("model")
        window.shot("outputs-neutral")
        assert coordinates("anonymous.kmz") == (0., 0.)

        window.export("details")
        rows = list(csv.reader(write("list.csv").read_text().splitlines()))
        assert rows and len(rows[0]) > 5
        window.export("details")
        window.click(812, 307)
        data = json.loads(write("details.json").read_text())
        assert data["name"] == original["name"] and data["levels"] == original["levels"]
        assert path.read_bytes() == source


def exercise_exchange(root):
    """Use the desktop export menu, measured file review and catalogue transaction."""
    house = root / "Scene.oh3d"
    sp.run([binary, "example", house, "--duplex"], check=True)
    with editor("exchange-menu", house) as window:
        window.export("model")
        window.click(904, 307)
        window.shot("exchange-formats")
        window.click(754, 452)  # COLLADA
        window.click(600, 341)  # ZIP with textures
        window.export_primary()
        window.wait_file_field("exchange-file")
        window.key("Return")
        with zipfile.ZipFile(house) as z:
            dest = root / (json.loads(z.read("project.json"))["name"] + ".dae.zip")
        for _ in range(120):
            if dest.is_file():
                break
            time.sleep(.25)
        assert dest.is_file(), list(root.iterdir())
        with zipfile.ZipFile(dest) as z:
            assert "scene.dae" in z.namelist()
            assert any(n.endswith(".PNG") for n in z.namelist())

    path = prototype(root, "scene-import")
    piece = root / "Read me in cm.obj"
    piece.write_text("v 0 0 0 1 0 0\nv 120 0 0 1 1 0\nv 0 33 0 0 1 0\nv 0 0 84 0 0 1\n"
                     "f 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n")
    with editor("exchange-review", path) as window:
        def choose(source):
            window.click(207, 179)
            window.click(248, 248)
            window.wait_file_field("exchange-picker")
            xdo("key", "ctrl+a")
            xdo("type", "--delay", "10", str(source))
            window.key("Return")
            time.sleep(2)

        choose(dest)
        home = window.shot("exchange-review")
        window.drag(715, 401, 112, 55)
        turn = window.shot("exchange-turned")
        area = (506, 300, 922, 520)
        assert sum(ImageStat.Stat(ImageChops.difference(home, turn).crop(area)).mean) > 4
        window.key("Escape")
        choose(piece)
        window.shot("exchange-units")
        window.click(759, 552)
        window.click(596, 552)
        window.shot("exchange-size")
        piece.rename(piece.with_suffix(".hidden"))
        window.click(695, 675)
        window.shot("exchange-library")
        window.click(458, 514)
        window.key("ctrl+s")
        item, = read(path)["items"]
        assert [item[k] for k in ("width", "depth", "height")] == [1200, 330, 840], item
        with zipfile.ZipFile(path) as z:
            doc = json.loads(z.read("project.json"))
            entry, = doc["custom"]
            assert entry["model"] == item["model"]
            assert len(doc["assets"]) == 1
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert not read(path)["items"]
        window.key("ctrl+shift+z")
        window.key("ctrl+s")
        assert read(path)["items"] == [item]
    with editor("exchange-open", path) as window:
        window.shot("exchange-placed")
        sp.run([binary, "check", path], stdout=sp.DEVNULL, check=True)


def exercise_model(root):
    file = root / "example.oh3d"
    sp.run([binary, "example", file], check=True)
    original = read(file)
    with editor("model", file) as window:
        window.click(1016, 428)
        window.shot("selected-in-3d")
        window.drag(1016, 428, 28, -14)
        window.shot("moved-in-3d")
        window.key("ctrl+s")
        changed = [(a,b) for a,b in zip(original["items"], read(file)["items"]) if a != b]
        assert len(changed) == 1, changed
        before, after = changed[0]
        assert before["kind"] == "sofa" and before["pos"] != after["pos"], changed
        # The press and Ctrl release can arrive in the same display frame.
        xdo("key", "--delay", "5", "ctrl+z")
        time.sleep(.65)
        window.shot("model-undo")
        window.key("ctrl+s")
        restored = read(file)
        assert restored == original, [(a,b) for a,b in zip(original["items"],restored["items"]) if a != b]


def exercise_photo(root):
    file = prototype(root, "photo")
    front, image = root / "table.svg", root / "table.png"
    front.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="120" height="70">'
                     '<path d="M10 60 V10 H110 V30 H90 V60 H83 V30 H17 V60 Z" fill="#326258"/></svg>')
    sp.run(["mutool", "draw", "-q", "-w", "512", "-h", "512", "-o", image, front, "1"], check=True)
    with editor("photo", file) as window:
        window.click(207, 179)
        window.click(248, 204)
        window.click(645, 527)
        xdo("type", "--delay", "20", str(image))
        window.key("Return")
        window.shot("photo-mask")
        window.click(610, 225)
        window.shot("photo-measure")
        window.click(361, 395)
        window.click(845, 395)
        window.click(785, 225)
        window.shot("photo-scaled")
        window.click(470, 765)
        window.click(459, 507)
        window.shot("photo-placed")
        window.key("ctrl+s")
        table, = read(file)["items"]
        assert table["kind"].startswith("photo-")
        assert 960 < table["width"] < 1040 and 475 < table["height"] < 525, table
        assert table["depth"] == 600
        sp.run([binary, "check", file], stdout=sp.DEVNULL, check=True)


def exercise_multiview(root):
    import runpy
    runpy.run_path(str(Path(__file__).with_name("test-photos.py")))["pictures"](root)
    file = prototype(root, "multiview")

    def source(name, x, y):
        window.click(x, y)
        window.wait_file_field("multiview-picker-"+name)
        xdo("type", "--delay", "19", str(root/(name+".png")))
        window.key("Return")
        time.sleep(.45)

    with editor("multiview", file) as window:
        window.click(207, 179)
        window.click(248, 204)
        source("front", 645, 527)
        first = window.shot("multiview-panel")
        window.click(422, 176)
        source("side", 619, 574)
        window.click(989, 621)
        four = window.shot("multiview-legs")
        view = (918,275,1120,404)
        assert sum(ImageStat.Stat(ImageChops.difference(first, four).crop(view)).mean) > 20
        window.click(479, 175)
        source("top", 619, 574)
        top = window.shot("multiview-top")
        window.drag(1020, 344, 64, 45)
        rotated = window.shot("multiview-orbit")
        assert sum(ImageStat.Stat(ImageChops.difference(top, rotated).crop(view)).mean) > 15
        window.click(533, 223)
        window.drag(595, 428, 68, 0)
        window.shot("multiview-brushed")
        window.click(470, 765)
        time.sleep(.8)
        window.click(460, 507)
        window.key("ctrl+s")
        window.shot("multiview-placed")
        table, = read(file)["items"]
        assert table["kind"].startswith("photo-")
        assert (table["width"], table["height"], table["depth"]) == (1200, 600, 540), table
        assert table["photo_views"]["side"]["image"]
        stroke, = table["photo_views"]["top"]["mask"]["corrections"]
        assert not stroke["keep"] and len(stroke["points"]) >= 2
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert not read(file)["items"]
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(file)["items"] == [table]
    with editor("multiview-reopen", file) as window:
        window.shot("multiview-saved")
        assert read(file)["items"] == [table]


def exercise_depth(root):
    import runpy
    runpy.run_path(str(Path(__file__).with_name("test-photos.py")))["cabinet"](root)
    file = prototype(root, "display-cabinet")

    def add_photo(name, x, y):
        window.click(x, y)
        window.wait_file_field("depth-picker-"+name)
        xdo("type", "--delay", "12", str(root/(name+".png")))
        window.key("Return")
        time.sleep(.65)

    with editor("depth", file) as window:
        window.click(207, 179)
        window.click(248, 204)
        add_photo("left", 645, 527)
        window.click(669, 175)
        initial = window.shot("depth-panel")
        add_photo("right", 661, 224)
        window.move(607, 487)
        time.sleep(.3)
        detected = window.shot("depth-detected")
        roi = (510, 464, 766, 541)
        diff = ImageStat.Stat(ImageChops.difference(initial, detected).crop(roi))
        assert sum(diff.mean) > 95, diff.mean
        window.click(779, 224)
        for x,y in [(570,345),(518,347),(722,482),(696,484)]:
            window.click(x,y)
        window.shot("depth-points")
        window.click(502, 224)
        window.drag(616,414,80,0)
        brushed = window.shot("depth-brush")
        window.click(955, 608)
        undo = window.shot("depth-undo")
        roi = (600,402,710,424)
        assert sum(ImageStat.Stat(ImageChops.difference(undo, brushed).crop(roi)).mean) > 24
        window.drag(616,414,80,0)
        window.click(445, 222)  # Carve the back from the same registered view.
        window.drag(565,364,55,0)
        window.shot("depth-opposite")
        window.click(450,765)
        time.sleep(.7)
        window.click(455,510)
        window.key("ctrl+s")
        window.shot("depth-placed")
        piece, = read(file)["items"]
        layers = piece["photo_views"]["depths"]
        assert len(layers) == 2, layers
        first, second = layers
        assert first["view"] == "front" and second["opposite"]
        assert first["source"]["type"] == "stereo"
        expected = {"near":1000, "far":500, "vertical":50}
        for k, v in expected.items():
            assert abs(first["source"][k]-v) < 14, first
        for layer in layers:
            stroke, = layer["strokes"]
            assert stroke["inset"] == 2000 and len(stroke["points"]) >= 2
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert not read(file)["items"]
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(file)["items"] == [piece]
    with editor("depth-reopen", file) as window:
        window.shot("depth-reopened")
        assert read(file)["items"] == [piece]


def exercise_panorama(root):
    """Adjust a landscape independently of the compass, then move the source."""
    def sun():
        with zipfile.ZipFile(path) as archive:
            return json.loads(archive.read("project.json"))["sun"]

    path = root / "garden.oh3d"
    sp.run([binary, "example", path, "--duplex"], check=True)
    old = sun()
    source = root / "garden.png"
    Image.new("RGB", (192, 96), (70, 116, 241)).save(source)
    raw = source.read_bytes()
    with editor("panorama", path) as window:
        window.click(1008, 124)
        time.sleep(1.)
        initial = window.shot("panorama-meadow")
        window.click(1383, 124)
        window.click(1171, 588)  # quick click on the track
        window.key("ctrl+s")
        assert sun()["horizon"]["turn"] > 70
        window.drag(1112, 588, -16, 0)
        window.drag(1135, 623, -31, 0)
        window.click(1218, 588)
        window.key("ctrl+a")
        xdo("type", "--delay", "29", "137")
        window.key("Return")
        window.shot("panorama-settings")
        window.click(1230, 517)
        window.wait_file_field("panorama-picker")
        xdo("type", "--delay", "12", str(source))
        window.key("Return")
        # A custom panorama adds the filename row under the preset controls.
        window.wait_for("panorama-custom", lambda im:
                        im.crop((1077, 573, 1146, 590)).getextrema()[0][0] < 130 and
                        min(im.getpixel((1100, 665))) > 240)
        window.click(1405, 174)
        window.key("ctrl+s")
        adjusted = sun()
        h = adjusted["horizon"]
        assert adjusted == {**old, "horizon":h}
        assert h["turn"] == 137 and h["exposure"] < 0, h
        key = h["source"]["image"]
        with zipfile.ZipFile(path) as archive:
            assert archive.read("assets/"+key) == raw
        source.rename(root / "away.png")
        result = window.shot("panorama-loaded")
        # Sample the sky inside the upper pane. The thin balusters in
        # front of the side windows can shift as the viewport settles.
        region = (1101, 165, 1128, 192)
        diff = ImageChops.difference(initial, result).crop(region)
        assert sum(ImageStat.Stat(diff).mean) > 45
        red, _, blue = ImageStat.Stat(result.crop(region)).mean
        assert blue > red+35, (red, blue)
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert sun()["horizon"] == {**h, "source":"meadow"}
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert sun() == adjusted
    with editor("panorama-reopen", path) as window:
        window.click(1008, 124)
        time.sleep(1.)
        reopened = window.shot("panorama-reopened")
        diff = ImageChops.difference(result, reopened).crop(region)
        assert sum(ImageStat.Stat(diff).mean) < 1
        sp.run([binary, "check", path], stdout=sp.DEVNULL, check=True)


def exercise_navigation(root):
    # Wake the paused camera and exercise the shadow update when reopening it.
    def difference(a, b):
        region = (870, 170, 1400, 815)
        return sum(ImageStat.Stat(ImageChops.difference(a.crop(region), b.crop(region))).mean)

    # A cold Mesa cache can leave the hover frame on screen while the
    # camera compiles. Send the action once and wait for its rendered result.
    def changed(label, previous, minimum):
        deadline = time.monotonic() + 5
        while True:
            frame = window.shot(label)
            delta = difference(previous, frame)
            if delta > minimum:
                return frame
            if time.monotonic() >= deadline:
                raise AssertionError(f"{label} did not update. Image difference {delta:.2f} <= {minimum}")
            time.sleep(.15)

    with editor("navigation") as window:
        initial = window.shot("orbit-idle")
        for _ in range(3):
            window.click(1259, 77)  # Plan
            window.click(1330, 77)  # Split
        time.sleep(2.4)
        window.click(1008, 124)  # Walk
        walk = changed("walk", initial, 24)
        xdo("keydown", "w")
        time.sleep(.55)
        xdo("keyup", "w")
        time.sleep(.35)
        moved = changed("walk-forward", walk, 4)
        window.click(1069, 124)  # Follow
        changed("follow", moved, 4)
        window.click(953, 124)  # Orbit
        window.click(1301, 123)  # Switch cutaway off
        changed("exterior", initial, 6)


def exercise_dense(root):
    # A full-resolution Walk must leave room for the plan, survive moving
    # and keep the overlay and depth target correct across resizes.
    viewport = (870, 170, 1400, 815)
    plan = (275, 170, 775, 815)
    with editor("dense", "--stress", "1000") as window:
        initial = window.shot("dense-start")
        # A dense drag should redraw the plan immediately, refresh 3D while
        # resting and flush the last movement on release without a second event.
        def wall_at(image, y):
            pixels = (image.getpixel((x, row)) for x in range(615, 655) for row in range(y-3, y+4))
            return sum(b > 155 and b-r > 106 for r, _, b in pixels) > 25

        def change(a, b):
            return sum(ImageStat.Stat(ImageChops.difference(a.crop(viewport), b.crop(viewport))).mean)
        window.move(430, 285)
        time.sleep(.2)
        xdo("mousedown", "1")
        try:
            time.sleep(.2)
            window.move(430, 262)
            time.sleep(.7)
            held = window.shot("dense-rest")
            assert wall_at(held, 262) and change(initial, held) > 1
            window.move(430, 235)
        finally:
            xdo("mouseup", "1")
        time.sleep(.7)
        released = window.shot("dense-release")
        assert wall_at(released, 235) and change(held, released) > 1
        window.key("ctrl+z")
        restored = window.shot("dense-undo")
        assert not wall_at(restored, 235) and change(restored, released) > 1
        window.key("Escape")
        window.click(1008, 124)
        time.sleep(1.0)
        walk = window.shot("dense-walk")
        assert min(ImageStat.Stat(walk.crop(viewport)).stddev) > 10
        assert min(ImageStat.Stat(walk.crop(plan)).stddev) > 8
        delta = ImageChops.difference(initial.crop(viewport), walk.crop(viewport))
        assert sum(ImageStat.Stat(delta).mean) > 25
        xdo("keydown", "w")
        time.sleep(.6)
        xdo("keyup", "w")
        time.sleep(.45)
        moved = window.shot("dense-forward")
        diff = ImageChops.difference(walk.crop(viewport), moved.crop(viewport))
        assert sum(ImageStat.Stat(diff).mean) > 3
        for width, height in [(1152, 720), (1440, 900)]:
            xdo("windowsize", "--sync", window.id, width, height)
            time.sleep(.75)
            shot = window.shot(f"dense-{width}")
            assert shot.size == (width, height)
            assert min(ImageStat.Stat(shot.crop((width-350, 220, width-60, height-110))).stddev) > 9
        window.click(1069, 124)
        window.click(953, 124)
        window.click(1008, 124)
        time.sleep(.8)
        again = window.shot("dense-resume")
        assert min(ImageStat.Stat(again.crop(viewport)).stddev) > 10


def exercise_cameras(root):
    """The final light must reach the top and bottom of the recorded panel."""
    from math import radians
    from tour_fixtures import lamp_panel
    project = root / "Rail.oh3d"
    reference = root / "lamp-base.oh3d"
    sp.run([binary, "example", reference], check=True)
    lamp_panel(reference, project)
    source, = read(project)["shots"]

    def visit(window, name):
        window.export("render")
        window.click(775, 517)
        time.sleep(1.1)
        image = window.shot(name)
        for x in (903, 1112, 1345):
            for yy in (192, 442, 776):
                r, g, b = image.getpixel((x, yy))
                assert r > max(135, g*1.35, b*1.35), (x, yy, r, g, b)

    with editor("cameras", project) as window:
        visit(window, "cameras-panel")
        window.export("render")
        window.click(670, 481)  # Record that exact view as a second stop.
        window.key("ctrl+s")
        assert read(project)["shots"] == [source, source]
        window.export("render")
        window.click(830, 517)
        time.sleep(.8)
        window.shot("cameras-draft")
        window.click(1025, 518)
        xdo("key", "ctrl+a", "6", "4", "Return")
        time.sleep(.9)
        window.shot("cameras-lens")
        window.click(404, 608)
        window.click(914, 517)  # Move the edited view to second place.
        window.shot("cameras-reordered")
        window.key("Escape")
        window.key("ctrl+s")
        first, second = read(project)["shots"]
        assert first == source and first["pose"]["target"] == second["pose"]["target"]
        assert first["pose"]["eye"] == second["pose"]["eye"]
        assert abs(second["pose"]["fov"] - radians(64)) < 1e-6
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(project)["shots"] == [second, first]
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(project)["shots"] == [first, first]
        window.key("ctrl+shift+z")
        window.key("ctrl+shift+z")
        window.key("ctrl+s")
        assert read(project)["shots"] == [first, second]
    with editor("cameras-reopened", project) as window:
        visit(window, "cameras-restored")
        assert read(project)["shots"] == [first, second]


def exercise_preview(root):
    project = root / "preview.oh3d"
    sp.run([binary, "example", project, "--duplex"], check=True)

    def verify(window, label, y, *options):
        expected = root / f"{label}.png"
        sp.run([binary, "render", project, expected, "--width", "704", "--device", "cpu",
                *options], check=True, timeout=40)
        reference = Image.open(expected).convert("RGB")
        area = (368, y, 1072, y + reference.height)
        deadline = time.monotonic() + 16
        while True:
            image = window.shot("preview-" + label).crop(area)
            error = max(ImageStat.Stat(ImageChops.difference(image, reference)).mean)
            if error < 1:
                return image
            assert time.monotonic() < deadline, (label, error)
            time.sleep(.4)

    with editor("preview", project) as window:
        window.export("render")
        window.click(802, 446)  # Make comparisons independent of the installed adapters.
        window.click(945, 664)
        verify(window, "orbit", 229, "--samples", "4")
        window.click(618, 698)  # Back to settings
        window.click(835, 317)
        window.click(945, 664)
        first = verify(window, "first", 193, "--samples", "1", "--shot", "1")
        # Supersede an in-flight frame and check that stale work is discarded.
        window.click(639, 646)
        window.click(503, 608)
        last = verify(window, "last", 193, "--samples", "1", "--shot", "2")
        assert sum(ImageStat.Stat(ImageChops.difference(first, last)).mean) > 15
        window.click(411, 610)
        verify(window, "first-again", 193, "--samples", "1", "--shot", "1")
        window.key("Escape")
        window.click(736, 317)
        window.click(945, 664)
        verify(window, "panorama", 251, "--samples", "1", "--panorama")
        window.click(418, 676)  # Use original export settings, not preview size.
        destination = root / "full.png"
        window.click(630, 592)
        window.key("ctrl+a")
        xdo("type", "--delay", "25", str(destination))
        window.key("Return")
        deadline = time.monotonic() + 30
        while not destination.exists() and time.monotonic() < deadline:
            time.sleep(.15)
        assert Image.open(destination).size == (1280, 640)
        window.shot("preview-exported")


def exercise_movie(root):
    """Cancel after the first frames and finish the same video in a new editor."""
    project = root / "Willow recovery.oh3d"
    sp.run([binary, "example", project, "--duplex"], check=True)
    original = project.read_bytes()
    path = root / "Tour.mp4"
    frames = path.with_suffix(".mp4.oh3d-frames")
    stride = 960*540*4+32

    def begin(window):
        window.export("render")
        window.click(802, 446)  # CPU
        window.click(835, 317)  # Video
        window.click(810, 499)  # Recovery
        window.click(693, 427)
        window.click(679, 500)  # 960 pixels
        window.click(676, 499)
        xdo("key", "--delay", "80", "ctrl+a", "1", "Return")
        time.sleep(.5)
        window.shot("movie-setup")
        window.export_primary()
        window.click(632, 592)
        window.key("ctrl+a")
        xdo("type", "--delay", "20", str(path))
        xdo("key", "Return")

    threads = os.environ.get("RAYON_NUM_THREADS")
    try:
        # Keep the first render brief but long enough to stop on a fast host.
        os.environ["RAYON_NUM_THREADS"] = "2"
        with editor("movie", project) as window:
            begin(window)
            deadline = time.monotonic() + 45
            while not frames.exists() or frames.stat().st_size < 2*stride:
                assert time.monotonic() < deadline and not path.exists()
                time.sleep(.075)
            window.click(1238, 829)
            deadline = time.monotonic() + 20
            while list(root.glob(".open-home3d-*.mp4")) and time.monotonic() < deadline:
                time.sleep(.15)
            assert not list(root.glob(".open-home3d-*.mp4"))
            assert not path.exists() and 2*stride <= frames.stat().st_size < 24*stride
            window.shot("movie-stopped")
        with editor("movie-resume", project) as window:
            begin(window)
            time.sleep(.8)
            window.shot("movie-resuming")
            deadline = time.monotonic() + 90
            while not path.exists() or frames.exists():
                assert time.monotonic() < deadline
                time.sleep(.15)
            window.shot("movie-completed")
            probe = sp.check_output(["ffprobe", "-v", "error", "-show_entries",
                                     "stream=codec_name,width,height,nb_frames",
                                     "-of", "json", path])
            stream, = json.loads(probe)["streams"]
            assert stream.pop("codec_name") in ("h264", "av1")
            assert stream == dict(width=960, height=540, nb_frames="24"), stream
            assert project.read_bytes() == original
    finally:
        if threads is None:
            os.environ.pop("RAYON_NUM_THREADS", None)
        else:
            os.environ["RAYON_NUM_THREADS"] = threads


def exercise_slabs(root):
    from tour_fixtures import service_lift
    source = root / "lift.sh3d"
    service_lift(source)
    path = root / "lift.oh3d"
    sp.run([binary, "convert", source, path], check=True)

    def verify(enabled, slab):
        window.key("ctrl+s")
        with zipfile.ZipFile(path) as data:
            ground, loft = json.loads(data.read("project.json"))["levels"]
        shaft = ground["items"][0]["shaft"]
        assert shaft["enabled"] == enabled and len(shaft["outline"]) == 4, shaft
        assert loft["storey"] == {"slab": slab, "ceiling": 2300}, loft["storey"]

    def bottom():
        window.move(156, 625)
        xdo("click", "--repeat", 8, "--delay", 80, 5)
        time.sleep(.8)

    def visit_loft(label):
        window.click(407, 123)
        window.click(407, 199)
        time.sleep(.6)
        return window.shot("slab-" + label)

    with editor("slabs", path) as window:
        opened = visit_loft("opening")
        window.click(176, 124)
        window.click(225, 273)  # Edit Loft
        window.shot("slab-settings")
        window.click(180, 335)
        window.key("ctrl+a")
        xdo("type", "--delay", "48", "235")
        window.key("Return")
        verify(True, 235)
        window.key("ctrl+z")
        verify(True, 150)
        window.key("ctrl+y")
        verify(True, 235)

    with editor("slabs-reopen", path) as window:
        window.key("ctrl+f")
        xdo("type", "--delay", "36", "Service lift")
        window.key("Return")
        bottom()
        window.shot("slab-inspect")
        window.click(20, 614)
        verify(False, 235)
        closed = visit_loft("closed")
        for rect in [(451, 423, 536, 568), (992, 421, 1270, 620)]:
            delta = ImageStat.Stat(ImageChops.difference(
                opened.crop(rect), closed.crop(rect))).mean
            assert sum(delta) > 10, ("Opening not updated", rect, delta)
        window.key("ctrl+z")
        verify(True, 235)


def exercise_treads(root):
    from tour_fixtures import measured_stairs
    source, path = root / "wood.sh3d", root / "wood.oh3d"
    measured_stairs(source)
    sp.run([binary, "convert", source, path], check=True)

    def verify(enabled):
        window.key("ctrl+s")
        item = read(path)["items"][0]
        shaft = item["shaft"]
        assert item["height"] == 3300 and item["model"], item
        assert shaft["enabled"] and shaft["treads"]["enabled"] == enabled
        assert len(shaft["treads"]["samples"]) == 12
        assert item["height_field"]["overhead"], item

    def choose():
        window.key("ctrl+f")
        xdo("type", "--delay", "35", "Loft access")
        window.key("Return")
        window.move(156, 625)
        xdo("click", "--repeat", 8, "--delay", 80, 5)
        time.sleep(.8)

    with editor("treads", path) as window:
        choose()
        verify(True)
        before = window.shot("connected-treads")
        window.click(19, 581)  # Walk on treads, no false chest warning
        verify(False)
        after = window.shot("off-treads")
        region = (417, 270, 675, 735)
        delta = ImageChops.difference(before.crop(region), after.crop(region))
        assert sum(ImageStat.Stat(delta).mean) > .25
        window.key("ctrl+z")
        verify(True)
        window.key("ctrl+y")
        verify(False)
    with editor("treads-reopened", path) as window:
        choose()
        verify(False)
        window.shot("reopened-treads")


def exercise_duplex(root):
    def plan(image):
        return image.crop((304, 221, 779, 757))

    def difference(a,b):
        return sum(ImageStat.Stat(ImageChops.difference(a,b)).mean)

    with editor("duplex", "--duplex") as window:
        viewport = (870,170,1400,815)
        orbit = window.shot("duplex-orbit").crop(viewport)
        window.click(1008, 124)
        ground = plan(window.shot("duplex-ground"))
        # Walking speed is frame-limited on a busy software renderer. Keep
        # walking until the plan follows the visitor to the next storey.
        for key, label, arrived in [
            ("w", "duplex-studio", lambda delta: delta > 25),
            ("s", "duplex-back", lambda delta: delta < 6),
        ]:
            xdo("keydown", key)
            try:
                window.wait_for(label, lambda image: arrived(difference(ground, plan(image))))
            finally:
                xdo("keyup", key)
            time.sleep(.55)
            assert arrived(difference(ground, plan(window.shot(label))))
        window.click(953, 124)
        time.sleep(.5)
        restored = window.shot("duplex-return").crop(viewport)
        assert difference(orbit, restored) < 5, "Orbit did not return to the ground floor"
        window.export("tour")
        window.click(600, 388)  # Include all levels
        window.shot("duplex-export")
        window.export_primary()
        window.click(630, 592)
        window.key("ctrl+a")
        path = root / "tour.html"
        xdo("type", "--delay", "28", str(path))
        window.key("Return")
        deadline = time.monotonic() + 15
        while not path.exists() and time.monotonic() < deadline:
            time.sleep(.15)
        window.shot("duplex-saved")
        data = path.read_text().split("const tour=parse(decode('", 1)[1].split("'", 1)[0]
        tour = json.loads(base64.b64decode(data))
        assert tour["name"] == "Willow house"
        assert [f["level"] for f in tour["floors"]] == ["Ground floor", "Upstairs"]
        assert sum(len(f["shots"]) for f in tour["floors"]) == 4
        flight, = tour["flights"]
        assert (flight["lower"], flight["upper"]) == (0, 1)

        # Orbit at the default angle. The interactive render dialog and CLI
        # must agree on camera framing, floor scope, lighting and settings.
        window.export("render")
        window.click(600, 375)  # Include all levels for the still, too.
        window.shot("duplex-render")
        window.export_primary()
        window.click(630, 592)
        # Key down and up can both arrive in one editor update. A missing
        # folder must leave the field ready to correct without another click.
        xdo("key", "--delay", "1", "ctrl+a")
        missing = root / "missing" / "both-floors.png"
        xdo("type", "--delay", "32", str(missing))
        window.key("Return")
        window.shot("duplex-invalid-folder")
        assert not missing.exists()
        xdo("key", "--delay", "1", "ctrl+a")
        image = root / "both-floors.png"
        xdo("type", "--delay", "32", str(image))
        window.key("Return")
        deadline = time.monotonic() + 30
        while not image.exists() and time.monotonic() < deadline:
            time.sleep(.15)
        window.shot("duplex-rendered")
        project = root / "duplex.oh3d"
        expected = root / "reference.png"
        sp.run([binary, "example", project, "--duplex"], check=True)
        sp.run([binary, "render", project, expected, "--all"], check=True)
        assert image.exists(), "Desktop render did not produce its file. Inspect duplex-rendered.png"
        assert image.read_bytes() == expected.read_bytes(), "Desktop and CLI render disagree"


def exercise_structure(root):
    path = root / "rowan.oh3d"
    sp.run([binary, "example", path, "--townhouse"], check=True)

    def find(window, name):
        window.key("ctrl+f")
        xdo("type", "--delay", "35", name)
        time.sleep(.35)
        window.key("Return")

    def hall():
        return next(i for i in read(path)["items"] if i["name"] == "Hall stairs")["construction"]

    assert hall()["layout"] == "quarter_right" and hall()["open_risers"]
    with editor("rowan", path) as window:
        find(window, "Hall stairs")
        before = window.shot("rowan-hall")
        window.click(19, 620)
        window.key("ctrl+s")
        assert not hall()["open_risers"]
        after = window.shot("rowan-solid")
        region = (875, 180, 1400, 800)
        delta = ImageChops.difference(before.crop(region), after.crop(region))
        assert sum(ImageStat.Stat(delta).mean) > .3
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert hall()["open_risers"]
        window.click(218, 499)
        window.click(104, 715)
        window.key("ctrl+s")
        assert hall()["layout"] == "spiral_right" and hall()["flight_width"] == 900
        spiral = window.shot("rowan-spiral")
        for area in [(493, 389, 705, 629), region]:
            delta = ImageChops.difference(before.crop(area), spiral.crop(area))
            assert sum(ImageStat.Stat(delta).mean) > 3, area
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert hall()["layout"] == "quarter_right"
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert hall()["layout"] == "spiral_right"
        find(window, "Hipped roof")
        roof = window.shot("rowan-roof")
        # A roof should show when selected, while the top-floor plan remains
        # usable. Clicking the bed underneath must select the bed.
        window.click(650, 400)
        bed = window.shot("rowan-bed")
        delta = ImageChops.difference(roof.crop(region), bed.crop(region))
        assert sum(ImageStat.Stat(delta).mean) > 10
        find(window, "Balcony")
        window.shot("rowan-balcony")


def exercise_sheets(root):
    project = root / "sheets.oh3d"
    pdf = root / "sheets.pdf"
    cli = root / "cli-sheets.pdf"
    sp.run([binary, "example", project, "--townhouse"], check=True)
    with editor("sheets", project) as window:
        window.key("ctrl+p")
        window.click(476, 147)
        window.shot("sheets-choices")
        window.click(390, 400)
        window.shot("sheets-plan")
        for _ in range(3):
            window.click(484, 253)
        window.shot("sheets-elevation")
        for _ in range(4):
            window.click(484, 253)
        window.shot("sheets-section")
        window.click(340, 798)
        window.shot("sheets-destination")
        window.click(630, 592)
        window.key("ctrl+a")
        xdo("type", "--delay", "28", str(pdf))
        window.key("Return")
        deadline = time.monotonic() + 10
        while not pdf.exists() and time.monotonic() < deadline:
            time.sleep(.15)
        window.shot("sheets-written")
        assert pdf.is_file() and b"/Count 9 " in pdf.read_bytes()
        sp.run([binary, "export", project, cli, "--all", "--view", "set", "--fit"], check=True)
        assert cli.read_bytes() == pdf.read_bytes()


def exercise_project(root):
    """Persist the overview, floor-specific settings and separate layer toggles."""
    path = prototype(root, "storeys")

    def saved():
        window.key("ctrl+s")
        with zipfile.ZipFile(path) as data:
            return json.loads(data.read("project.json"))

    def replace(x, y, text):
        window.click(x, y)
        window.key("ctrl+a")
        xdo("type", "--delay", "45", text)
        window.key("Return")

    with editor("project", path) as window:
        window.click(170, 125)
        replace(72, 196, "Garden house")
        window.click(188, 403)  # Furniture visibility
        window.click(225, 403)  # Furniture lock
        first = saved()
        assert first["name"] == "Garden house"
        ground, = first["levels"]
        assert ground["layers"][1] == {"hidden": True, "locked": True}
        assert all(layer == {"hidden": False, "locked": False} for layer in ground["layers"][2:])
        window.click(188, 403)
        window.click(225, 403)
        window.click(18, 307)  # Show all levels before a second floor exists.
        window.click(216, 240)  # Add
        window.shot("project-add")
        window.click(239, 348)  # Copy floor
        original, copied = saved()["levels"]
        assert original["id"] != copied["id"] and copied["elevation"] == 2800
        assert len(copied["rooms"]) == len(original["rooms"]) > 0
        view = (870, 170, 1400, 815)
        both = window.shot("project-overview").crop(view)
        window.click(18, 342)
        upper_only = window.shot("project-one-visible").crop(view)
        assert sum(ImageStat.Stat(ImageChops.difference(both, upper_only)).mean) > 10
        assert saved()["levels"] == [original, copied]
        window.click(225, 272)  # The new upper level is first in elevation order.
        replace(78, 235, "Studio")
        replace(188, 269, "3100")
        window.click(19, 369)  # Explicit ceiling height
        replace(188, 401, "2400")
        window.shot("project-level")
        edited = saved()
        lower, upper = edited["levels"]
        assert lower == original and upper["name"] == "Studio" and upper["elevation"] == 3100
        assert upper["storey"]["ceiling"] == 2400
        window.key("Escape")
        window.click(225, 272)
        window.click(65, 641)
        window.shot("project-delete-confirmation")
        window.click(45, 704)  # Cancel
        assert saved() == edited
        window.click(65, 641)
        window.click(120, 704)
        assert saved()["levels"] == [original]
        window.key("ctrl+z")
        assert saved() == edited

    with editor("project-reopen", path) as window:
        window.click(170, 125)
        window.click(92, 271)
        window.shot("project-switch")
        assert saved() == edited

        # Add below the lowest and above the highest even when starting
        # on the opposite floor. The fifth row scrolls past the first four.
        for y in [313, 313, 277]:
            window.click(216, 240)
            window.click(235, y)
        growing = saved()["levels"]
        assert [floor["elevation"] for floor in growing] == [0, 3100, -2800, -5600, 5900]
        assert len({floor["name"] for floor in growing}) == 5
        window.shot("project-five-floors")
        window.click(214, 272)  # Edit the active top level beside the scrollbar
        replace(76, 234, "Roof terrace")
        growing[-1]["name"] = "Roof terrace"
        assert saved()["levels"] == growing


def exercise_costs(root):
    path = root / "rates.oh3d"
    dest = root / "rates.csv"
    cli = root / "headless.csv"
    sp.run([binary, "example", path], check=True)

    def pricing():
        with zipfile.ZipFile(path) as archive:
            return json.loads(archive.read("project.json")).get("pricing")

    def open_editor(window):
        window.click(173, 125)
        window.click(83, 668)  # Costs & shopping list

    def number(x, y, value):
        window.click(x, y)
        window.key("ctrl+a")
        xdo("type", "--delay", "45", str(value))
        window.key("Return")

    with editor("costs", path) as window:
        open_editor(window)
        window.shot("costs-overview")
        window.click(342, 245)  # Rates
        window.click(607, 647)  # Tiled floor
        number(728, 297, 41.5)
        window.click(621, 297)
        window.click(521, 406)  # Pack
        number(1044, 355, 7)
        window.move(1, 150)
        window.shot("costs-pack")
        window.click(1125, 739)  # Apply changes
        window.key("ctrl+s")
        saved = pricing()
        assert saved, read(path)
        rate, = saved["materials"].values()
        assert (rate["unit"], rate["price"], rate["per_pack"]) == ("pack", 41.5, 7), rate
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert pricing() is None
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert pricing() == saved

    with editor("costs-reopen", path) as window:
        open_editor(window)
        window.shot("costs-reopened")
        window.click(984, 739)  # Apply and export CSV
        window.wait_file_field("costs-save")
        window.click(630, 592)
        window.key("ctrl+a")
        xdo("type", "--delay", "28", str(dest))
        window.key("Return")
        window.shot("costs-export")
        sp.run([binary, "export", path, cli], check=True)
        assert cli.read_bytes() == dest.read_bytes()
        with dest.open(newline="") as stream:
            rows = list(csv.DictReader(stream))
        line, = [r for r in rows if r["Unit"] == "Pack"]
        assert (line["Pieces"], float(line["Quantity"]), line["EUR"]) == ("40", 6, "249.00")
        assert sum(Decimal(r["EUR"] or 0) for r in rows[:-1]) == Decimal(rows[-1]["EUR"])

    with editor("stock", path) as window:
        open_editor(window)
        window.click(342, 245)
        window.click(607, 647)
        number(570, 569, 1)  # Owned before this project
        number(798, 569, 2)  # Purchased
        number(1085, 569, "35,00")
        window.move(1, 150)
        window.shot("costs-partial")
        window.click(1125, 739)
        window.key("ctrl+s")
        stock, = pricing()["budget"]["supplies"].values()
        assert (stock["owned"], stock["bought"], stock["paid_price"]) == (1, 2, 35), stock
        stock_file = root / "stock.csv"
        sp.run([binary, "export", path, stock_file], check=True)
        with stock_file.open(newline="") as stream:
            row, = [r for r in csv.DictReader(stream) if r["Unit"] == "Pack"]
        assert row["Status"] == "Partly covered" and float(row["To buy"]) == 3, row
        assert (row["EUR"], row["Spent EUR"], row["Outstanding EUR"]) == ("194.50", "70.00", "124.50")
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert pricing() == saved


def exercise_shopping(root):
    import http.server
    import threading
    from unittest.mock import patch

    requests = []

    class Offer(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            requests.append((self.path, self.headers.get("Authorization"), self.headers.get("Cookie")))
            data = b'{"price": 285.75, "currency":"USD"}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    path = root / "shopping.oh3d"
    sp.run([binary, "example", path], check=True)

    def field(x, y, value):
        window.click(x, y)
        window.key("ctrl+a")
        xdo("type", "--delay", "32", str(value))
        window.key("Return")

    def saved():
        with zipfile.ZipFile(path) as archive:
            return json.loads(archive.read("project.json"))

    dest = root / "shopping.csv"
    with http.server.HTTPServer(("127.0.0.1", 0), Offer) as server:
        port = server.server_port
        feed = f"http://127.0.0.1:{port}/plumbing"
        # No default browsers or retailer URLs are opened during this test.
        browser = root / "xdg-open"
        browser.write_text("#!/bin/sh\nprintf '%s' \"$1\" > \"$XDG_RUNTIME_DIR/product-link\"\n")
        browser.chmod(0o700)
        settings = {"OH3D_LOCAL_PRICE_PORT": str(port), "PATH": str(root) + os.pathsep + os.environ["PATH"]}
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        with patch.dict(os.environ, settings), editor("shopping", path) as window:
            window.click(173, 125)
            window.click(83, 668)
            field(650, 265, 9600)  # Target in euros
            window.click(1118, 205)
            field(798, 290, "USD")
            window.shot("usd")
            field(610, 332, "1,25")  # USD per euro, typed with a decimal comma
            window.click(530, 363)
            window.shot("converted")
            window.click(352, 450)
            field(601, 263, "Standard")
            window.click(352, 326)
            window.click(1112, 329)
            window.click(1060, 438)  # Already owned, rug
            window.click(1112, 378)
            window.click(1050, 452)  # Purchased, sofa
            window.move(1, 151)
            window.shot("marked")
            window.click(352, 370)
            field(567, 260, "Plumbing")
            field(945, 356, 125)
            field(585, 435, 2)
            field(565, 510, "Example Works")
            field(588, 580, "https://example.test/kit")
            assert not (root / "product-link").exists()
            window.click(1125, 544)
            assert (root / "product-link").read_text() == "https://example.test/kit"
            field(580, 644, feed)
            window.shot("links")
            window.click(347, 409)
            window.shot("before")
            assert requests == [], "Prices must never be fetched on entry"
            window.click(548, 262)
            time.sleep(.95)
            window.move(1, 151)
            window.shot("checked")
            assert requests == [("/plumbing", None, None)]
            window.click(1121, 350)  # Use price
            window.shot("applied")
            window.click(352, 451)
            window.click(580, 374)
            window.move(1, 151)
            window.shot("compare")
            window.click(1130, 737)
            window.key("ctrl+s")
            draft = saved()
            b = draft["pricing"]["budget"]
            assert b["target"] == 9600 and b["exchange"] == {"code": "USD", "per_euro": {"USD": 1.25}}, b
            assert b["items"]["22"]["status"] == "owned" and b["items"]["23"]["status"] == "purchased", b
            expense, = b["expenses"]
            assert expense["quantity"] == 2 and expense["name"] == "Plumbing" and expense["price"] == 228.6, expense
            source = expense["order"]["source"]
            assert source["supplier"] == "Example Works" and source["feed"] == feed and source["checked"].endswith("Z")
            scenario, = draft["cost_scenarios"]
            assert scenario["name"] == "Standard"
            assert not scenario["pricing"]["budget"]["expenses"]
            sp.run([binary, "export", path, dest], check=True)
            with dest.open(newline="") as stream:
                rows = list(csv.DictReader(stream))
            job, = [r for r in rows if r["Row"] == "Expense"]
            assert job["Supplier"] == "Example Works" and job["Product URL"] == "https://example.test/kit"
            assert job["Price checked UTC"] == source["checked"] and job["USD"] == "571.50"
            assert feed not in dest.read_text()
            total = rows[-1]
            assert total["USD"] == "13418.79" and total["Spent USD"] == "1150.00"
            assert total["Outstanding USD"] == "12268.79" and total["Budget remaining USD"] == "-1418.79"
            assert sum(Decimal(r["USD"] or 0) for r in rows[:-1]) == Decimal(total["USD"])
            # Check one-step history, then exercise restoring the saved alternative.
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert "cost_scenarios" not in saved() and "pricing" not in saved()
            window.key("ctrl+y")
            window.key("ctrl+s")
            assert saved() == draft
            window.click(83, 668)
            window.shot("again")
            window.click(352, 451)
            window.click(580, 374)
            window.click(518, 643)
            window.shot("confirm")
            window.click(1020, 645)
            window.shot("restored")
            window.click(1130, 737)
            window.key("ctrl+s")
            active = saved()
            assert active["levels"] == draft["levels"]
            assert active["pricing"] == scenario["pricing"] and active["cost_scenarios"] == [scenario]
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert saved() == draft
        with patch.dict(os.environ, settings), editor("shopping-reopen", path) as window:
            window.click(173, 125)
            window.click(83, 668)
            window.click(347, 409)
            window.shot("supplier-reopened")
            assert requests == [("/plumbing", None, None)]
            window.click(333, 207)
            field(645, 266, 20000)
            window.click(867, 740)  # Cancel
            window.key("ctrl+s")
            assert saved() == draft

            # Applying from a different page must take the user back to
            # the incorrect link, focus it and accept the whole correction.
            window.click(83, 668)
            window.click(341, 328)
            window.click(532, 376)
            field(586, 475, "unfinished-link")
            window.click(341, 205)
            window.click(1127, 738)
            window.shot("invalid-product-link")
            assert saved() == draft
            window.key("ctrl+a")
            product = "https://shop.example/sofa"
            xdo("type", "--delay", "35", product)
            window.shot("corrected-product-link")
            window.click(1127, 738)
            window.key("ctrl+s")
            corrected = saved()
            assert corrected["pricing"]["budget"]["items"]["23"]["source"]["url"] == product
            assert corrected["cost_scenarios"] == draft["cost_scenarios"]
            assert requests == [("/plumbing", None, None)]
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert saved() == draft
        server.shutdown()
        worker.join()

    # Inspect uses the same reporting currency for mixed and single prices.
    # Leave unrelated settings and the EUR base prices intact on undo.
    path = prototype(root, "price-inspect")
    with zipfile.ZipFile(path) as archive:
        files = {name: archive.read(name) for name in archive.namelist()}
    home = json.loads(files["project.json"])
    home["pricing"] = {"budget": {"exchange": b["exchange"]}}
    files["project.json"] = json.dumps(home).encode()
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(name, data)
    with editor("currency-inspect", path) as window:
        window.click(58, 312)
        xdo("keydown", "ctrl")
        window.click(64, 434)
        xdo("keyup", "ctrl")
        window.click(447, 488)
        field(183, 340, 125)
        window.key("ctrl+s")
        assert [i["price"] for i in read(path)["items"]] == [100, 100]
        window.shot("usd-batch")
        window.key("Escape")
        window.click(400, 495)
        field(183, 277, "1,250.00")
        window.key("ctrl+s")
        assert [i["price"] for i in read(path)["items"]] == [1000, 100]
        window.shot("usd-single")
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert [i["price"] for i in read(path)["items"]] == [100, 100]
        assert saved()["pricing"]["budget"]["exchange"] == b["exchange"]


def start_price_search(window, setup):
    # The provider warning wraps depending on text size. Find the
    # primary Search prices button between the filter and the footer.
    rows = [y for y in range(440, 640) if setup.getpixel((487, y)) == (30, 93, 196)]
    assert len(rows) >= 20, rows
    window.click(524, (rows[0] + rows[-1]) // 2)


def wait_for_price_batches(shop, count):
    deadline = time.monotonic() + 15
    while len(shop.requests) < count and time.monotonic() < deadline and not shop.errors:
        time.sleep(.1)
    time.sleep(.65)
    assert not shop.errors and len(shop.requests) == count, (shop.errors, len(shop.requests))


def exercise_localprices(root):
    """The provider finds links, the store confirms them, and only the user changes a price."""
    from price_fixture import PriceProvider, Search
    from unittest.mock import patch

    path = root / "automatic.oh3d"
    sp.run([binary, "example", path], check=True)

    def saved():
        with zipfile.ZipFile(path) as archive:
            return json.loads(archive.read("project.json"))

    original = saved()

    def open_search(window):
        window.click(178, 125)
        window.click(92, 668)
        window.click(341, 328)  # Shopping list
        window.click(1008, 205)  # Find with AI

    # Connect a model from within the budget. A provider rejection must
    # pause the search, even if the user spends time reading the error.
    def rejected(handler, data):
        handler.respond(400, b'{"error":{"message":"private response"}}')

    with PriceProvider() as shop, shop.configured():
        shop.market = {"country": "FR"}
        settings = {"XDG_CONFIG_HOME": str(root / "first-provider"),
                    "OH3D_LOCAL_PRICE_PORT": str(shop.server.server_port),
                    "OH3D_AI_MODEL": "", "OH3D_AI_API": "responses", "LC_MONETARY": "fr_FR.UTF-8"}
        with patch.dict(os.environ, settings), editor("price-setup", path) as window:
            open_search(window)
            window.click(538, 382)  # Connect a model
            window.click(627, 491)
            xdo("type", "--delay", "55", "fixture-chat")
            window.click(521, 661)  # Use model
            time.sleep(.6)
            window.click(487, 422)  # Only items without a price
            setup = window.shot("missing-prices")
            assert not shop.requests and not shop.hits
            with patch.object(Search, "response_turn", rejected):
                start_price_search(window, setup)
                wait_for_price_batches(shop, 1)
                time.sleep(1.25)
                window.shot("unsupported-model")
                assert len(shop.requests) == 1 and not shop.hits
            window.click(647, 322)  # Explicit retry
            wait_for_price_batches(shop, 4)
            assert len(shop.products) == 9 and not shop.hits
            assert not any(p["kind"] == "Furniture" for p in shop.products)
            window.shot("empty-results")
            window.click(640, 239)  # New search returns to setup without contacting the provider.
            window.shot("new-search")
            assert len(shop.requests) == 4 and not shop.hits
            shop.pause = True
            window.click(920, 318)  # City, provider, settings, filter, price range, Search prices
            for _ in range(5):
                window.key("Tab")
            window.shot("search-keyboard-focus")
            window.key("Return")
            wait_for_price_batches(shop, 5)
            window.shot("stop-keyboard-focus")
            window.key("space")  # Keyboard focus follows the action to Stop search.
            shop.unblock.set()
            time.sleep(.8)
            assert len(shop.requests) == 5 and not shop.hits
            window.click(867, 741)
            assert saved() == original

    with PriceProvider() as shop, shop.configured():
        settings = {"OH3D_LOCAL_PRICE_PORT": str(shop.server.server_port),
                    "OH3D_AI_API": "responses", "LC_MONETARY": "fr_FR.UTF-8"}
        with patch.dict(os.environ, settings), editor("price-discovery", path) as window:
            open_search(window)
            window.shot("discovery-settings")
            window.click(580, 318)
            xdo("type", "--delay", "65", "Belg")
            window.shot("country-filter")
            window.key("Return")
            window.click(985, 318)
            xdo("type", "--delay", "50", shop.market["city"])
            window.key("Return")
            setup = window.shot("market")
            assert not shop.requests and not shop.hits
            start_price_search(window, setup)
            wait_for_price_batches(shop, 6)
            window.move(1, 150)
            window.shot("local-offers")
            assert all("input" in request for request in shop.requests)
            assert len({json.dumps(p, sort_keys=True) for p in shop.products}) == 24
            assert shop.products[0]["kind"] in {"Door", "Window"}  # Price gaps first
            assert sorted(shop.hits) == [(slug, None, None) for slug in ["/lamp", "/rug", "/sofa", "/table"]]
            assert saved() == original
            window.click(526, 390)  # Select all, then skip the unconfirmed price
            window.click(488, 535)
            window.shot("local-selection")
            window.click(686, 390)
            window.shot("local-draft")
            assert saved() == original
            window.click(522, 201)
            window.shot("local-links")
            window.click(1122, 741)
            window.key("ctrl+s")
            result = saved()
            assert "Brussels" not in json.dumps(result) and KEY not in json.dumps(result)
            links = result["pricing"]["budget"]["items"]
            assert set(links) == {"22", "26"}, links
            for ident, slug, price in (("22", "/rug", 58.5), ("26", "/lamp", 178.5)):
                source = links[ident]["source"]
                assert source["url"] == shop.origin + slug and source["supplier"] == "Local shop"
                assert source["checked"].endswith("Z") and not source["feed"]
                assert next(i for i in read(path)["items"] if i["id"] == int(ident))["price"] == price
            assert len(shop.requests) == 6 and len(shop.hits) == 4
            prefs = json.loads((root / "config/open-home3d/settings.json").read_text())
            assert prefs["shopping_market"] == shop.market
            assert prefs["shopping_range"] == "mid-range"
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert saved() == original
            window.key("ctrl+y")
            window.key("ctrl+s")
            assert saved() == result

        # No home, settings file or dialog reopening grants consent. Use a
        # different protocol for the second session, then stop in mid-request.
        settings["OH3D_AI_API"] = "chat"
        shop.pause = True
        with patch.dict(os.environ, settings), editor("local-reopened", path) as window:
            open_search(window)
            window.move(1, 150)
            setup = window.shot("remembered-market")
            assert len(shop.requests) == 6 and len(shop.hits) == 4
            start_price_search(window, setup)
            wait_for_price_batches(shop, 7)
            assert "messages" in shop.requests[-1]
            window.shot("search-running")
            window.click(712, 238)  # Stop search
            window.shot("search-stopped")
            shop.unblock.set()
            time.sleep(.75)
            assert len(shop.requests) == 7 and len(shop.hits) == 4
            shop.products.clear()
            shop.pause = False
            window.click(680, 297)  # Resume
            wait_for_price_batches(shop, 13)
            window.shot("offers-resumed")
            assert sorted(shop.hits[4:]) == [("/sofa", None, None), ("/table", None, None)]
            assert not any(p["name"] in ("Woven rug", "Floor lamp") for p in shop.products)
            window.click(803, 298)  # Continue through all remaining products
            wait_for_price_batches(shop, 16)
            assert len(shop.products) == 33 == len({json.dumps(p, sort_keys=True) for p in shop.products})
            window.shot("all-local-prices")
            window.click(740, 389)  # Set exchange rate
            window.shot("local-exchange")
            window.click(583, 331)
            window.key("ctrl+a")
            xdo("type", "--delay", "45", "1.25")
            window.key("Return")
            window.click(652, 365)  # Save rate only and return to the same results
            window.shot("converted-offer")
            window.click(491, 441)
            window.click(652, 389)
            window.shot("local-unsaved")
            assert len(shop.requests) == 16
            window.click(867, 740)  # Cancel
            window.key("ctrl+s")
            assert saved() == result


def exercise_priceranges(root):
    """Review sourced options and save a different price range for each product."""
    from price_fixture import PriceProvider
    from unittest.mock import patch

    path = root / "ranges.oh3d"
    sp.run([binary, "example", path], check=True)

    def saved():
        with zipfile.ZipFile(path) as archive:
            return json.loads(archive.read("project.json"))

    original = saved()
    prefs = root / "config/open-home3d/settings.json"

    def open_form(window):
        window.click(178, 125)
        window.click(92, 668)
        window.click(342, 406)  # Supplier prices
        window.click(554, 296)  # Find with AI

    with PriceProvider() as shop, shop.configured():
        shop.market = {"country": "FR"}
        settings = {"OH3D_LOCAL_PRICE_PORT": str(shop.server.server_port),
                    "OH3D_AI_API": "responses", "LC_MONETARY": "fr_FR.UTF-8"}
        with patch.dict(os.environ, settings), editor("price-ranges", path) as window:
            open_form(window)
            window.shot("range-default")
            tiers = ["entry-level", "mid-range", "premium"]
            for i, (name, pages) in enumerate((
                ("entry-level", ["rug-basic", "lamp-basic"]),
                ("premium", ["rug-wool", "sofa-oak"]),
                ("compare-all", ["rug-basic", "rug", "rug-wool", "sofa", "sofa-oak",
                                "table", "lamp-basic", "lamp"]),
            )):
                shop.tiers = tiers if name == "compare-all" else [name]
                window.click(920, 318)  # City, provider, settings, filter, then the dropdown.
                xdo("key", "--delay", "220", "Tab", "Tab", "Tab", "Tab", "space")
                if i == 0:
                    window.shot("range-dropdown")
                position = [*tiers, "compare-all"].index(name)
                xdo("key", "--delay", "220", *(["Down"] * (position + 1)), "Return")
                time.sleep(.5)
                window.move(1, 150)
                setup = window.shot(name + "-setup")
                assert len(shop.requests) == i * 6 and not shop.hits
                start_price_search(window, setup)
                wait_for_price_batches(shop, (i + 1) * 6)
                window.move(1, 150)
                window.shot(name + "-offers")
                assert sorted(shop.hits) == sorted(("/" + slug, None, None) for slug in pages), shop.hits
                assert json.loads(prefs.read_text())["shopping_range"] == name
                assert saved() == original
                if name != "compare-all":
                    window.click(640, 239)  # New search
                    shop.hits.clear()
            window.click(488, 443)  # Start by checking the mid-range rug.
            window.click(499, 477)  # Entry-level replaces the rug, clearing its check.
            window.click(488, 443)  # Confirm the new rug.
            window.click(949, 598)  # Premium sofa
            window.click(489, 604)  # No entry-level sofa. The disabled option cannot replace it.
            window.click(488, 565)
            window.move(1, 150)
            window.shot("mixed-ranges")
            window.click(680, 390)  # Use only the selected prices
            window.shot("mixed-draft")
            assert saved() == original
            assert len(shop.requests) == 18
            window.click(1122, 741)
            window.key("ctrl+s")
            result = saved()
            assert "compare-all" not in json.dumps(result) and KEY not in json.dumps(result)
            links = result["pricing"]["budget"]["items"]
            assert set(links) == {"22", "23"}, links
            for ident, slug, supplier, price in (("22", "/rug-basic", "Home Basics", 34.95),
                                                ("23", "/sofa-oak", "Atelier Oak", 925.)):
                source = links[ident]["source"]
                assert source["url"] == shop.origin + slug and source["supplier"] == supplier
                assert source["checked"].endswith("Z") and not source["feed"]
                assert next(i for i in read(path)["items"] if i["id"] == int(ident))["price"] == price
            window.key("ctrl+z")
            window.key("ctrl+s")
            assert saved() == original
            window.key("ctrl+y")
            window.key("ctrl+s")
            assert saved() == result

        # Reopening with a different protocol still needs an explicit click.
        settings["OH3D_AI_API"] = "chat"
        with patch.dict(os.environ, settings), editor("ranges-reopened", path) as window:
            window.click(178, 125)
            window.click(92, 668)
            window.click(341, 328)  # Shopping list now has two linked items.
            window.click(1008, 205)
            window.shot("remembered-range")
            xdo("windowsize", window.id, 670, 500)
            def search_rows(image):
                return [y for y in range(285, 395) if image.getpixel((44, y)) == (30, 93, 196)]

            setup = window.wait_for("remembered-range-compact",
                                    lambda image: image.size == (670, 500) and bool(search_rows(image)))
            assert len(shop.requests) == 18
            shop.hits.clear()
            rows = search_rows(setup)
            assert len(rows) >= 29, rows  # Search prices must fit above the sticky footer.
            window.click(76, (rows[0] + rows[-1]) // 2)
            wait_for_price_batches(shop, 24)
            assert all("messages" in request for request in shop.requests[-6:])
            assert sorted(shop.hits) == [(slug, None, None) for slug in ["/lamp", "/lamp-basic", "/table"]]
            window.click(191, 162)  # New search
            window.click(450, 182)  # City
            shop.hits.clear()
            shop.tiers = ["entry-level"]
            xdo("key", "--delay", "220", "Tab", "Tab", "Tab", "Tab", "space", "Down", "Return", "Tab")
            time.sleep(.5)
            window.shot("compact-range-keyboard")
            assert len(shop.requests) == 24 and not shop.hits
            window.key("Return")  # Focus returned to the picker, then Tab reached Search prices.
            wait_for_price_batches(shop, 30)
            assert shop.hits == [("/lamp-basic", None, None)]
            assert json.loads(prefs.read_text())["shopping_range"] == "entry-level"
            assert saved() == result


def exercise_support(root):
    path = root / "support.oh3d"
    sp.run([binary, "example", path], check=True)

    def piece(kind):
        return next(i for i in read(path)["items"] if i["kind"] == kind)

    with editor("support", path) as window:
        for i, (name, kind, base, x, y) in enumerate([
            ("Laptop", "laptop", "coffee", 1062, 443),
            ("Kettle", "kettle", "counter", 476, 646),
            ("Dome pendant", "pendant", None, 409, 574),
        ]):
            if i:
                window.click(44, 125)
            window.click(103, 213)
            window.key("ctrl+a")
            xdo("type", "--delay", "45", name)
            time.sleep(.45)
            window.click(63, 317)
            window.click(x, y)
            window.key("ctrl+s")
            window.shot("support-" + kind)
            item = piece(kind)
            if base:
                table = min((i for i in read(path)["items"] if i["kind"] == base),
                            key=lambda support: math.dist(item["pos"], support["pos"]))
                assert item["elevation"] == table["height"] + table["elevation"], item
                assert math.dist(item["pos"], table["pos"]) < 200, item
            else:
                assert item["height"] + item["elevation"] == 2650, item
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert all(i["kind"] != "pendant" for i in read(path)["items"])


def exercise_cabinet(root):
    path = root / "cabinet.oh3d"
    sp.run([binary, "example", path], check=True)

    def wardrobe():
        return next(i for i in read(path)["items"] if i["kind"] == "wardrobe")

    before = wardrobe()
    with editor("cabinet", path) as window:
        window.key("ctrl+f")
        xdo("type", "--delay", "35", "Wardrobe")
        time.sleep(.4)
        window.key("Return")
        window.click(92, 481)
        window.click(20, 513)
        window.click(36, 715)
        window.key("ctrl+s")
        inner = wardrobe()["construction"]
        assert inner["type"] == "cabinet" and not inner["show_doors"], inner
        assert [b["rail"] for b in inner["bays"]] == [False, True, True], inner
        window.shot("cabinet-open")
        window.click(79, 833)
        window.key("ctrl+s")
        assert not any(b["rail"] for b in wardrobe()["construction"]["bays"])
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert wardrobe()["construction"] == inner
        for _ in range(3):
            window.key("ctrl+z")
        window.key("ctrl+s")
        assert wardrobe() == before


def exercise_inspector(root):
    """Direct edits, swatches and imported textures all follow the chosen room face."""
    path = prototype(root, "ceiling")
    src = root / "overhead.png"
    Image.new("RGB", (37, 29), (213, 232, 241)).save(src)

    def room():
        return next(r for r in read(path)["rooms"] if r["name"] == "Living room")

    def save():
        window.key("ctrl+s")
        return room()

    initial = room()
    with editor("inspector", path) as window:
        window.click(442, 440)
        window.click(176, 463)  # Ceiling
        window.click(112, 562)
        painted = save()
        assert painted == {**initial, "ceiling": {**initial["ceiling"], "color": [64, 102, 155]}}
        window.shot("ceiling-painted")
        window.click(89, 632)  # Saved finishes
        window.click(96, 666)
        assert save() == painted
        with zipfile.ZipFile(path) as data:
            swatch, = json.loads(data.read("project.json"))["swatches"]
            assert swatch["surface"] == painted["ceiling"]
        window.click(140, 529)
        assert save()["ceiling"] != painted["ceiling"]
        window.click(89, 632)
        window.shot("ceiling-swatches")
        window.click(112, 712)
        assert save() == painted
        window.click(149, 632)
        choose_path(window, src, "ceiling-texture")
        textured = save()
        assert textured["surface"] == initial["surface"]
        assert textured["ceiling"]["texture"]
        window.key("ctrl+z")
        assert save() == painted
        window.click(56, 463)  # Floor
        window.click(141, 529)
        result = save()
        assert result["ceiling"] == painted["ceiling"]
        assert result["surface"] != painted["surface"]
        window.key("ctrl+z")
        assert save() == painted
        window.shot("floor-restored")

    # The pinned Actions menu must keep the selection and affect only its members.
    path = prototype(root, "action-menu")
    with editor("actions", path) as window:
        def saved():
            window.key("ctrl+s")
            with zipfile.ZipFile(path) as data:
                return json.loads(data.read("project.json"))

        def invoke(y):
            window.click(211, 178)
            window.click(216, y)
            return saved()

        window.click(53, 307)
        window.click(407, 488)
        original, = saved()["levels"][0]["items"]
        duplicate = invoke(251)
        first, second = duplicate["levels"][0]["items"]
        assert first == original and second["id"] != original["id"]
        rotated = invoke(286)
        first, turned = rotated["levels"][0]["items"]
        assert first == original and turned["id"] == second["id"]
        assert (turned["angle"] - second["angle"]) % 360 == 90
        preset = invoke(323)
        stored, = preset["custom"]
        assert stored["angle"] == 0 and stored["surface"] == turned["surface"]
        assert preset["levels"] == rotated["levels"]
        assert invoke(373)["levels"][0]["items"] == [original]
        window.key("ctrl+z")
        assert saved() == preset
        window.shot("actions-reverted")
        window.click(416, 471)
        window.key("h")
        window.click(173, 125)
        hidden = saved()["levels"][0]["items"]
        assert [item["id"] for item in hidden if item.get("hidden")] == [turned["id"]]
        window.click(84, 500)
        window.shot("project-restore")
        window.click(129, 589)
        assert saved() == preset


def exercise_finishes(root):
    path = root / "finishes.oh3d"
    sp.run([binary, "example", path, "--prototype"], check=True)

    def partition():
        return next(w for w in read(path)["walls"] if w["id"] == 8)

    before = partition()
    with editor("finishes", path) as window:
        window.click(581, 445)
        window.click(89, 532)
        window.click(89, 606)  # Left viewed from the start of this wall
        window.click(111, 651)
        window.key("ctrl+s")
        blue = {**before, "left": {"color": [64, 102, 155], "finish": "matte"}}
        assert partition() == blue, partition()
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert partition() == before
        window.key("ctrl+y")
        window.click(142, 532)
        window.click(142, 642)
        window.click(141, 618)
        window.shot("partition")
        window.key("ctrl+s")
        both = partition()
        assert "right" in both and both["right"] != both["left"], both
        assert {k: v for k, v in both.items() if k != "right"} == blue
        window.click(202, 532)  # Room > Bedroom
        window.click(142, 678)
        window.click(142, 618)  # Terracotta on this stretch only
        window.key("ctrl+s")
        rooms = {r["name"]: r for r in read(path)["rooms"]}
        assert rooms["Bedroom"]["wall_finishes"]["8"]["color"] != both["left"]["color"]
        assert "wall_finishes" not in rooms["Living room"]
        assert partition() == both
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert all("wall_finishes" not in r for r in read(path)["rooms"])
        verify_project(path, 0)


def exercise_trim(root):
    path = prototype(root, "trim")
    def boards():
        return next(w for w in read(path)["walls"] if w["id"] == 8).get("baseboards")

    def scroll(window):
        window.move(105, 788)
        xdo("click", "--repeat", "6", "5")
        time.sleep(.8)

    with editor("trim", path) as window:
        window.click(581, 445)
        scroll(window)
        window.click(85, 698)
        scroll(window)
        window.shot("trim-before")
        window.click(179, 445)
        window.key("ctrl+a")
        xdo("type", "--delay", "45", "850")
        window.key("Return")
        window.click(105, 764)
        window.key("ctrl+s")
        saved = boards()
        assert saved["left"] == saved["right"] and saved["left"]["height"] == 850, saved
        window.shot("trim-panel")
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert boards()["left"]["height"] == 850 and boards()["right"]["height"] == 84
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert boards() == saved
        window.click(108, 798)
        window.key("ctrl+s")
        assert boards() is None, boards()
        verify_project(path, 0)


def exercise_surfaces(root):
    path = prototype(root, "surface")
    def floor():
        return next(r for r in read(path)["rooms"] if r["name"] == "Living room")["surface"]

    default = floor()
    with editor("surface", path) as window:
        window.click(442, 440)
        window.click(71, 594)
        before = window.shot("surface-default")
        for y, value in [(628, 18), (662, 45), (696, 90), (730, 25)]:
            window.click(186, y)
            window.key("ctrl+a")
            xdo("type", "--delay", "45", str(value))
            window.key("Return")
        changed = window.shot("surface-custom")
        window.key("ctrl+s")
        saved = floor()
        assert saved == {**default, "optics":{"roughness":46, "metallic":115},
                         "mapping":{"angle":90, "offset":[.25, 0], "scale":1}}, saved
        diff = ImageChops.difference(changed, before).crop((850, 150, 1438, 866))
        assert sum(ImageStat.Stat(diff).mean) > .3, "The material must also change in 3D"
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert floor()["mapping"]["offset"] == [0, 0]
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert floor() == saved
    with editor("surface-reopen", path) as window:
        window.click(442, 440)
        window.click(71, 594)
        window.shot("surface-reopened")
        window.click(112, 798)
        window.key("ctrl+s")
        assert floor() == default, floor()


def exercise_maps(root):
    """Layer independently sized material maps, change the colour and reopen."""
    import hashlib
    path = prototype(root, "layers")

    def floor():
        return next(r for r in read(path)["rooms"] if r["name"] == "Living room")["surface"]

    def show(window):
        window.click(442, 440)
        window.click(71, 594)
        window.click(75, 797)
        window.move(156, 625)
        xdo("click", "--repeat", 10, "--delay", 80, 5)
        time.sleep(.8)

    layers = {}
    with editor("maps", path) as window:
        show(window)
        before = window.shot("maps-before")
        for i, (name, y, colour) in enumerate([
            ("normal", 528, (137, 186, 239)), ("orm", 561, (255, 170, 81)),
            ("emissive", 594, (150, 18, 60)), ("texture", 495, (28, 33, 72))
        ]):
            src = root / (name + ".png")
            Image.new("RGB", (10+i*7, 17+i*3), colour).save(src)
            key = hashlib.sha256(src.read_bytes()).hexdigest()
            window.click(89, y)
            window.click(619, 589)
            window.key("ctrl+a")
            xdo("type", "--delay", "14", str(src))
            window.key("Return")
            window.key("ctrl+s")
            if name == "texture":
                assert floor()["texture"] == key, floor()
            else:
                layers[name] = key
            assert floor()["maps"] == layers, floor()
            with zipfile.ZipFile(path) as archive:
                assert archive.read("assets/"+key) == src.read_bytes()
            src.rename(src.with_suffix(".offline"))
        after = window.shot("maps-all")
        diff = ImageChops.difference(after, before).crop((850, 150, 1438, 866))
        assert sum(ImageStat.Stat(diff).mean) > 3, "The material must change in 3D"
        saved = floor()
        window.click(180, 528)
        window.key("ctrl+s")
        assert "normal" not in floor()["maps"] and floor()["texture"] == saved["texture"]
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert floor() == saved
    with editor("maps-reopen", path) as window:
        show(window)
        window.move(1, 150)
        time.sleep(.6)
        reopened = window.shot("maps-reopened")
        diff = ImageChops.difference(reopened, after).crop((850, 150, 1438, 866))
        assert sum(ImageStat.Stat(diff).mean) < 3, ImageStat.Stat(diff).mean
        window.click(185, 428)
        window.key("ctrl+s")
        assert floor().get("texture") is None and floor()["maps"] == layers, floor()
        verify_project(path, 0)


def exercise_styles(root):
    """Sample a palette, compare options, store two layouts and travel in history."""
    path = root / "styles.oh3d"
    photo = Path(__file__).resolve().parents[1] / "docs/images/willow.png"
    reference = root / "style-reference.oh3d"
    sp.run([binary, "example", path], check=True)
    sp.run([binary, "style", path, "--room", "20", "--style", "industrial",
            "--photo", photo, "--project", reference], check=True)
    original = read(path)
    with editor("styles", path) as window:
        # Each choice can trigger a scene rebuild. Wait for the visible
        # result before sending the next click on a busy software adapter.
        def can_apply(image):
            r, _, b = image.getpixel((17, 229))
            return b > r + 100

        def swatches(image, x, spacing):
            return len({image.getpixel((x + i*spacing, 350)) for i in range(7)})

        window.key("ctrl+shift+l")
        window.wait_for("style-ready", can_apply)
        window.click(236, 153)
        window.wait_for("style-rooms", lambda im: min(im.getpixel((17, 229))) > 240)
        window.click(102, 263)  # Bedroom only
        window.wait_for("style-bedroom", lambda im: can_apply(im) and
                        im.crop((120, 145, 190, 161)).getextrema()[0][0] < 130)
        window.click(236, 278)
        # Industrial is the second row in the menu, with seven colour chips.
        window.wait_for("style-presets", lambda im: swatches(im, 26, 13) == 7)
        window.click(151, 352)
        window.wait_for("style-industrial", lambda im: can_apply(im) and swatches(im, 26, 13) < 7 and
                        im.getpixel((145, 398))[1] < 170)  # Brick wall sample
        window.click(98, 313)
        window.wait_file_field("style-picker")
        window.key("Escape")  # Closing the image picker leaves the preview up
        window.wait_for("style-dismissed", can_apply)
        window.click(98, 313)
        window.wait_file_field("style-reopened")
        window.click(615, 591)
        xdo("type", "--delay", "19", str(photo))
        window.key("Return")
        window.wait_for("style-palette", lambda im: can_apply(im) and swatches(im, 26, 31) >= 5)
        window.click(17, 745)  # Keep both layouts
        window.wait_for("style-keep", lambda im: im.crop((14, 739, 25, 753)).getextrema()[0][0] < 130)
        window.click(43, 189)  # Compare original
        window.wait_for("style-original", lambda im: not can_apply(im))
        window.click(35, 229)  # Disabled while viewing original
        assert read(path) == original
        window.click(118, 189)
        window.wait_for("style-compare", can_apply)
        window.click(35, 229)
        window.wait_for("style-applied", lambda im: not can_apply(im))
        window.key("ctrl+s")
        saved = read(path)
        edited = read(path)
        bed = next(r for r in edited["rooms"] if r["id"] == 20)
        layouts = bed.pop("layouts")
        assert [x["name"] for x in layouts] == ["Original", "Industrial"]
        assert layouts[0]["walls"] != layouts[1]["walls"]
        assert edited == read(reference)
        with zipfile.ZipFile(path) as archive:
            assert not any(name.startswith("assets/") for name in archive.namelist())
            assert b"willow.png" not in archive.read("project.json")
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == original
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(path) == saved
        window.key("ctrl+shift+l")
        window.key("Escape")
        window.key("ctrl+s")
        assert read(path) == saved


def exercise_layouts(root):
    """Choose one of five local alternatives, switch back to current, then commit."""
    path = prototype(root, "layouts")
    original = read(path)
    plan = (355, 390, 630, 620)
    with Provider() as provider, provider.configured(), editor("layouts", path) as window:
        window.click(1171, 26)
        submit_chat(window, "layout")
        window.wait_for("layout-ready",chat_preview)
        window.click(341,125)
        time.sleep(.6)
        window.move(1, 150)
        first = window.shot("layout-choices")
        window.click(81, 314)  # Current
        window.move(1, 150)
        current = window.shot("layout-current")
        assert sum(ImageStat.Stat(ImageChops.difference(first, current).crop(plan)).mean) > 10
        window.click(43, 186)  # Disabled while viewing the original
        window.click(298, 587)  # Option 5
        window.move(1, 150)
        fifth = window.shot("layout-chosen")
        assert sum(ImageStat.Stat(ImageChops.difference(first, fifth).crop(plan)).mean) > 10
        assert read(path) == original
        window.click(43, 161)
        window.key("ctrl+s")
        chosen = read(path)
        assert len(chosen["items"]) >= 3
        assert chosen["walls"] == original["walls"]
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == original
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(path) == chosen
        saved, = [r["layouts"] for r in chosen["rooms"] if "layouts" in r]
        assert len(saved) == 6 and not saved[0]["items"]
        assert saved[5]["items"] == chosen["items"]
    with editor("reopen-layouts", path) as window:
        window.key("ctrl+l")
        plain = window.shot("saved-layouts")
        window.click(222, 331)  # Before changes
        empty = window.shot("before-layouts")
        assert sum(ImageStat.Stat(ImageChops.difference(empty, plain).crop(plan)).mean) > 10
        window.click(128, 840)  # Remove in the draft
        window.key("Escape")
        window.key("ctrl+s")
        assert read(path) == chosen
        window.key("ctrl+l")
        window.click(209, 458)  # Option 2
        window.shot("layout-two")
        window.click(115, 810)
        xdo("key", "ctrl+a")
        xdo("type", "--delay", "45", "Reading corner")
        window.key("Return")
        window.shot("layout-renamed")
        window.click(52, 191)
        window.key("ctrl+s")
        changed = read(path)
        assert changed["items"] == saved[2]["items"]
        kept, = [r["layouts"] for r in changed["rooms"] if "layouts" in r]
        assert kept[2]["name"] == "Reading corner"
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path) == chosen
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(path) == changed
    verify_project(path, 0)


def scan_fixture(root, light):
    from PIL import ImageDraw
    path = root / "traced.oh3d"
    sp.run([binary, "example", path, "--blank"], check=True)
    sheet = Image.new("RGBA", (1000, 500), (0, 0, 0, 0) if light else "white")
    ink = ImageDraw.Draw(sheet)
    # 10 mm per pixel, an unmarked 900 mm gap and a 1500 mm window rail.
    for x, y, w, h in [(20,20,70,12), (240,20,516,12), (90,25,150,2),
                       (20,332,736,12), (20,20,12,324), (744,20,12,324),
                       (432,20,12,117), (432,227,12,117), (440,137,2,68)]:
        ink.rectangle((x+110, y+60, x+w+109, y+h+59), fill="white" if light else "#161616")
    image = root / "scan.png"
    sheet.save(image)
    return path, image


def load_scan(window, image):
    window.click(210, 26)
    window.click(309, 307)
    window.click(618, 574)
    xdo("type", "--delay", "20", str(image))
    window.key("Return")
    window.move(130, 777)
    xdo("click", "--repeat", 14, "--delay", 75, 5)
    time.sleep(.8)


def exercise_ink(root):
    """Check that the line-colour override affects preview and preserves white CAD lines."""
    path, image = scan_fixture(root, True)
    with editor("ink", path) as window:
        load_scan(window, image)
        window.click(19, 619)
        window.click(54, 652)
        window.move(119, 750)
        xdo("click", "--repeat", 14, "--delay", 80, 5)
        time.sleep(.9)
        region = (286, 192, 800, 809)
        automatic = window.shot("ink-automatic").crop(region)
        window.click(190, 578)
        window.click(148, 651)  # Dark lines
        dark = window.shot("ink-dark").crop(region)
        window.click(190, 578)
        window.click(145, 687)  # Light lines
        light = window.shot("ink-light").crop(region)
        # Count wall pixels darker than the grid. Blank space occupies
        # most of the canvas and would dilute a whole-image average.
        assert ImageChops.difference(automatic, light).getbbox() is None
        assert sum(light.convert("L").histogram()[:190]) > 4000
        assert sum(dark.convert("L").histogram()[:190]) == 0
        window.click(69, 744)
        time.sleep(.8)
        window.shot("ink-review")
        window.click(46, 218)
        window.key("ctrl+s")
        level = read(path)
        assert len(level["walls"]) == 5 and len(level["rooms"]) == 2
        cuts = {o["kind"]: o["width"] for w in level["walls"] for o in w["openings"]}
        assert cuts == {"door": 900, "window": 1500}, cuts
        with zipfile.ZipFile(path) as data:
            assert data.read("assets/" + level["blueprint"]["asset"]) == image.read_bytes()


def exercise_blueprint(root):
    """Trace the calibration fixture from raster ink, then undo and reopen it."""
    guarded = root / "manual"
    guarded.mkdir()
    path, image = scan_fixture(guarded, False)
    with editor("corrected-scan", path) as window:
        def save():
            window.key("ctrl+s")
            return read(path)

        load_scan(window, image)
        original = save()
        window.click(200, 421)  # Percentage input must accept fractional precision.
        xdo("key", "ctrl+a")
        xdo("type", "--delay", "60", "37.25")
        window.key("Return")
        assert math.isclose(save()["blueprint"]["opacity"], .3725, abs_tol=1e-6)
        window.key("ctrl+z")
        assert save() == original

        # A layer lock blocks editing. Hiding the drawing still permits
        # measuring a known span on the underlying plan.
        window.key("Escape")
        window.click(225, 470)  # Lock blueprint
        locked = save()
        assert locked["layers"][3]["locked"]
        window.click(96, 602)
        window.shot("blueprint-locked")
        window.drag(170, 395, 45, 0)
        assert save() == locked
        window.click(47, 280)  # Unlock
        assert save() == original
        window.key("Escape")
        window.click(185, 470)  # Hide blueprint
        hidden = save()
        assert hidden["layers"][3]["hidden"]
        window.click(96, 602)
        window.click(81, 487)  # Calibrate
        window.click(450, 476)
        window.click(580, 476)
        window.click(53, 556)  # Set scale
        scaled = save()
        assert math.isclose(scaled["blueprint"]["width"], 3600., abs_tol=1.)
        assert scaled["layers"] == hidden["layers"]
        window.key("ctrl+z")
        assert save() == hidden
        window.click(57, 256)  # Show blueprint
        assert save() == original

        window.click(92, 686)
        time.sleep(.8)
        window.click(19, 304)  # Correct a candidate before opening inference.
        window.move(1, 150)
        time.sleep(.45)
        corrected = window.shot("gaps-corrected")
        window.click(106, 250)  # Rescanning would discard the correction.
        window.move(1, 150)
        time.sleep(.8)
        kept = window.shot("gaps-protected")
        assert not ImageChops.difference(corrected, kept).crop((0, 115, 290, 440)).getbbox()
        window.click(115, 218)
        window.key("ctrl+s")
        assert read(path)["blueprint"] and not read(path)["walls"]

    path, image = scan_fixture(root, False)
    with editor("blueprint", path) as window:
        load_scan(window, image)
        window.shot("scan-loaded")
        window.click(92, 686)
        time.sleep(.8)
        first = window.shot("gaps-open")
        window.click(106, 250)  # Find doors and windows from the first review
        time.sleep(.8)
        initial = window.shot("traced")
        assert not read(path)["walls"]
        assert ImageChops.difference(first, initial).crop((878, 210, 1400, 770)).getbbox()
        window.click(19, 317)  # Temporarily omit the partition
        removed = window.shot("traced-removed")
        region = (578, 420, 645, 585)
        assert sum(ImageStat.Stat(ImageChops.difference(initial, removed).crop(region)).mean) > 10
        window.click(19, 317)
        window.click(35, 352)  # Suppress the door cut
        window.move(1, 150)
        time.sleep(.45)
        closed = window.shot("traced-closed")
        assert sum(ImageStat.Stat(ImageChops.difference(initial, closed).crop(region)).mean) > 1
        window.click(35, 352)
        window.click(284, 317)
        details = window.shot("traced-measurements")
        assert sum(ImageStat.Stat(ImageChops.difference(initial, details).crop((10, 342, 293, 664))).mean) > 4
        window.click(284, 317)
        window.drag(1020, 382, 120, 45)
        rotated = window.shot("traced-rotated")
        assert sum(ImageStat.Stat(ImageChops.difference(initial, rotated).crop((880,220,1400,800))).mean) > 10
        window.click(46, 218)  # Apply just once
        window.key("ctrl+z")
        window.key("ctrl+s")
        empty = read(path)
        assert empty["blueprint"] and not empty["walls"] and not empty["rooms"]
        window.key("ctrl+y")
        window.key("ctrl+s")
        level = read(path)
        assert len(level["walls"]) == 5 and len(level["rooms"]) == 2
        cuts = {o["kind"]: o["width"] for w in level["walls"] for o in w["openings"]}
        assert cuts == {"door": 900, "window": 1500}, cuts
    with editor("reopen-traced", path) as window:
        window.shot("traced-reopened")
        assert read(path) == level


def exercise_pages(root):
    """Select PDF pages, crop and straighten one with the mouse, then restore it offline."""
    rowan = root / "paper-source.oh3d"
    pdf = root / "source-book.pdf"
    path = root / "paper.oh3d"
    sp.run([binary, "example", rowan, "--townhouse"], check=True)
    sp.run([binary, "export", rowan, pdf, "--all", "--view", "set", "--fit"], check=True)
    sp.run([binary, "example", path, "--blank"], check=True)
    with editor("paper", path) as window:
        window.click(210, 26)
        window.click(309, 307)
        window.click(618, 574)
        xdo("type", "--delay", "18", str(pdf))
        # The page field only exists once the last character of .pdf
        # reaches the editor. Wait for its page number before clicking.
        deadline = time.monotonic() + 5
        while True:
            page = window.shot("choose-page").crop((675, 619, 706, 640)).convert("L")
            if sum(page.histogram()[:115]) >= 5:
                break
            if time.monotonic() >= deadline:
                raise AssertionError("The PDF page number did not appear")
            time.sleep(.12)
        window.click(688, 630)
        xdo("key", "ctrl+a", "2")
        time.sleep(.25)
        window.click(560, 667)
        time.sleep(.55)
        window.shot("second-plan")
        window.key("ctrl+s")
        second = read(path)["blueprint"]
        assert second["pdf"] == {"page": 2, "pages": 9}, second
        pdf.rename(root / "moved-book.pdf")
        window.click(69, 256)
        xdo("key", "ctrl+a", "3", "Return")
        time.sleep(.3)
        window.click(140, 256)
        time.sleep(.45)
        window.shot("third-plan")
        window.key("ctrl+s")
        third = read(path)["blueprint"]
        assert third["pdf"]["page"] == 3 and third["asset"] != second["asset"], third
        assert third["original"] == second["original"]
        window.click(104, 288)
        window.shot("adjust-page")
        window.drag(454, 228, 134, 64)
        window.drag(985, 228, -134, 64)
        window.drag(985, 604, -134, -80)
        window.drag(454, 604, 134, -80)
        window.shot("page-handles")
        window.click(666, 681)
        xdo("key", "ctrl+a", "8", "0", "0", "0", "Return")
        time.sleep(.35)
        window.click(501, 743)
        time.sleep(1.1)
        window.shot("straightened-plan")
        window.key("ctrl+s")
        fixed = read(path)["blueprint"]
        assert fixed["width"] == 8000, fixed
        assert fixed["correction"]["source"] == third["asset"]
        corners = fixed["correction"]["corners"]
        for (x, y), (a, b) in zip(corners, [(.25,.17),(.75,.17),(.75,.79),(.25,.79)]):
            assert abs(x-a) < .02 and abs(y-b) < .02, corners
        window.key("ctrl+z")
        window.key("ctrl+s")
        assert read(path)["blueprint"] == third
        window.key("ctrl+y")
        window.key("ctrl+s")
        assert read(path)["blueprint"] == fixed
    with editor("reopen-page", path) as window:
        window.click(170, 127)
        window.click(98, 602)  # Edit the blueprint on this level
        window.shot("corrected-reopen")
        window.click(105, 289)
        xdo("windowsize", window.id, 860, 550)
        time.sleep(.8)
        assert window.shot("page-compact").size == (860, 550)
        window.key("Escape")
        xdo("windowsize", window.id, 1440, 900)
        time.sleep(.8)
        window.click(110, 322)
        window.key("ctrl+s")
        assert read(path)["blueprint"] == third


def exercise_help(root):
    """The guide must be usable and dismissible in a small translated window."""
    path = root / "guide.oh3d"
    sp.run([binary, "example", path], check=True)
    before = path.read_bytes()
    lang = os.environ.get("OH3D_LANG", "en")
    region = (165, 165, 690, 415)

    def delta(a, b):
        return sum(ImageStat.Stat(ImageChops.difference(a, b).crop(region)).mean)

    try:
        os.environ["OH3D_LANG"] = "de"
        with editor("help", path) as window:
            xdo("windowsize", window.id, 860, 550)
            time.sleep(1)
            home = window.shot("help-start")
            window.key("F1")
            # A software renderer may take another frame to draw the new
            # overlay after a resize. Wait for the same visual threshold.
            guide = window.wait_for("help-guide", lambda im: delta(home, im) > 40)
            window.key("Next")
            assert delta(guide, window.shot("help-page")) > 18
            window.key("Prior")
            assert delta(guide, window.shot("help-top")) < 3
            # Find Möbel without typing a diacritic and search both tabs.
            xdo("type", "--delay", "65", "mobel")
            time.sleep(.65)
            furniture = window.shot("help-accent")
            assert delta(guide, furniture) > 15
            window.key("ctrl+a")
            xdo("type", "--delay", "65", "PDF")
            time.sleep(.65)
            sheet = window.shot("help-pdf")
            assert delta(furniture, sheet) > 12
            window.key("ctrl+a")
            xdo("type", "--delay", "65", "no-result-here")
            time.sleep(.65)
            empty = window.shot("help-empty")
            assert delta(sheet, empty) > 12
            window.key("ctrl+a")
            xdo("type", "--delay", "65", "Websuche")
            window.wait_for("help-web-search", lambda im: delta(empty, im) > 8)
            window.key("ctrl+a")
            window.key("BackSpace")
            assert delta(guide, window.shot("help-cleared")) < 3
            window.click(265, 115)
            shortcuts = window.shot("help-keys")
            assert delta(guide, shortcuts) > 18
            window.key("Next")
            assert delta(shortcuts, window.shot("help-more-keys")) > 10
            window.key("ctrl+f")
            xdo("type", "--delay", "60", "PDF")
            time.sleep(.6)
            assert delta(sheet, window.shot("help-from-keys")) < 3
            window.move(1, 150)
            window.key("Escape")
            assert delta(home, window.shot("help-close")) < 3
            window.key("F1")
            window.key("F1")
            assert delta(home, window.shot("help-toggle")) < 3
            assert path.read_bytes() == before
    finally:
        os.environ["OH3D_LANG"] = lang


def exercise_locale(root):
    lang = os.environ.get("OH3D_LANG", "en")
    try:
        for code, name, query in [("fr", "french", "canap"), ("de_CH.UTF-8", "german", "loungesofa"),
                                  ("es-MX", "spanish", "sofa de salon")]:
            path = root / (name + ".oh3d")
            sp.run([binary, "example", path], check=True)
            before = read(path)
            os.environ["OH3D_LANG"] = code
            with Provider() as provider, provider.configured(), editor("locale-" + name, path) as window:
                window.shot(name + "-home")
                window.click(1140, 26)
                window.shot(name + "-assistant")
                submit_chat(window,"move sofa")
                window.wait_for(name + "-proposal",chat_preview)
                assert read(path) == before
                window.click(52, 160)
                window.key("ctrl+s")
                changed = read(path)
                edit, = [(a,b) for a,b in zip(before["items"],changed["items"]) if a != b]
                sofa, moved = edit
                assert sofa["kind"] == "sofa" and moved["pos"][0] == sofa["pos"][0] + 100
                window.key("ctrl+z")
                window.key("ctrl+s")
                assert read(path) == before
                window.key("ctrl+f")
                xdo("type", "--delay", "60", query)
                window.shot(name + "-search")
                window.key("Return")
                window.shot(name + "-inspect")
                window.key("Right")
                window.key("ctrl+s")
                after = read(path)
                edit, = [(a,b) for a,b in zip(before["items"],after["items"]) if a != b]
                sofa, moved = edit
                assert sofa["kind"] == "sofa" and sofa["name"] == moved["name"]
                assert sofa["pos"][0] + 10 == moved["pos"][0]
                xdo("windowsize", window.id, 860, 550)
                time.sleep(.75)
                assert window.shot(name + "-compact").size == (860, 550)
                window.key("ctrl+k")
                window.shot(name + "-insert")
                window.key("Escape")
                window.key("ctrl+s")
                assert read(path) == after
    finally:
        os.environ["OH3D_LANG"] = lang


with tempfile.TemporaryDirectory() as tmp:
    if args.cold:
        os.environ["XDG_CACHE_HOME"] = str(Path(tmp) / "cache")
        os.environ.setdefault("OH3D_SETTLE", "7")
    for test in tests:
        if "all" not in selected and test not in selected:
            continue
        # A combined run must have the same inputs as --test NAME. In
        # particular, two different scans both create a new traced.oh3d.
        with tempfile.TemporaryDirectory() as case:
            root = Path(case)
            os.environ["XDG_RUNTIME_DIR"] = case
            os.environ["XDG_STATE_HOME"] = str(root / "state")
            os.environ["XDG_CONFIG_HOME"] = str(root / "config")
            os.environ["XDG_DATA_HOME"] = str(root / "data")
            clear_provider()
            if test == "example":
                exercise_example()
            else:
                globals()["exercise_"+test](root)
        print(test, "passed", flush=True)
