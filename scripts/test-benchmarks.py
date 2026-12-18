#!/usr/bin/env python3
"""Measure a full-window tour on an isolated X server.

For hardware trials, run the editor's --benchmark mode directly in the
target Wayland or X11 session. Xvfb can select a software graphics driver.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

from PIL import ImageGrab, ImageStat

parser = argparse.ArgumentParser()
parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
parser.add_argument("--out", type=Path, default=Path("target/performance"))
parser.add_argument("--frames", type=int, default=120)
parser.add_argument("--items", type=int, choices=(200, 1000),
                    help="Run just one size. The default runs both.")
parser.add_argument("--quality", choices=("auto", "full", "draft", "both"), default="auto")
args = parser.parse_args()
if os.environ.get("OH3D_BENCH_DISPLAY") != "private":
    env = os.environ.copy()
    for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET", "OH3D_DRAFT"):
        env.pop(key, None)
    env.update(OH3D_BENCH_DISPLAY="private", OH3D_SIZE="1920x1080",
               WINIT_UNIX_BACKEND="x11", X11_SCALE_FACTOR="1")
    sys.exit(sp.call(["xvfb-run", "-a", "-s", "-screen 0 1920x1080x24 -nolisten tcp",
                      sys.executable, *sys.argv], env=env))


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
            while proc.poll() is None and time.monotonic() - start < 1.90:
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
    assert result["objects"] == count and result["frames"] == args.frames
    assert result["viewport"] == [1920,1080]
    assert result["distance_mm"] == 11500
    if quality == "full":
        assert not result["draft"] and result["render_size"] == result["viewport"]
    name.with_suffix(".json").write_text(json.dumps(result, indent=2)+"\n")
    print(json.dumps(result), flush=True)


args.out.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory() as temp:
    os.environ.update(XDG_RUNTIME_DIR=temp, XDG_STATE_HOME=temp+"/state", XDG_CONFIG_HOME=temp+"/config")
    for mode in (["auto", "full"] if args.quality == "both" else [args.quality]):
        for n in ([args.items] if args.items else (200, 1000)):
            measure(n, mode)
