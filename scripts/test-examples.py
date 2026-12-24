#!/usr/bin/env python3
"""Verify the independently downloadable example pack and replay both edits."""
import argparse
import csv
import hashlib
import itertools
import json
import math
from pathlib import Path
import struct
import subprocess as sp
import sys
import tempfile
import zipfile

from PIL import Image
from pypdf import PdfReader


def check_kitchen(preview, app):
    """Independently check the worked proposal against the saved geometry."""
    source = preview / "Alder.oh3d"
    request = "Move the kitchen against the north wall and add an island"
    actual = json.loads(sp.check_output([app, "suggest", source, request], timeout=30))
    assert actual == json.loads((preview / "Alder-kitchen.json").read_text())

    def items(path):
        with zipfile.ZipFile(path) as archive:
            level, = json.loads(archive.read("project.json"))["levels"]
        return {i["id"]: i for i in level["items"]}

    def bounds(item):
        x, y = item["pos"]
        a = math.radians(item["angle"])
        c, s = abs(math.cos(a)), abs(math.sin(a))
        w = (c * item["width"] + s * item["depth"]) / 2
        h = (s * item["width"] + c * item["depth"]) / 2
        z = item["elevation"]
        return ((x-w, x+w), (y-h, y+h), (z, z+item["height"]))

    before = items(source)
    after = items(preview / "Alder-kitchen.oh3d")
    added, = after.keys() - before.keys()
    assert after[added]["kind"] == "island" and before.keys() <= after.keys()
    changed = {i for i in after if before.get(i) != after[i]}
    run = sorted(bounds(i) for i in after.values() if i["kind"] in {"counter", "sink", "stove"})
    assert len(run) == 4 and max(i[1][1] for i in run) <= 700
    assert all(abs(a[0][1] - b[0][0]) < .001 for a, b in zip(run, run[1:]))
    # Conservative boxes are sufficient for this fixture. A rug may lie
    # under the furniture. Two perfectly touching cabinet ends are fine.
    pairs = 0
    for i, j in itertools.combinations(after, 2):
        if i not in changed and j not in changed:
            continue
        if "rug" in (after[i]["kind"], after[j]["kind"]):
            continue
        pairs += 1
        axes = zip(bounds(after[i]), bounds(after[j]))
        assert any(min(a[1], b[1]) - max(a[0], b[0]) <= .001 for a, b in axes), (i, j)
    print(f"Kitchen proposal reproduced. All {pairs} changed furniture pairs clear.")


