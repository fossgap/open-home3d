#!/usr/bin/env python3
"""Measure tracing on a two-room scan at every rotation from 0 to 90°."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile
import zipfile

from PIL import Image, ImageDraw


def plan():
    # Pixel centres correspond to 10 mm on paper. Keep a margin at 45°.
    page = Image.new("L", (856, 856), 242)
    ink = ImageDraw.Draw(page)
    for x, y, w, h in [(20,20,70,12), (240,20,516,12), (90,25,150,2),
                       (20,332,736,12), (20,20,12,324), (744,20,12,324),
                       (432,20,12,117), (432,227,12,117), (440,137,2,68)]:
        ink.rectangle((x+40, y+246, x+w+39, y+h+245), fill=15)
    return page


def test(binary, root, angles):
    page = plan()
    path = root/"scan.png"
    project = root/"scan.oh3d"
    largest = [0., 0.]
    for angle in angles:
        page.rotate(angle, resample=Image.Resampling.BICUBIC, fillcolor=242).save(path)
        args = [binary, "trace", path, "8560", "--openings", "--project", project]
        commands = json.loads(sp.check_output([*args, "--force"], timeout=30))
        assert len(commands) == 5 and all(c["op"] == "add_wall" for c in commands), angle
        with zipfile.ZipFile(project) as archive:
            model = json.loads(archive.read("project.json"))
            level, = model["levels"]
        walls = level["walls"]
        assert len(walls) == 5 and len(level["rooms"]) == 2, (angle, walls)
        assert level["blueprint"]["width"] == 8560
        assert all(abs(w["thickness"]-120) <= 6 for w in walls), (angle, walls)
        cuts = [o for w in walls for o in w["openings"]]
        assert len(cuts) == 2, (angle, cuts)
        widths = {o["kind"]: o["width"] for o in cuts}
        error = max(abs(widths["window"]-1500), abs(widths["door"]-900))
        assert error <= 35, (angle, widths)
        measured = json.loads(sp.check_output([binary, "check", project], timeout=30))
        area = abs(measured["levels"][0]["area_m2"] - 21)
        assert area < .16, (angle, area)
        largest = [max(largest[0], error), max(largest[1], area)]
    print(f"{len(angles)} angles passed. Maximum width error {largest[0]:.2f} mm, area error {largest[1]:.3f} m².")
    before = project.read_bytes()
    for attempt in [args, [binary, "trace", path, "NaN", "--project", project, "--force"],
                    [binary, "trace", path, "8560", "--min", "-10"],
                    [binary, "trace", path, "8560", "--threshold", "0"]]:
        assert sp.run(attempt, capture_output=True, timeout=30).returncode != 0
        assert project.read_bytes() == before


def line_colours(binary, root):
    """Trace negative prints, pale stock, transparent CAD exports and normal paper."""
    path = root / "ink.png"
    project = root / "ink.oh3d"
    commands = [binary, "trace", path, "8560", "--openings", "--project", project, "--force"]
    series = [
        ((15, 45, 115, 255), (230, 240, 255, 255), "auto", 100),
        ((0, 0, 0, 255), (220, 220, 220, 255), "auto", 100),
        ((0, 0, 0, 0), (255, 255, 255, 255), "auto", 100),
        ((255, 255, 255, 0), (20, 20, 20, 255), "auto", 100),
        ((182, 182, 182, 255), (249, 249, 249, 255), "light", 45),
        ((75, 75, 75, 255), (30, 30, 30, 255), "dark", 50),
    ]
    for paper, ink, mode, threshold in series:
        original = plan()
        photo = Image.new("RGBA", original.size, paper)
        photo.paste(ink, mask=original.point(lambda value: 255 if value < 128 else 0))
        for angle in [0, 17, 45, 83]:
            photo.rotate(angle, resample=Image.Resampling.BICUBIC, fillcolor=paper).save(path)
            args = [*commands, "--ink", mode, "--threshold", str(threshold)]
            result = json.loads(sp.check_output(args, timeout=30))
            with zipfile.ZipFile(project) as archive:
                level, = json.loads(archive.read("project.json"))["levels"]
                assert archive.read("assets/" + level["blueprint"]["asset"]) == path.read_bytes()
            walls = level["walls"]
            assert len(result) == len(walls) == 5 and len(level["rooms"]) == 2, (paper, angle, walls)
            widths = {o["kind"]: o["width"] for w in walls for o in w["openings"]}
            assert abs(widths["door"]-900) < 30 and abs(widths["window"]-1500) < 30, widths
    before = project.read_bytes()
    for flags in [["--ink", "red"], ["--ink"]]:
        assert sp.run([*commands, *flags], capture_output=True, timeout=30).returncode
        assert project.read_bytes() == before
    print("24 line-colour and rotation cases passed. Original layers preserved.")


def perspective(binary, root):
    # Project an 856 px square into a trapezoid. A strip t of the way
    # down the photo is 700+400*t pixels wide. Use Pillow for the fixture.
    path = root / "trapezoid.png"
    project = root / "straightened.oh3d"
    f = 856 / 620
    coeffs = (f, .2*f, -390*f, 0, 1.1*f, -220*f, 0, .4/620)
    corners = ",".join(str(n / 1400) for n in (350, 200, 1050, 200, 1250, 1200, 150, 1200))
    plan().transform((1400, 1400), Image.Transform.PERSPECTIVE, coeffs,
                     resample=Image.Resampling.BICUBIC, fillcolor=232).save(path)
    args = [binary, "trace", path, "8560", "--openings", "--project", project]
    result = json.loads(sp.check_output([*args, "--height", "8560", "--corners", corners], timeout=30))
    assert len(result) == 5, result
    with zipfile.ZipFile(project) as archive:
        level, = json.loads(archive.read("project.json"))["levels"]
        walls = level["walls"]
        layer = level["blueprint"]
        correction = layer["correction"]
        assert correction["source"] != layer["asset"]
        assert archive.read("assets/" + correction["source"]) == path.read_bytes()
    assert len(walls) == 5 and len(level["rooms"]) == 2, walls
    widths = {o["kind"]: o["width"] for w in walls for o in w["openings"]}
    area = json.loads(sp.check_output([binary, "check", project], timeout=30))["levels"][0]["area_m2"]
    print(f"Corrected perspective. Area {area:.3f} m², widths {widths} mm.")
    assert abs(widths["door"] - 900) < 25 and abs(widths["window"] - 1500) < 25, widths
    assert abs(area - 21) < .16, area
    before = project.read_bytes()
    for flags in [["--corners", corners], ["--height", "5000"], ["--page", "0"], ["--page", "2"],
                  ["--corners", "0,0,1,1,0,1,1,0", "--height", "6000"]]:
        assert sp.run([*args, "--force", *flags], capture_output=True, timeout=30).returncode
        assert project.read_bytes() == before


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        test(args.binary.resolve(), Path(tmp), range(91))
        perspective(args.binary.resolve(), Path(tmp))
        line_colours(args.binary.resolve(), Path(tmp))
