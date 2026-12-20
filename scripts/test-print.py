#!/usr/bin/env python3
"""Measure the actual PDF path of the two-room acceptance fixture using pypdf."""
from pathlib import Path
from pypdf import PdfReader
import math
import sys

reader = PdfReader(Path(sys.argv[1]), strict=True)
assert len(reader.pages) == 1
page = reader.pages[0]
unit = 25.4 / 72
assert abs(float(page.mediabox.height) * unit - 210) < .001
assert abs(float(page.mediabox.width) * unit - 297) < .001
points, sizes, scale = [], [], []
for args, operator in page.get_contents().operations:
    if operator == b"cm":
        a, b, c, d, tx, ty = map(float, args)
    if operator == b"m":
        points = []
    if operator in [b"m", b"l"]:
        x, y = map(float, args)
        points.append(((a*x+c*y+tx)*unit, (b*x+d*y+ty)*unit))
    if operator == b"B" and len(points) == 4:
        x, y = zip(*points)
        sizes.append((max(x)-min(x), max(y)-min(y)))
        if abs(min(y)-8.2) < .001 and abs(max(y)-10) < .001:
            scale.append((min(x), max(x)))
assert len(scale) == 4 and all(
    abs(left - (14+10*i)) < .001 and abs(right - (24+10*i)) < .001
    for i, (left, right) in enumerate(scale)), scale
print("The 2 m scale bar measures 40 mm on paper")
assert len(sizes) >= 2
for w, h in sizes[:2]:
    print(f"Clear room dimensions on paper {w:.4f} × {h:.4f} mm")
    assert math.isclose(h, 60., abs_tol=.001)
widths = sorted(round(w, 3) for w, _ in sizes[:2])
assert widths in ([60., 80.], [55., 85.]), widths
