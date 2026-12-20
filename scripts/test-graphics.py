#!/usr/bin/env python3
"""Unit tests for rejecting incomplete or misclassified benchmark evidence."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import runpy
import tempfile
import unittest

from graphics import VENDORS, busy_percent, physical

suite = runpy.run_path(str(Path(__file__).with_name("test-hardware.py")))


class LoadTests(unittest.TestCase):
    def test_measurement_handles_unavailable_or_reset_kernel_counters(self):
        self.assertEqual(busy_percent((1100, 620), (1500, 720)), 25.0)
        for end in (None, (1100, 620), (960, 450), (1200, 800), (1500, 530)):
            self.assertIsNone(busy_percent((1100, 620), end))
        self.assertIsNone(busy_percent(None, (1100, 620)))


def fixture(vendor=0x1002, session="x11", kind="DiscreteGpu"):
    # Deliberately fictitious device, only for exercising audit logic in memory.
    gpu = {"vendor": vendor, "device": 42, "name": "Fixture", "backend": "Vulkan", "type": kind}
    driver = {0x1002: "amdgpu", 0x8086: "i915", 0x10de: "nvidia"}[vendor]
    device = {"vendor": vendor, "device": gpu["device"], "driver": driver}
    report = {
        "version": "test", "session": session, "binary_sha256": hashlib.sha256(b"fixture").hexdigest(),
        "render": {
            "adapter": gpu, "version": "Open Home 3D test",
            "tests": [{"view": view, "mean_absolute_error": 0.1} for view in ("studio", "rail", "local", "entrance", "panorama")],
            "movie": {"codec_name": "h264", "nb_frames": "6"},
        },
    }
    for api in ("Vulkan", "Gl"):
        report[api] = {}
        for n in (200, 1000):
            report[api][str(n)] = dict(
                version="test", display=session, environment="desktop", session=session,
                quality="auto", vsync_requested=False, triangles=n*400, warmup_frames=21,
                median_frame_ms=16.5, p95_frame_ms=18.3, p99_frame_ms=26.2,
                adapter=api+" · Fixture", driver="fixture", vendor=device["vendor"], drm_devices=[device],
                device_type="Other" if api == "Gl" else gpu["type"], device=device["device"], software=False,
                objects=n, frames=300, distance_mm=11500, viewport=[1920,1080], render_size=[1920,1080],
                mean_fps=60., slowest_fps=30., frames_over_33ms=0, rss_kib=40000, startup_to_ui_ms=150,
            )
    return report


class Evidence(unittest.TestCase):
    def test_device_types(self):
        result = fixture()["Gl"]["200"]
        self.assertTrue(physical(result))
        for change in (dict(software=True), dict(device_type="Cpu"), dict(device_type="VirtualGpu"),
                       dict(vendor=0x8086), dict(drm_devices=[]), dict(adapter="Gl · llvmpipe"),
                       dict(drm_devices=[dict(vendor=0x1002, driver="virtio_gpu")])):
            self.assertFalse(physical({**result, **change}), change)

    def test_gl_must_match_the_selected_device_even_when_the_vendor_matches(self):
        report = fixture()
        gl = report["Gl"]["200"]
        gl["device"] = 0
        self.assertEqual(suite["audit"](report), (VENDORS[0x1002], "x11"))
        node, = gl["drm_devices"]
        gl["drm_devices"] = [dict(node, device=43), dict(node, driver="virtio_gpu")]
        with self.assertRaisesRegex(ValueError, "requested physical GPU"):
            suite["audit"](report)
        gl.update(device=43, drm_devices=[node])
        with self.assertRaisesRegex(ValueError, "requested physical GPU"):
            suite["audit"](report)

    def test_native_session_and_size_requirements(self):
        self.assertEqual(suite["audit"](fixture()), (VENDORS[0x1002], "x11"))
        for change in (dict(display="Wayland"), dict(session="wayland"), dict(render_size=[896,504]),
                       dict(environment="Xvfb"), dict(frames=299), dict(software=True), dict(device=43),
                       dict(objects=100), dict(version="old"), dict(mean_fps=59.9), dict(quality="draft"),
                       dict(mean_fps=float("inf")), dict(p95_frame_ms=8.), dict(p99_frame_ms=99.),
                       dict(device_type="IntegratedGpu"), dict(vsync_requested=True), dict(warmup_frames=12),
                       dict(frames_over_33ms=1), dict(slowest_fps=29.99)):
            report = fixture()
            report["Vulkan"]["200"].update(change)
            with self.assertRaises(ValueError, msg=str(change)):
                suite["audit"](report)

    def test_missing_offline_or_mismatched_scene_is_rejected(self):
        for i in range(5):
            report = fixture()
            del report["render"]["tests"][i]
            with self.assertRaisesRegex(ValueError, "CPU and GPU"):
                suite["audit"](report)
        report = fixture()
        report["Gl"]["200"]["triangles"] += 1
        with self.assertRaisesRegex(ValueError, "geometry"):
            suite["audit"](report)

    def test_integrated_run_and_executable_digest(self):
        with tempfile.TemporaryDirectory() as temp:
            paths = []
            for vendor in VENDORS:
                for session in ("x11", "wayland"):
                    path = Path(temp)/f"{vendor}-{session}.json"
                    path.write_text(json.dumps(fixture(vendor, session)))
                    paths.append(path)
            with self.assertRaisesRegex(ValueError, "integrated"):
                suite["verify"](paths)
            integrated = Path(temp)/f"{0x8086}-wayland.json"
            integrated.write_text(json.dumps(fixture(0x8086, "wayland", "IntegratedGpu")))
            binary = Path(temp)/"build"
            binary.write_bytes(b"fixture")
            with contextlib.redirect_stdout(io.StringIO()):
                suite["verify"](paths, binary)
            binary.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "tested binary differs"):
                suite["verify"](paths, binary)
            other = fixture(0x8086, "wayland", "IntegratedGpu")
            other["binary_sha256"] = hashlib.sha256(b"changed").hexdigest()
            integrated.write_text(json.dumps(other))
            with self.assertRaisesRegex(ValueError, "same release"):
                suite["verify"](paths)

    def test_repeated_files_do_not_cover_other_platforms(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)/"fixture.json"
            path.write_text(json.dumps(fixture()))
            with self.assertRaisesRegex(ValueError, "Missing physical runs"):
                suite["verify"]([path, path])


if __name__ == "__main__":
    unittest.main()
