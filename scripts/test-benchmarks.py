#!/usr/bin/env python3
"""Measure a moving tour on a private X server or an explicit hardware session."""
import argparse
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

parser = argparse.ArgumentParser()
parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
parser.add_argument("--out", type=Path, default=Path("target/performance"))
parser.add_argument("--frames", type=int, default=120)
parser.add_argument("--items", type=int, choices=(200, 1000),
                    help="Run just one size. The default runs both.")
parser.add_argument("--quality", choices=("auto", "full", "draft", "both"), default="auto")
parser.add_argument("--hardware", action="store_true",
                    help="Run directly in a physical 1080p desktop session without screen capture.")
parser.add_argument("--gate", action="store_true",
                    help="Require native 1080p and a 60 FPS mean / 30 FPS minimum in the 200-item scene.")
args = parser.parse_args()
if args.gate and (args.items == 1000 or args.frames < 120):
    parser.error("The performance gate needs the 200-item scene and at least 120 frames.")
if args.hardware:
    if not os.getenv("WAYLAND_DISPLAY") and not os.getenv("DISPLAY"):
        parser.error("A Wayland or X11 desktop is required for a hardware run.")
    os.environ.update(OH3D_SIZE="1920x1080", OH3D_BENCH_FULLSCREEN="1")
    os.environ.pop("OH3D_DRAFT",None)
elif os.environ.get("OH3D_BENCH_DISPLAY") != "private":
    env = os.environ.copy()
    for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET", "OH3D_DRAFT"):
        env.pop(key, None)
    env.update(OH3D_BENCH_DISPLAY="private", OH3D_SIZE="1920x1080",
               WINIT_UNIX_BACKEND="x11", X11_SCALE_FACTOR="1")
    sys.exit(sp.call(["xvfb-run", "-a", "-s", "-screen 0 1920x1080x24 -nolisten tcp",
                      sys.executable, *sys.argv], env=env))


if not args.hardware:
    from PIL import ImageGrab, ImageStat


def measure(count, quality):
    name = args.out / f"{quality}-{count}"
    env = os.environ.copy()
    if quality != "auto":
        env["OH3D_DRAFT"] = "1" if quality == "draft" else "0"
    with name.with_suffix(".log").open("w") as log:
        start = time.monotonic()
        proc = sp.Popen([args.binary, "--benchmark", str(count), str(args.frames)],
                        env=env, stdout=sp.PIPE, stderr=log, text=True)
        try:
            # Measure first visible geometry separately from the editor's own
            # first UI callback. Sample only the middle of the private display
            # during warmup, never during the subsequent timed traversal.
            visible = None
            while not args.hardware and proc.poll() is None and time.monotonic() - start < 1.90:
                shot = ImageGrab.grab(bbox=(660, 300, 1260, 780), xdisplay=env["DISPLAY"])
                if max(ImageStat.Stat(shot).stddev) > 9:
                    visible = (time.monotonic()-start)*1000
                    break
                time.sleep(.015)
            output, _ = proc.communicate(timeout=300)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
    if proc.returncode:
        raise RuntimeError(name.with_suffix(".log").read_text()[-1600:])
    result = json.loads(output)
    result["observed_first_image_ms"] = visible
    result["display"] = ("Wayland" if env.get("WAYLAND_DISPLAY") else "X11") if args.hardware else "Xvfb"
    name.with_suffix(".json").write_text(json.dumps(result, indent=2)+"\n")
    print(json.dumps(result), flush=True)
    assert result["objects"] == count and result["frames"] == args.frames
    assert result["viewport"] == [1920,1080]
    assert result["distance_mm"] == 11500
    if args.hardware and result["device_type"] not in ("IntegratedGpu", "DiscreteGpu"):
        raise RuntimeError("Driver did not report a physical graphics adapter. Saved diagnostic JSON.")
    if quality == "full":
        assert not result["draft"] and not result["direct_walk"]
        assert result["render_size"] == result["viewport"]
    if result["direct_walk"]:
        assert result["render_size"] == result["viewport"] and not result["shadows"]
    if not args.hardware and visible is None:
        raise RuntimeError("No visible geometry detected during warmup")
    if args.gate and count == 200 and (
        result["render_size"] != result["viewport"] or result["mean_fps"] < 60 or
        result["slowest_fps"] < 30
    ):
        return f"{name} missed the 1080p, 60 FPS mean or 30 FPS minimum target."


args.out.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory() as temp:
    if not args.hardware:
        os.environ["XDG_RUNTIME_DIR"] = temp
    os.environ.update(XDG_STATE_HOME=temp+"/state", XDG_CONFIG_HOME=temp+"/config")
    failures = []
    for mode in (["auto", "full"] if args.quality == "both" else [args.quality]):
        for n in ([args.items] if args.items else (200, 1000)):
            error = measure(n, mode)
            if error:
                failures.append(error)
    if failures:
        sys.exit("\n".join(failures))
