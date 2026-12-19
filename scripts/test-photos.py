#!/usr/bin/env python3
"""Check dimensional calibration and texture transfer without sharing raw photos."""
import argparse
import base64
from io import BytesIO
import json
from pathlib import Path
import struct
import subprocess as sp
import tempfile
import zipfile

from PIL import Image, ImageDraw


def pictures(root):
    # Three views of a measured worktable, 1600 × 720 × 800 mm. Leave the
    # camera margins unequal. The occupied bounds establish the scale.
    for name, size, bounds, fill in [
        ("front", (384, 240), (32,40,352,200), "#b46335"),
        ("side", (192, 240), (24,40,168,200), "#8f452c"),
        ("top", (384, 192), (32,24,352,168), "#df9a61"),
    ]:
        img = Image.new("RGB", size, "#fcfcfc")
        draw = ImageDraw.Draw(img)
        x, y, w, h = bounds
        if name == "top":
            draw.rectangle((x,y,w-1,h-1), fill=fill)
            draw.ellipse((186,80,209,103), fill="#fcfcfc")
        else:
            draw.rectangle((x,y,w-1,y+23), fill=fill)
            draw.rectangle((x,y+24,x+15,h-1), fill="#274941")
            draw.rectangle((w-16,y+24,w-1,h-1), fill="#274941")
        img.save(root/(name+".png"))


def run(binary, root):
    pictures(root)
    out = root/"table.oh3d"
    inputs = [root/(name+".png") for name in ("front", "side", "top")]
    cmd = [binary, "photo", inputs[0], out, "--width", "1600",
           "--side", inputs[1], "--top", inputs[2]]
    result = json.loads(sp.check_output(cmd, timeout=30))
    assert result["views"] == 3 and result["width"] == 1600, result
    assert (result["height"], result["depth"]) == (800., 720.), result
    before = out.read_bytes()
    with zipfile.ZipFile(out) as archive:
        p = json.loads(archive.read("project.json"))
        table, = p["levels"][0]["items"]
        assert table["photo_views"] == p["custom"][0]["photo_views"]
        assert len(p["assets"]) == 4
        atlas = table["surface"]["texture"]
        files = [archive.read(f) for f in archive.namelist() if f != "project.json"]
        for file in inputs:
            assert file.read_bytes() in files
        baked, = [archive.read(f) for f in archive.namelist() if atlas in f]
        assert Image.open(BytesIO(baked)).size == (1536,1536)
    for ext in ["glb", "html", "zip"]:
        dest = out.with_suffix("."+ext)
        sp.run([binary, "export", out, dest], check=True, timeout=30)
        blob = dest.read_bytes()
        for file in inputs:
            assert file.read_bytes() not in blob
            assert base64.b64encode(file.read_bytes()) not in blob
        if ext == "glb":
            length, = struct.unpack_from("<I", blob, 12)
            data = json.loads(blob[20:20+length])
            assert len(data["images"]) == 1
            assert data["meshes"] and data["materials"]
            assert all(f.name in data["asset"]["copyright"] for f in inputs)
        elif ext == "html":
            assert b"WebAssembly" in blob
            embedded = base64.b64decode(blob.split(b"glb=decode('", 1)[1].split(b"'", 1)[0])
            assert embedded == out.with_suffix(".glb").read_bytes()
        else:
            with zipfile.ZipFile(dest) as z:
                assert b"vt " in z.read("scene.obj")
                maps = [z.read(f) for f in z.namelist() if f.endswith(".png")]
                assert len(maps) == 1
                assert Image.open(BytesIO(maps[0])).size == (1536,1536)
    mask = root/"edit.json"
    mask.write_text(json.dumps({"side":{"corrections":[{"keep":False, "radius":300,
                                                        "points":[[2300,2100],[5400,2300]]}]}}))
    for bad in [cmd, [*cmd, "--force", "--width", "inf"],
                [*cmd[:6], "--force", "--masks", mask],
                [*cmd[:6], "--force"], [*cmd[:6], "--force", "--reverse-side"]]:
        assert sp.run(bad, capture_output=True, timeout=30).returncode
        assert out.read_bytes() == before
    sp.run([*cmd, "--reverse-side", "--masks", mask, "--force"], check=True,
           stdout=sp.DEVNULL, timeout=30)
    with zipfile.ZipFile(out) as archive:
        changed = json.loads(archive.read("project.json"))["custom"][0]
        side = changed["photo_views"]["side"]
        assert side["reversed"] and len(side["mask"]["corrections"]) == 1
    print("Three measured views, reusable piece, embedded textures, masks and failed writes passed", result)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        run(args.binary.resolve(), Path(tmp))
