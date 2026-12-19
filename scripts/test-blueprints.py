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


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        test(args.binary.resolve(), Path(tmp), range(91))
