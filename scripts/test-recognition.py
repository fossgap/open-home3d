#!/usr/bin/env python3
"""Read furnished paper exports back as drawings, with no side data."""
import argparse
import cmath
import io
import json
import math
from pathlib import Path
import subprocess as sp
import tempfile
import zipfile

from PIL import Image, ImageEnhance


def level(path, index=0):
    with zipfile.ZipFile(path) as z:
        return json.loads(z.read("project.json"))["levels"][index]


def fittings(walls):
    result = []
    for wall in walls:
        a, b = [complex(*wall[k]) for k in ("a", "b")]
        u = (b-a) / abs(b-a)
        for o in wall["openings"]:
            front = u * (-1j if o["flip"] else 1j)
            hand = -u if o.get("joinery", {}).get("right", False) else u
            result.append((a + u*o["offset"], o["kind"], o["width"], front, hand))
    return result


def corners(model):
    points = [w[k] for w in model["walls"] for k in ("a", "b")]
    return complex(*[(max(axis)+min(axis))/2 for axis in zip(*points)])


def area(room):
    p = room["points"]
    return abs(sum(x*v-y*u for (x,y),(u,v) in zip(p,p[1:]+p[:1]))) / 2e6


def trial(binary, root, page, expected, wall_count, angle, jpeg):
    turned = page.rotate(angle, resample=Image.Resampling.BICUBIC,
                         expand=True, fillcolor="white")
    image = root/("plan.jpg" if jpeg else "plan.png")
    if jpeg:
        ImageEnhance.Contrast(turned).enhance(.8).convert("L").save(image, quality=74)
    else:
        turned.save(image)
    target = root/"copy.oh3d"
    scale = 14850/page.width
    rows = json.loads(sp.check_output([
        binary, "trace", image, str(scale*turned.width), "--openings",
        "--review", "--project", target, "--force"
    ], timeout=30))
    context = (page.width, angle, image.suffix)
    actual = level(target)
    rotation = cmath.exp(-1j*math.radians(angle))
    shift = complex(*turned.size)*scale*0.5
    return measure(expected, actual, rows, wall_count, context, rotation, shift)


def measure(expected, actual, rows, wall_count, context, rotation, shift):
    assert sum(c["enabled"] for c in rows) == len(actual["walls"]) == wall_count, context
    assert len(actual["rooms"]) == len(expected["rooms"]), context
    assert all(0 <= c["recognition"]["wall_score"] <= 1 for c in rows)
    first, second = fittings(expected["walls"]), fittings(actual["walls"])
    assert len(first) == len(second), context
    offsets, widths = [], []
    for pos, kind, width, front, hand in first:
        goal = (pos-corners(expected))*rotation + shift
        nearest = min(second, key=lambda x: abs(x[0]-goal))
        second.remove(nearest)
        location, inferred, span, facing, hinge = nearest
        assert inferred == kind, (context, goal, inferred, kind)
        if kind == "door":
            assert abs(front*rotation-facing) < .02, (context, front, facing)
            assert abs(hand*rotation-hinge) < .02, (context, hand, hinge)
        offsets.append(abs(goal-location))
        widths.append(abs(span-width))
    sizes = [sorted(map(area, model["rooms"])) for model in (expected, actual)]
    delta = max(abs(a-b) for a,b in zip(*sizes))
    return len(first), max(offsets), max(widths), delta


def drawings(binary, root, examples):
    """Reconstruct just the plan pages, using the printed 1:50 calibration."""
    data = []
    for home, sheets in [
        ("Alder", [("Alder", 1, 6)]),
        ("Alder-kitchen", [("Alder-kitchen", 1, 6)]),
        ("Two-rooms", [("Two-rooms", 1, 5)]),
        ("Two-rooms-moved", [("Two-rooms-moved", 1, 5)]),
        ("Willow", [("Willow-ground", 1, 4), ("Willow-upstairs", 1, 7)]),
        ("Rowan", [("Rowan-drawings", n, count) for n, count in enumerate([4, 4, 6], 1)]),
    ]:
        width, height = (420, 297) if home == "Rowan" else (297, 210)
        for index, (sheet, page, count) in enumerate(sheets):
            context = (sheet, page)
            source = examples / (sheet + ".pdf")
            args = [binary, "trace", source, str(width*50), "--page", str(page), "--review"]
            plain = sp.run(args, capture_output=True, timeout=30, check=True)
            # Scale bars and captions lie in the bottom 16 mm of the sheet.
            for entry in json.loads(plain.stdout):
                wall = entry["command"]
                assert not wall.get("openings"), context
                if min(wall["a"][1], wall["b"][1]) > (height-16)*50:
                    assert not entry["enabled"], (context, entry)
            target = root/"retraced.oh3d"
            rows = json.loads(sp.check_output([*args, "--openings", "--project", target, "--force"],
                                              timeout=30))
            expected = level(examples / (home + ".oh3d"), index)
            actual = level(target)
            # Printed plans can be shifted to keep a balcony or section in frame.
            data.append(measure(expected, actual, rows, count, context, 1, corners(actual)))
    cuts, centers, spans, areas = zip(*data)
    assert sum(cuts) == 51 and max(centers) < 14 and max(spans) < 22 and max(areas) < .3
    print(f"PDF  {len(data)} plans, {sum(cuts)} openings, door swings and hinges matched. "
          f"Max errors {max(centers):.2f} mm centre, {max(spans):.2f} mm width, "
          f"{max(areas):.3f} m² room area. No footer added to a plan.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    parser.add_argument("--examples", type=Path, help="Test the nine 1:50 PDF floor plans from the preview folder")
    args = parser.parse_args()
    binary = args.binary.resolve()
    series = {False: [], True: []}
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        if args.examples:
            return drawings(binary, root, args.examples)
        for options, count in [(["--prototype"],5), ([],6), (["--duplex"],4), (["--townhouse"],4)]:
            home = root/"original.oh3d"
            export = root/"printed.png"
            sp.run([binary, "example", home, *options, "--force"], check=True)
            sp.run([binary, "export", home, export, "--width", "1800", "--scale", "50", "--force"], check=True)
            expected = level(home)
            source = Image.open(io.BytesIO(export.read_bytes())).convert("RGB")
            for jpeg, widths, angles in [(False,(1200,1800,2400),(0,5,21,45)),
                                         (True,(900,1440,2200),(0,11,45))]:
                for width in widths:
                    page = source.resize((width, round(width*210/297)), Image.Resampling.LANCZOS)
                    for angle in angles:
                        outcome = trial(binary, root, page, expected, count, angle, jpeg)
                        series[jpeg].append(outcome)
    for jpeg, data in series.items():
        cuts, centers, spans, areas = zip(*data)
        print(f"{'JPEG' if jpeg else 'PNG'}  {len(data)} plans, {sum(cuts)} openings. "
              f"Max errors {max(centers):.2f} mm centre, {max(spans):.2f} mm width, "
              f"{max(areas):.3f} m² room area.")
        assert max(centers) < (16 if jpeg else 14)
        assert max(spans) < 22
        assert max(areas) < .3


if __name__ == "__main__":
    main()
