#!/usr/bin/env python3
"""Verify one native Linux graphics session, or audit a collection of session reports.

Run only on the workstation under test. No input injection, screen capture, network
access or changes to the user's editor settings are involved.
"""
import argparse
import hashlib
import json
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
    offline = report["render"]
    device = offline["adapter"]
    check(device["type"] in ("IntegratedGpu", "DiscreteGpu"), "A physical Vulkan device is required.")
    vendor = VENDORS.get(device["vendor"])
    check(vendor, "Vulkan adapter has no matching GPU vendor.")
    check(device["backend"] == "Vulkan", "Missing compute backend.")
    errors = {t["view"]: t["mean_absolute_error"] for t in offline["tests"]}
    for name, limit in [("studio", 1.), ("entrance", 5.), ("panorama", 5.)]:
        check(0 <= errors[name] < limit, f"CPU and GPU differ in {name}.")
    check(offline["movie"]["codec_name"] == "h264" and offline["movie"]["nb_frames"] == "6",
          "GPU movie test incomplete.")
    for api in ("Vulkan", "Gl"):
        for count in (200, 1000):
            r = report[api][str(count)]
            name = f"{vendor} {session} {api} {count}"
            check(r["environment"] == "desktop" and r["session"] == session and r["display"].lower() == session,
                  f"{name} used a different desktop or a nested session.")
            check(r["adapter"].startswith(api + " · ") and physical(r), f"{name} did not use physical graphics.")
            check(r["vendor"] == device["vendor"], f"{name} selected a different GPU manufacturer.")
            if api == "Vulkan":
                check(r["device"] == device["device"] and r["adapter"] == "Vulkan · " + device["name"],
                      f"{name} and the offline renderer used different cards.")
            check(r["version"] == report["version"] and offline["version"].endswith(r["version"]),
                  f"{name} used a different build.")
            check(r["objects"] == count and r["frames"] >= 300 and r["distance_mm"] == 11500,
                  f"{name} did not complete the walk.")
            check(r["viewport"] == r["render_size"] == [1920, 1080], f"{name} was not native 1080p.")
            check(r["rss_kib"] > 0 and r["startup_to_ui_ms"] > 0 and r["driver"].strip(),
                  f"{name} is missing system information.")
            check(0 < r["slowest_fps"] <= r["mean_fps"], f"{name} has invalid frame timing.")
            if count == 200 and api == "Vulkan":
                check(r["mean_fps"] >= 60 and r["slowest_fps"] >= 30 and r["frames_over_33ms"] == 0,
                      f"{name} missed the 60 FPS mean or 30 FPS minimum.")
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
    for key in ("OH3D_COMPOSITE", "OH3D_FAST_WALK", "WGPU_ADAPTER_NAME", "WGPU_FORCE_FALLBACK_ADAPTER"):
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


def verify(paths):
    passed = set()
    binaries = set()
    for path in paths:
        result = json.loads(path.read_text())
        key = audit(result)
        passed.add(key)
        binaries.add(result["binary_sha256"])
    check(len(binaries) == 1, "Hardware reports must use the same release binary.")
    missing = sorted(TARGETS - passed)
    check(not missing, "Missing physical runs for " + ", ".join(" ".join(row) for row in missing))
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
    args = parser.parse_args()
    try:
        verify(args.verify) if args.verify else collect(args)
    except (ValueError, KeyError, TypeError, OSError, sp.SubprocessError) as error:
        sys.exit(f"Hardware verification failed. {error}")
