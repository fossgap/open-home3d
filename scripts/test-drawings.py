#!/usr/bin/env python3
"""Check page geometry and multiple projections in an independently parsed PDF."""
from pathlib import Path
from pypdf import PdfReader
import subprocess as sp
import sys
import tempfile
import xml.etree.ElementTree as ET


def verify_pages(file, count, size):
    reader = PdfReader(file, strict=True)
    assert len(reader.pages) == count, len(reader.pages)
    streams = set()
    for page in reader.pages:
        actual = tuple(round(float(x) * 25.4 / 72, 4) for x in page.mediabox[2:])
        assert actual == size, actual
        data = page.get_contents().get_data()
        assert data.startswith(b"2.8346456693 0 0 -2.8346456693")
        assert b" m\n" in data and b" l\n" in data and b"/Image" not in data
        assert data not in streams
        streams.add(data)
    print(f"{count} distinct vector sheets, each {size[0]} × {size[1]} mm")


app = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/open-home3d").resolve()
with tempfile.TemporaryDirectory(prefix="drawing-check-") as root:
    root = Path(root)
    home = root / "rowan.oh3d"
    sp.run([app, "example", home, "--townhouse"], check=True)

    def export(name, *options):
        dest = root / name
        sp.run([app, "export", home, dest, *options], check=True)
        return dest

    verify_pages(export("plans.pdf", "--all", "--fit"), 3, (297, 210))
    verify_pages(export("set.pdf", "--view", "set", "--all", "--paper", "a3", "--portrait",
                        "--angle", "24", "--section", "0.53", "--section-b", "0.44",
                        "--fit"), 9, (297, 420))
    verify_pages(export("single.pdf", "--view", "set", "--level", "2",
                        "--paper", "letter", "--fit"), 7, (279.4, 215.9))
    views = set()
    for direction in ("north", "east", "south", "west", "section"):
        path = export(direction + ".svg", "--all", "--view", direction, "--fit")
        tree = ET.parse(path)
        root_tag = tree.getroot()
        assert root_tag.attrib["width"] == "297mm"
        polygons = tuple(t.attrib["points"] for t in root_tag.findall("{*}polygon"))
        assert len(polygons) > 20 and polygons not in views
        views.add(polygons)
    print("Four compass elevations and section verified")
    for args in [["--view", "set"], ["--angle", "nan"], ["--section", "-0.1"]]:
        invalid = root / "invalid.png"
        task = sp.run([app, "export", home, invalid, *args], capture_output=True)
        assert task.returncode and not invalid.exists()
