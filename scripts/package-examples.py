#!/usr/bin/env python3
"""Build a self-contained example pack from a release executable, offline."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess as sp
import tempfile
import zipfile


ROOT = Path(__file__).resolve().parents[1]
GUIDE = """Open Home 3D {version}     Example homes
======================================

Explore in a browser
--------------------
Extract the folder and open Willow-tour.html in Chromium or Firefox. Drag
to orbit, choose Walk, then use WASD or the arrow keys to reach the stairs.
Click the small plan to jump to a clear spot. Use Saved views to visit the
living room. Use J and L to turn, I and K to look up or down. The info
button lets you switch between English, French, German and Spanish.
Each tour works offline as a single file.

For editing, open an .oh3d file in Open Home 3D on Linux. Use File > Save as
to keep the example intact. Editor.png shows the starting workspace.

Alder apartment     Try a different kitchen
--------------------------------------------
Start in Alder.oh3d. In Assistant, enter

  Move the kitchen against the north wall and add an island

Inspect the preview, apply the change and try Undo. Alder-kitchen.oh3d
shows the resulting arrangement. Compare the PDFs or open each tour to
check the walking space beside the island. Alder-kitchen.json records
the individual edits for the original Alder project.

Two rooms     Check the printed dimensions
------------------------------------------
Compare Two-rooms.pdf and Two-rooms-moved.pdf. The shared wall moved
250 mm to the right. The 900 mm door stayed attached. The clear floor
areas changed from 12 and 9 square metres to 12.75 and 8.25. Print at
actual size to measure the unchanged 3 m depth as 60 mm at 1:50.
Two-rooms-tour.html lets you walk through the original doorway.

Willow house     Follow the camera
-----------------------------------
The ground-floor and upstairs PDFs show both ends of a straight flight.
Willow-lounge.png is a still from the first saved view. Willow-panorama.png
covers 360 degrees. Willow-walk.mp4 follows the path between the two
ground-floor views. Adjust or reorder them in the render window.
Willow.glb contains the textured model. Willow-shopping.csv includes
illustrative costs in euros. Replace the rates with local prices.

Rowan townhouse     Read the building section
---------------------------------------------
Rowan-tour.html covers three storeys with turning stairs, a balcony and
a hipped roof. In Rowan-drawings.pdf compare the three plans, four
elevations and two angled sections. These A3 sheets are fitted to paper.
Use a printed scale bar when measuring a fitted drawing.

The meadow outside the windows is by Sergej Majboroda, via Poly Haven
(CC0). All the homes are editable examples created for Open Home 3D.
SHA256SUMS lists the fingerprints of the enclosed files.
"""


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def populate(binary, folder, movie):
    def run(*words):
        return sp.check_output([binary, *words], text=True).strip()

    for name, flag in [("Alder", []), ("Willow", ["--duplex"]), ("Rowan", ["--townhouse"]),
                       ("Two-rooms", ["--prototype"])]:
        path = folder / f"{name}.oh3d"
        run("example", path, *flag)
        report = json.loads(run("check", path, "--walk"))
        routes = report["stair_access"]
        if any(s["blocked"] is not None for s in routes):
            raise RuntimeError(f"Blocked stairs in {name}")
        print(f"Checked {name} and {len(routes)} stair routes", flush=True)

    for name, tag, request in [
        ("Alder", "kitchen", "Move the kitchen against the north wall and add an island"),
        ("Two-rooms", "moved", "Move id 8 east 250 mm"),
    ]:
        source = folder / f"{name}.oh3d"
        edits = folder / f"{name}-{tag}.json"
        edits.write_text(run("suggest", source, request)+"\n")
        dest = edits.with_suffix(".oh3d")
        run("apply", source, edits, dest)
        run("check", dest)

    for name in ("Alder", "Alder-kitchen", "Two-rooms", "Two-rooms-moved"):
        run("export", folder / f"{name}.oh3d", folder / f"{name}.pdf", "--scale", "50")
    for name in ("Alder", "Alder-kitchen", "Two-rooms", "Willow", "Rowan"):
        run("export", folder / f"{name}.oh3d", folder / f"{name}-tour.html", "--all")

    run("export", folder / "Rowan.oh3d", folder / "Rowan-drawings.pdf", "--all", "--view", "set",
        "--paper", "a3", "--angle", "24", "--section", "0.53", "--section-b", "0.44", "--fit")
    willow = folder / "Willow.oh3d"
    for level, label in [("1", "ground"), ("2", "upstairs")]:
        run("export", willow, folder / f"Willow-{label}.pdf", "--scale", "50", "--level", level)
    for output in ["Willow.glb", "Willow-shopping.csv"]:
        run("export", willow, folder / output, "--all")
    for filename, options in [
        ("Willow-lounge.png", ["--shot", "1", "--width", "1440", "--samples", "32"]),
        ("Willow-panorama.png", ["--shot", "1", "--panorama", "--width", "2560", "--samples", "16"]),
        ("Willow-walk.mp4", ["--width", "960", "--fps", "24", "--seconds", "5", "--samples", "4"]),
    ]:
        print("Rendering", filename, flush=True)
        if filename.endswith(".mp4"):
            # Keep the expensive movie checkpoint outside the disposable
            # staging folder. A rerun verifies every previously rendered frame.
            run("render", willow, movie, "--device", "cpu", "--all", "--resume", *options)
            movie.rename(folder / filename)
        else:
            run("render", willow, folder / filename, "--device", "cpu", "--all", *options)


def pack(binary, out):
    release = sp.check_output([binary, "--version"], text=True).strip()
    if not re.fullmatch(r"Open Home 3D \d+\.\d+\.\d+", release):
        raise ValueError(f"Unexpected version {release!r}")
    version = release.split()[-1]
    name = f"Open-Home-3D-{version}-examples"
    out.mkdir(exist_ok=True, parents=True)
    for filename in ["preview", name+".zip", name+".zip.sha256"]:
        if (out / filename).exists():
            raise FileExistsError(f"Choose an empty output directory to keep {filename}.")
    movie = out / f".{name}-Willow.mp4"
    with tempfile.TemporaryDirectory(dir=out, prefix=".open-home3d-examples-") as stage:
        work = Path(stage)
        folder = work / "preview"
        folder.mkdir()
        (folder / "START-HERE.txt").write_text(GUIDE.format(version=version))
        shutil.copyfile(ROOT / "docs/images/alder.png", folder / "Editor.png")
        populate(binary, folder, movie)
        members = sorted(folder.iterdir())
        sums = folder / "SHA256SUMS"
        sums.write_text("".join(f"{checksum(path)}  {path.name}\n" for path in members))
        archive = work / (name+".zip")
        with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED) as z:
            for path in [*members, sums]:
                z.write(path, name+"/"+path.name)
        with zipfile.ZipFile(archive) as z:
            if z.testzip() is not None:
                raise RuntimeError("The completed ZIP could not be verified.")
        digest = work / (archive.name+".sha256")
        digest.write_text(f"{checksum(archive)}  {archive.name}\n")
        for path in (folder, archive, digest):
            path.rename(out / path.name)
        print(out / archive.name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/open-home3d")
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    pack(args.binary.resolve(), args.output.resolve())
