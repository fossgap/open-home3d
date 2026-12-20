#!/usr/bin/env python3
"""Verify one native Linux graphics session, or audit a collection of session reports.

Run only on the workstation under test. No input injection, screen capture, network
access or changes to the user's editor settings are involved.
"""
import argparse
import hashlib
import json
import math
import re
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile

from graphics import VENDORS, physical

SCRIPTS = Path(__file__).parent.resolve()
TARGETS = {(vendor, display) for vendor in VENDORS.values() for display in ("wayland", "x11")}


def check(condition, reason):
    if not condition:
        raise ValueError(reason)


def audit(report):
    """Derive coverage from actual results, never from a directory or requested vendor."""
    session = report["session"]
    check(session in ("wayland", "x11"), "Expected a native Wayland or X11 session.")
    check(re.fullmatch("[0-9a-f]{64}", report["binary_sha256"]), "Invalid release binary digest.")
    offline = report["render"]
    device = offline["adapter"]
    check(device["type"] in ("IntegratedGpu", "DiscreteGpu"), "A physical Vulkan device is required.")
    vendor = VENDORS.get(device["vendor"])
    check(vendor, "Vulkan adapter has no matching GPU vendor.")
    check(device["backend"] == "Vulkan", "Missing compute backend.")
    errors = {t["view"]: t["mean_absolute_error"] for t in offline["tests"]}
    for name, limit in [("studio", 1.), ("rail", 1.), ("entrance", 5.), ("panorama", 5.), ("local", 5.)]:
        check(name in errors and 0 <= errors[name] < limit, f"Missing or mismatched CPU and GPU view {name}.")
    check(offline["movie"]["codec_name"] in ("h264", "av1") and offline["movie"]["nb_frames"] == "6",
          "GPU movie test incomplete.")
    for api in ("Vulkan", "Gl"):
        for count in (200, 1000):
            r = report[api][str(count)]
            name = f"{vendor} {session} {api} {count}"
            check(r["environment"] == "desktop" and r["session"] == session and r["display"].lower() == session,
                  f"{name} used a different desktop or a nested session.")
            check(r["adapter"].startswith(api + " · ") and physical(r, expected_device=device["device"]),
                  f"{name} did not use the requested physical GPU.")
            check(r["vendor"] == device["vendor"], f"{name} selected a different GPU manufacturer.")
            if api == "Vulkan":
                check(r["device_type"] == device["type"], f"{name} reported a different class of GPU.")
                check(r["device"] == device["device"] and r["adapter"] == "Vulkan · " + device["name"],
                      f"{name} and the offline renderer used different cards.")
            check(r["version"] == report["version"] and offline["version"] == "Open Home 3D " + r["version"],
                  f"{name} used a different build.")
            check(r["objects"] == count and r["frames"] >= 300 and r["distance_mm"] == 11500,
                  f"{name} did not complete the walk.")
            check(r["viewport"] == r["render_size"] == [1920, 1080], f"{name} was not native 1080p.")
            check(r["rss_kib"] > 0 and r["startup_to_ui_ms"] > 0 and r["driver"].strip(),
                  f"{name} is missing system information.")
            check(r["quality"] == "auto" and not r["vsync_requested"],
                  f"{name} must use the automatic preview with vertical sync disabled.")
            check(r["triangles"] > count and r["warmup_frames"] >= 20, f"{name} is missing the scene or warmup.")
            check(0 < r["slowest_fps"] <= r["mean_fps"] and math.isfinite(r["mean_fps"]),
                  f"{name} has invalid frame timing.")
            check(0 < r["median_frame_ms"] <= r["p95_frame_ms"] <= r["p99_frame_ms"]
                  <= 1000 / r["slowest_fps"] + 1e-6, f"{name} has inconsistent frame percentiles.")
            check(0 <= r["frames_over_33ms"] <= r["frames"]
                  and (r["slowest_fps"] >= 30) == (r["frames_over_33ms"] == 0),
                  f"{name} has an inconsistent count of frames over 1/30 second.")
            if count == 200 and api == "Vulkan":
                check(r["mean_fps"] >= 60 and r["slowest_fps"] >= 30 and r["frames_over_33ms"] == 0,
                      f"{name} missed the 60 FPS mean or 30 FPS minimum.")
    for count in ("200", "1000"):
        check(report["Vulkan"][count]["triangles"] == report["Gl"][count]["triangles"],
              "The graphics backends used different geometry.")
    return vendor, session