def check_pack(root, app):
    version = sp.check_output([app, "--version"], text=True).split()[-1]
    name = f"Open-Home-3D-{version}-examples"
    archive = root / (name+".zip")
    preview = root / "preview"
    with archive.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    assert (root / (archive.name+".sha256")).read_text() == f"{digest}  {archive.name}\n"
    content = {path.name for path in preview.iterdir()}
    assert {"START-HERE.txt", "SHA256SUMS"} <= content
    sums = (preview / "SHA256SUMS").read_text()
    with zipfile.ZipFile(archive) as z:
        assert sorted(z.namelist()) == sorted(name+"/"+filename for filename in content)
        assert z.read(name+"/SHA256SUMS").decode() == sums
        checks = []
        for filename in sorted(content - {"SHA256SUMS"}):
            member = z.read(name+"/"+filename)
            assert member == (preview / filename).read_bytes(), filename
            checks.append(hashlib.sha256(member).hexdigest()+"  "+filename+"\n")
        assert "".join(checks) == sums
    print(f"{len(content)} archive members match the preview folder and both checksum lists")

    def check(file):
        return json.loads(sp.check_output([app, "check", file, "--walk"]))

    check_kitchen(preview, app)
    homes = {file.stem:check(file) for file in preview.glob("*.oh3d")}
    levels = {"Alder":1, "Alder-kitchen":1, "Two-rooms":1, "Two-rooms-moved":1, "Willow":2, "Rowan":3}
    assert {name:len(info["levels"]) for name, info in homes.items()} == levels
    for home, info in homes.items():
        assert len(info["stair_access"]) == levels[home]-1
        assert all(route["blocked"] is None for route in info["stair_access"])
    with tempfile.TemporaryDirectory() as work:
        for original, edited in [("Alder", "Alder-kitchen"), ("Two-rooms", "Two-rooms-moved")]:
            copy = Path(work) / (edited+".oh3d")
            sp.run([app, "apply", preview / (original+".oh3d"), preview / (edited+".json"), copy], check=True)
            assert check(copy) == homes[edited]
    for home in set(homes)-{"Two-rooms-moved"}:
        text = (preview / (home+"-tour.html")).read_text()
        assert "WebAssembly.instantiate" in text and "raster.prepare(" in text
        assert "navigator.languages" in text and "immersive-vr" in text
        assert "function displayRatio(" in text and "motionScale" in text
        assert "fetch(" not in text and "https://" not in text
    print("Six projects, both edits, all stair routes and five standalone tours passed")

    sheets = {}
    for file in preview.glob("*.pdf"):
        book = PdfReader(file, strict=True)
        sheets[file.stem] = len(book.pages)
        expected = (420, 297) if file.stem == "Rowan-drawings" else (297, 210)
        pages = set()
        for page in book.pages:
            assert tuple(round(float(x)*25.4/72, 4) for x in page.mediabox[2:]) == expected
            stream = page.get_contents().get_data()
            assert b" m\n" in stream and b"/Image" not in stream
            assert stream not in pages
            pages.add(stream)
    assert sheets.pop("Rowan-drawings") == 9
    assert list(sheets.values()) == [1]*6
    sp.run([sys.executable, Path(__file__).with_name("test-recognition.py"), app,
            "--examples", preview], check=True)
    for plan in ["Two-rooms", "Two-rooms-moved"]:
        sp.run([sys.executable, Path(__file__).with_name("test-print.py"), preview / (plan+".pdf")], check=True)
    with (preview / "Willow-shopping.csv").open(newline="", encoding="utf-8-sig") as file:
        rows = list(csv.reader(file))
        assert {len(row) for row in rows} == {45}
        assert rows[0][30:34] == ["Currency", "Status", "Supplier", "Product URL"]
        assert rows[-1][30] == "EUR" and rows[-1][39] == rows[-1][5]
        assert rows[-1][6] == "Total" and float(rows[-1][5]) > 0
    data = (preview / "Willow.glb").read_bytes()
    magic, major, length, size, kind = struct.unpack_from("<4sIII4s", data)
    assert (magic, major, length, kind) == (b"glTF", 2, len(data), b"JSON")
    model = json.loads(data[20:20+size])
    assert model["images"] and model["meshes"]
    assert all("bufferView" in image and "uri" not in image for image in model["images"])
    print("15 distinct vector sheets, 45-column shopping list and textured GLB passed")
    for picture, size in [("Editor", (1440, 900)), ("Willow-lounge", (1440, 810)), ("Willow-panorama", (2560, 1280))]:
        with Image.open(preview / (picture+".png")) as image:
            assert image.size == size
            image.load()
            assert all(high-low > 64 for low, high in image.convert("RGB").getextrema())
    movie = preview/"Willow-walk.mp4"
    report = json.loads(sp.check_output(["ffprobe", "-v", "error", "-count_frames",
        "-show_entries", "stream=codec_name,width,height,nb_read_frames,avg_frame_rate",
        "-of", "json", movie]))
    stream, = report["streams"]
    codec = stream.pop("codec_name")
    assert codec in ("h264", "av1")
    assert stream == dict(width=960, height=540, nb_read_frames="120", avg_frame_rate="24/1"), report
    print(f"Editor, lounge, panorama and all 120 {codec} frames passed")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("dist", type=Path, default=Path("dist"), nargs="?")
    cli.add_argument("--binary", type=Path, default=Path("target/release/open-home3d"))
    args = cli.parse_args()
    check_pack(args.dist.resolve(), args.binary.resolve())
