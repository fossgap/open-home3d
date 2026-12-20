#!/usr/bin/env python3
"""Measure exported photo geometry against the Middlebury 2003 stereo pairs.

Supply the original cones-png-2.zip and teddy-png-2.zip from
https://vision.middlebury.edu/stereo/data/scenes2003/ in one directory.
The test works offline. Images and derived projects stay in temporary storage.
"""
import argparse
import hashlib
from io import BytesIO
import json
from pathlib import Path
import subprocess as sp
import tempfile
import zipfile

from PIL import Image

DIGESTS = {
    "cones": "d6643ac19554ba790d05c3a12454a3502e2df80d4fbe75c3fa6e483ea34f133a",
    "teddy": "d78ba5fcbaff0a22ba9066c546c13ad69746922152c22d076d931b8363888dc4",
}
NEAR, FAR = 55, 15
N = 96


def intersections(obj):
    """Measure frontmost Z from OBJ triangles at the centre of each projected cell."""
    depth = [[None] * N for _ in range(N)]
    positions = []
    for line in obj.splitlines():
        if line.startswith("v "):
            x, y, z = map(float, line.split()[1:4])
            # Our synthetic bounding box is centred on the floor, with +Z towards the lens.
            positions.append((N * (x + .48) / .96, N * (.8 - y) / .8, (.24 - z) / .48))
        elif line.startswith("f "):
            tri = [positions[int(v.split("/")[0]) - 1] for v in line.split()[1:]]
            a, b, c = tri
            det = (b[1]-c[1])*(a[0]-c[0]) + (c[0]-b[0])*(a[1]-c[1])
            if abs(det) < 1e-8:
                continue
            for y in range(round(min(v[1] for v in tri)), round(max(v[1] for v in tri))):
                for x in range(round(min(v[0] for v in tri)), round(max(v[0] for v in tri))):
                    u = ((b[1]-c[1])*(x+.5-c[0]) + (c[0]-b[0])*(y+.5-c[1])) / det
                    v = ((c[1]-a[1])*(x+.5-c[0]) + (a[0]-c[0])*(y+.5-c[1])) / det
                    if min(u, v, 1-u-v) >= -1e-5:
                        d = a[2]*u + b[2]*v + c[2]*(1-u-v)
                        assert -.0001 <= d <= 1.0001
                        if depth[y][x] is None or depth[y][x] > d:
                            depth[y][x] = max(0, d)
    assert all(v is not None for row in depth for v in row), "Holes in reconstructed surface"
    return depth


def order_accuracy(points):
    """Test every pair separated by at least 5 px in the reference. Ties count as errors."""
    cells = sorted((shift, round(depth*N)) for shift, depth in points)
    counts = [0] * (N + 1)
    right = total = start = 0
    for shift, inset in cells:
        # Accumulate further points as we approach the lens.
        while cells[start][0] <= shift - 5:
            counts[cells[start][1]] += 1
            start += 1
        right += sum(counts[inset+1:])
        total += start
    assert total > 1_000_000
    return 100 * right / total


def measure(scene, depth, calibrated, left, right):
    assert left.size == right.size == (450, 375) and left.mode == right.mode == "L"
    known, matched = [], []
    for y, row in enumerate(depth):
        for x, inset in enumerate(row):
            u, v = int((x+.5)*450/N), int((y+.5)*375/N)
            d = left.getpixel((u, v)) / 4
            if d == 0:
                continue
            known.append((d, inset))
            col = round(u - d)
            if col >= 0 and abs(right.getpixel((col, v))/4 - d) <= 1:
                matched.append((d, inset))
    assert len(known) > len(matched) > 7500
    for group, points in [("known", known), ("matched", matched)]:
        if calibrated:
            # Convert estimated fractional inset back to the original image's pixel shift.
            errors = sorted(abs(NEAR*FAR / (FAR + z*(NEAR-FAR)) - d) for d, z in points)
            score = 100 * sum(e <= 2 for e in errors) / len(errors)
            print(f"{scene} calibrated {group} ({len(points)})  ≤2 px {score:.2f}%  "
                  f"median {errors[len(errors)//2]:.3f} px")
            assert score > (90 if group == "matched" else 82)
        else:
            score = order_accuracy(points)
            print(f"{scene} automatic {group} ({len(points)})  depth order {score:.2f}%")
            assert score > (95 if group == "matched" else 90)


def run(binary, sources, root):
    mask = root / "mask.json"
    corners = [[0, 0], [10000, 0], [10000, 10000], [0, 10000]]
    mask.write_text(json.dumps({"front": {"outline": corners}}))
    for scene, digest in DIGESTS.items():
        path = sources / f"{scene}-png-2.zip"
        with path.open("rb") as stream:
            assert hashlib.file_digest(stream, "sha256").hexdigest() == digest, path
        with zipfile.ZipFile(path) as archive:
            for file in ("im2.png", "im6.png"):
                (root / file).write_bytes(archive.read(f"{scene}/{file}"))
            truth = [Image.open(BytesIO(archive.read(f"{scene}/disp{i}.png"))) for i in [2, 6]]
        for calibrated in (True, False):
            home = root / "stereo.oh3d"
            model = root / "stereo.zip"
            args = [binary, "photo", root / "im2.png", home, "--width", "960", "--height", "800",
                    "--depth", "480", "--stereo", root / "im6.png", "--masks", mask, "--force"]
            if calibrated:
                args.extend(["--disparity", f"{NEAR},{FAR},0"])
            sp.run(args, check=True, stdout=sp.DEVNULL, timeout=60)
            sp.run([binary, "export", home, model, "--force"], check=True, timeout=60)
            with zipfile.ZipFile(model) as result:
                depth = intersections(result.read("scene.obj").decode())
            measure(scene, depth, calibrated, *truth)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sources", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/open-home3d"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        run(args.binary, args.sources, Path(temp))
