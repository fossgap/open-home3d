#!/usr/bin/env python3
"""Exercise the packaged renderer on a selected Vulkan device with CPU references."""
import argparse
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile
import time
from tour_fixtures import lamp_panel
from PIL import Image, ImageChops, ImageStat

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", nargs="?", type=Path, default=Path("target/release/open-home3d"))
parser.add_argument("--adapter", default=os.environ.get("OH3D_GPU", ""))
parser.add_argument("--hardware", action="store_true", help="Require a physical GPU")
parser.add_argument("--report", type=Path)
args = parser.parse_args()
binary = args.binary.resolve()


def run(*words, device=args.adapter, fail=False):
    result = sp.run([binary, *words], text=True, capture_output=True, timeout=180,
                    env={**os.environ, "OH3D_GPU": device})
    if (result.returncode != 0) != fail or result.returncode < 0:
        raise RuntimeError(f"{words} exited {result.returncode}\n{result.stderr}")
    return result


devices = json.loads(run("render-devices").stdout)
adapter = next((d for d in devices if args.adapter.lower() in d["name"].lower()), None)
if not adapter or args.hardware and adapter["type"] not in ("IntegratedGpu", "DiscreteGpu"):
    raise SystemExit(f"No matching {'physical ' if args.hardware else ''}Vulkan device. Available {devices}")
report = {"version": run("--version").stdout.strip(), "adapter": adapter, "tests": []}
with tempfile.TemporaryDirectory() as work:
    folder = Path(work)
    home = folder / "Alder.oh3d"
    run("example", home)
    original = home.read_bytes()
    rail = folder / "Rail.oh3d"
    lamp_panel(home, rail)
    # Strongly coloured hemispheres catch a swapped axis or a wrong offset
    # between the display map, diffuse map and subsequent material textures.
    source = folder / "Demi-tour · 180°.png"
    world = Image.new("RGB", (192, 96), (255, 195, 91))
    world.paste((70, 131, 244), (0, 0, 96, 96))
    world.save(source)
    for name, options, samples, maximum in [
        ("studio", [], "1", 1.0),
        ("rail", ["--shot", "1"], "4", 1.0),
        ("entrance", ["--walk"], "8", 5.0),
        ("panorama", ["--panorama"], "4", 5.0),
        ("local", ["--panorama", "--sky", source, "--sky-angle", "111", "--sky-ev", "-1.2"], "4", 5.0),
    ]:
        result = {"view": name, "samples": int(samples)}
        images = []
        for device in ["cpu", "gpu"]:
            image = folder / f"{name}-{device}.png"
            started = time.monotonic()
            proc = run("render", rail if name == "rail" else home, image, "--device", device, "--width", "384",
                       "--samples", samples, *options)
            result[f"{device}_seconds"] = round(time.monotonic() - started, 4)
            assert ("Rendered with CPU" if device == "cpu" else adapter["name"]) in proc.stderr, proc.stderr
            with Image.open(image) as f:
                assert f.size == (384, 192 if "--panorama" in options else 216)
                if name == "rail":
                    r, g, b = f.convert("RGB").getpixel((192, 108))
                    assert r > max(135, g*1.5, b*1.5), (r, g, b)
                if name == "local":
                    assert source.name in f.info["Environment"]
                    assert str(folder) not in f.info["Environment"]
                elif name != "studio":
                    assert "Sergej Majboroda" in f.info["Environment"]
                    assert "CC0" in f.info["Environment"]
                images.append(f.convert("RGB"))
        change = ImageChops.difference(*images)
        result["mean_absolute_error"] = round(sum(ImageStat.Stat(change).mean) / 3, 4)
        assert result["mean_absolute_error"] < maximum, result
        report["tests"].append(result)
    assert home.read_bytes() == original
    with Image.open(folder / "panorama-cpu.png") as original_sky:
        diff = ImageChops.difference(original_sky.convert("RGB"), images[0])
        assert sum(ImageStat.Stat(diff).mean) > 10
    for option, value in [("--sky-ev", "nan"), ("--sky-ev", "-3.1"), ("--sky-angle", "181")]:
        run("render", home, image, "--force", option, value, fail=True)
    # Force a missing adapter. A forced job must fail cleanly and an automatic
    # job must be able to finish the same job with the CPU.
    old = image.read_bytes()
    impossible = "oh3d-test-no-matching-adapter"
    run("render", home, image, "--device", "gpu", "--force", device=impossible, fail=True)
    assert image.read_bytes() == old
    fallback = run("render", home, image, "--width", "128", "--device", "auto", "--force", device=impossible)
    assert "Rendered with CPU" in fallback.stderr
    movie = folder / "walk.mp4"
    run("example", home, "--duplex", "--force")
    proc = run("render", home, movie, "--device", "gpu", "--width", "192", "--all",
               "--seconds", "1", "--fps", "6", "--samples", "4")
    assert adapter["name"] in proc.stderr
    probe = sp.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                             "stream=codec_name,nb_frames,width,height", "-of", "json", movie],
                            text=True, timeout=10)
    comment = sp.check_output(["ffprobe", "-v", "error", "-show_entries", "format_tags=comment",
                               "-of", "json", movie], text=True, timeout=10)
    assert "Sergej Majboroda" in json.loads(comment)["format"]["tags"]["comment"]
    stream = json.loads(probe)["streams"][0]
    assert stream["codec_name"] in ("h264", "av1")
    assert (stream["nb_frames"], stream["width"], stream["height"]) == ("6", 192, 108)
    frames = sp.check_output(["ffmpeg", "-v", "error", "-i", movie, "-f", "rawvideo",
                              "-pix_fmt", "rgb24", "-"], timeout=20)
    n = 192 * 108 * 3
    assert len(frames) == n * 6 and frames[:n] != frames[-n:]
    report["movie"] = stream
text = json.dumps(report, indent=2)
print(text)
if args.report:
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(text+"\n", encoding="utf-8")
