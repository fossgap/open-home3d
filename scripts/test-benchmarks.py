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

import benchmark_display
from graphics import busy_percent, check_log, cpu_ticks, physical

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
parser.add_argument("--platform", choices=("x11", "wayland"),
                    help="Linux window system. Wayland uses nested Cage unless --hardware is specified.")
parser.add_argument("--adapter", default=os.environ.get("WGPU_ADAPTER_NAME", ""),
                    help="Require a specific device by exact adapter name.")
parser.add_argument("--drag", action="store_true", help="Also test 40 mouse drags per size on a private display.")
parser.add_argument("--drag-only", action="store_true", help="Only run the isolated drag test.")
args = parser.parse_args()
args.drag |= args.drag_only
if args.hardware and args.drag:
    parser.error("Pointer input is only available in isolated display tests.")
if args.gate and (args.items == 1000 or (args.frames < 120 and not args.drag_only)):
    parser.error("The gate needs the 200-item scene and at least 120 frames for the walk.")
if not args.platform:
    args.platform = "wayland" if args.hardware and os.getenv("WAYLAND_DISPLAY") else "x11"
if args.adapter:
    os.environ["WGPU_ADAPTER_NAME"] = args.adapter
if not args.hardware:
    benchmark_display.relaunch()
    from PIL import ImageGrab, ImageStat


def measure(count, quality, client):
    name = args.out / f"{quality}-{count}"
    env = client.copy()
    if quality != "auto":
        env["OH3D_DRAFT"] = "1" if quality == "draft" else "0"
    with name.with_suffix(".log").open("w") as log:
        baseline = cpu_ticks()
        if baseline is not None:
            time.sleep(.5)
        idle_sample = cpu_ticks()
        start = time.monotonic()
        proc = sp.Popen([args.binary, "--benchmark", str(count), str(args.frames)],
                        env=env, stdout=sp.PIPE, stderr=log, text=True)
        try:
            # Measure first visible geometry separately from the editor's own
            # first UI callback. Sample only the middle of the private display
            # during warmup, never during the subsequent timed traversal.
            visible = None
            while not args.hardware and proc.poll() is None and time.monotonic() - start < 1.90:
                shot = ImageGrab.grab(bbox=(660, 300, 1260, 780), xdisplay=os.environ["DISPLAY"])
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
    result["quality"] = quality
    result["cpu_count"] = os.cpu_count()
    result["host_busy_before_pct"] = busy_percent(baseline, idle_sample)
    result["host_busy_during_pct"] = busy_percent(idle_sample, cpu_ticks())
    result["vsync_requested"] = env.get("OH3D_VSYNC") != "0"
    result["observed_first_image_ms"] = visible
    result["session"] = os.environ.get("XDG_SESSION_TYPE") if args.hardware else "private"
    result["environment"] = ("desktop" if args.hardware else
                             "Cage on Xvfb" if args.platform == "wayland" else "Xvfb")
    name.with_suffix(".json").write_text(json.dumps(result, indent=2)+"\n")
    print(json.dumps(result), flush=True)
    check_log(name.with_suffix(".log"))
    assert result["display"].lower() == args.platform, "Window system mismatch"
    if args.adapter and result["adapter"].partition(" · ")[2].lower() != args.adapter.lower():
        raise RuntimeError(f"Adapter mismatch. Expected {args.adapter}, got {result['adapter']}.")
    assert result["objects"] == count and result["frames"] == args.frames
    assert result["viewport"] == [1920,1080]
    assert result["distance_mm"] == 11500
    if args.hardware and not physical(result):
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
with tempfile.TemporaryDirectory() as temp, benchmark_display.session(args, temp) as (client, outer):
    failures = []
    sizes = [args.items] if args.items else (200, 1000)
    if not args.drag_only:
        for mode in (["auto", "full"] if args.quality == "both" else [args.quality]):
            for n in sizes:
                error = measure(n, mode, client)
                if error:
                    failures.append(error)
    if args.drag:
        probe = Path(temp) / "probe"
        sp.run(["cc", "-O2", "-Wall", Path(__file__).with_name("drag-probe.c"),
                "-lXtst", "-lX11", "-lm", "-o", probe], check=True)
        for n in sizes:
            result = json.loads(benchmark_display.drag(args.binary, n, args.out, client, outer, probe))
            result["display"] = args.platform
            result["environment"] = "Cage on Xvfb" if outer else "Xvfb"
            text = json.dumps(result)
            (args.out / f"{n}-drag.json").write_text(text+"\n")
            print(text, flush=True)
            check_log(args.out / f"{n}-latency.log")
            assert result["samples"] == 40 and result["items"] == n
            if args.gate and n == 200 and result["p95_ms"] > 50:
                failures.append(f"{n} items missed the 50 ms visible feedback target.")
    if failures:
        sys.exit("\n".join(failures))
