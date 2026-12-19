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


def cabinet(root):
    # Render a rectified stereo pair and independently measured depth image.
    # Disparity decreases from 48 px at the lip to 24 px at the back panel.
    import random
    rnd = random.Random(147)
    left = Image.new("RGB", (480, 400), "#f8f6f2")
    right = left.copy()
    depth = Image.new("L", left.size, 255)
    for x in range(80, 400):
        for y in range(50, 350):
            if 110 <= x < 370 and 84 <= y < 316 and not (154 <= y < 163 or 233 <= y < 242):
                disparity, shade = ((32, (42,87,85)) if y < 160 else
                                     (24, (48,76,88)) if y < 240 else (40, (173,97,62)))
            else:
                disparity, shade = 48, (167,111,68)
            noise = rnd.randint(-30, 30) + x % 9
            color = tuple(v+noise for v in shade)
            left.putpixel((x,y), color)
            right.putpixel((x-disparity, y+2), tuple(v+8 for v in color))
            depth.putpixel((x,y), round(255*(2-48/disparity)))
    for image, name in [(left,"left"), (right,"right"), (depth,"distance")]:
        image.save(root/(name+".png"))


def obj_depth(obj, x, y):
    """Intersect the textured faces along -Z. OBJ units are metres."""
    coords = []
    hits = []
    for line in obj.splitlines():
        if line.startswith("v "):
            coords.append(tuple(float(v) for v in line.split()[1:4]))
        if not line.startswith("f "):
            continue
        a, b, c = [coords[int(v.split("/")[0])-1] for v in line.split()[1:]]
        det = (b[1]-c[1])*(a[0]-c[0]) + (c[0]-b[0])*(a[1]-c[1])
        if abs(det) < 1e-10:
            continue
        u = ((b[1]-c[1])*(x-c[0]) + (c[0]-b[0])*(y-c[1]))/det
        v = ((c[1]-a[1])*(x-c[0]) + (a[0]-c[0])*(y-c[1]))/det
        if min(u, v, 1-u-v) >= -1e-6:
            hits.append(a[2]*u+b[2]*v+c[2]*(1-u-v))
    assert hits
    return (0.30-max(hits))*1000


def recesses(binary, root):
    cabinet(root)
    out = root/"shelves.oh3d"
    cmd = [binary, "photo", root/"left.png", out, "--width", "1200",
           "--height", "900", "--depth", "600", "--force"]
    stereo = ["--stereo", root/"right.png"]
    distance = ["--depth-map", root/"distance.png"]
    for source in [stereo, [*stereo, "--disparity", "48,24,2"], distance]:
        result = json.loads(sp.check_output([*cmd,*source],timeout=30))
        assert result["depth_layers"] == 1
        with zipfile.ZipFile(out) as archive:
            piece, = json.loads(archive.read("project.json"))["levels"][0]["items"]
            layer, = piece["photo_views"]["depths"]
            assert layer["view"] == "front" and layer["source"]["image"]
            assert source[1].read_bytes() in [archive.read(f) for f in archive.namelist()]
        bundle = out.with_suffix(".zip")
        sp.run([binary, "export", out, bundle, "--force"], check=True, timeout=30)
        with zipfile.ZipFile(bundle) as z:
            obj = z.read("scene.obj").decode()
            assert source[1].read_bytes() not in [z.read(f) for f in z.namelist()]
            depths = [round(obj_depth(obj, 0.006, y), 2) for y in (0.856,0.694,0.435,0.21)]
            assert all(abs(a-b)<18 for a,b in zip(depths, [0,300,600,120])), depths
            for x in (-0.439, 0.439):
                edge = [round(obj_depth(obj, x, y), 2) for y in (0.694,0.435,0.21)]
                assert all(abs(a-b)<18 for a,b in zip(edge,[300,600,120])), (x,edge)
        print("Recovered inset in mm", depths)
    before = out.read_bytes()
    for bad in [[*stereo,"--disparity","20,40"], ["--disparity","42,12"],
                [*stereo,*distance], ["--top-map",root/"distance.png"]]:
        assert sp.run([*cmd,*bad],capture_output=True,timeout=30).returncode
        assert out.read_bytes() == before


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
        recesses(args.binary.resolve(), Path(tmp))