def collect(args):
    binary = args.binary.resolve()
    session = os.getenv("XDG_SESSION_TYPE", "").lower()
    raw = sp.check_output([binary, "render-devices"], text=True, timeout=30)
    devices = [d for d in json.loads(raw) if d["type"] in ("IntegratedGpu", "DiscreteGpu")]
    if args.adapter:
        devices = [d for d in devices if args.adapter.casefold() == d["name"].casefold()]
    check(devices, "No matching physical Vulkan device. Run open-home3d render-devices to inspect adapters.")
    check(session in ("x11", "wayland"), "Start this test in an X11 or Wayland desktop session.")
    check(args.frames >= 300, "Measure at least 300 frames.")
    device = devices[0]
    args.out.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix=f"{session}-", dir=args.out))
    print(f"Saving local diagnostics in {directory}", flush=True)
    result = {"session": session, "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest()}
    env = os.environ.copy()
    for key in ("OH3D_BATCH", "OH3D_COMPOSITE", "OH3D_FAST_WALK", "WGPU_ADAPTER_NAME", "WGPU_FORCE_FALLBACK_ADAPTER"):
        env.pop(key, None)
    # Measure capacity independently of a compositor or 60 Hz display's refresh limit.
    env["OH3D_VSYNC"] = "0"
    for api in ("Vulkan", "Gl"):
        folder = directory / api.lower()
        params = [sys.executable, SCRIPTS / "test-benchmarks.py", binary, "--hardware",
                  "--platform", session, "--frames", str(args.frames), "--out", folder]
        if api == "Vulkan":
            params += ["--adapter", device["name"]]
        sp.run(params, env={**env, "WGPU_BACKEND": api.lower()}, check=True)
        result[api] = {str(n): json.loads((folder / f"auto-{n}.json").read_text()) for n in (200, 1000)}
    result["version"] = result["Vulkan"]["200"]["version"]
    compute = directory / "render.json"
    sp.run([sys.executable, SCRIPTS / "test-render-device.py", binary, "--hardware",
            "--adapter", device["name"], "--report", compute], env=env, check=True)
    result["render"] = json.loads(compute.read_text())
    path = directory / "hardware.json"
    path.write_text(json.dumps(result, indent=2)+"\n")
    print("PASS", *audit(result), path)


def verify(paths, against=None):
    passed = set()
    integrated = []
    geometry = set()
    binaries = set()
    for path in paths:
        result = json.loads(path.read_text())
        key = audit(result)
        passed.add(key)
        geometry.add(tuple(result["Vulkan"][n]["triangles"] for n in ("200", "1000")))
        if result["render"]["adapter"]["type"] == "IntegratedGpu":
            integrated.append(result["render"]["adapter"]["name"])
        binaries.add(result["binary_sha256"])
    check(len(binaries) == 1, "Hardware reports must use the same release binary.")
    if against is not None:
        check(binaries == {hashlib.sha256(against.read_bytes()).hexdigest()},
              "The tested binary differs from the selected release.")
    check(len(geometry) == 1, "Hardware reports contain different test scenes.")
    missing = sorted(TARGETS - passed)
    check(not missing, "Missing physical runs for " + ", ".join(" ".join(row) for row in missing))
    check(integrated, "Missing a native 1080p run on integrated graphics.")
    print("Verified integrated graphics on", ", ".join(sorted(set(integrated))))
    print("All six native driver sessions passed.")
    for vendor, session in sorted(passed):
        print("PASS", vendor, session)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    parser.add_argument("--out", type=Path, default=Path("target/hardware"))
    parser.add_argument("--adapter", help="Exact name from render-devices. Defaults to the first physical device.")
    parser.add_argument("--frames", type=int, default=300)
    parser.add_argument("--verify", nargs="+", type=Path, help="Audit saved hardware.json files instead of launching windows.")
    parser.add_argument("--against", type=Path, help="Match reports to this exact release executable.")
    args = parser.parse_args()
    if args.against and not args.verify:
        parser.error("--against requires --verify")
    try:
        verify(args.verify, args.against) if args.verify else collect(args)
    except (ValueError, KeyError, TypeError, OSError, sp.SubprocessError) as error:
        sys.exit(f"Hardware verification failed. {error}")
