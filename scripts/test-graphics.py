#!/usr/bin/env python3
"""Unit tests for rejecting incomplete or misclassified benchmark evidence."""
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


def fixture():
    # Deliberately fictitious device, only for exercising audit logic in memory.
    gpu = {"vendor": 0x1002, "device": 42, "name": "Fixture", "backend": "Vulkan", "type": "DiscreteGpu"}
    device = {"vendor": gpu["vendor"], "device": gpu["device"], "driver": "amdgpu"}
    report = {
        "version": "test", "session": "x11", "binary_sha256": "fixture",
        "render": {
            "adapter": gpu, "version": "Build test",
            "tests": [{"view": view, "mean_absolute_error": 0.1} for view in ("studio", "entrance", "panorama")],
            "movie": {"codec_name": "h264", "nb_frames": "6"},
        },
    }
    for api in ("Vulkan", "Gl"):
        report[api] = {}
        for n in (200, 1000):
            report[api][str(n)] = dict(
                version="test", display="X11", environment="desktop", session="x11",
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

    def test_native_session_and_size_requirements(self):
        self.assertEqual(suite["audit"](fixture()), (VENDORS[0x1002], "x11"))
        for change in (dict(display="Wayland"), dict(session="wayland"), dict(render_size=[896,504]),
                       dict(environment="Xvfb"), dict(frames=299), dict(software=True), dict(device=43),
                       dict(objects=100), dict(version="old"), dict(mean_fps=59.9),
                       dict(frames_over_33ms=1), dict(slowest_fps=29.99)):
            report = fixture()
            report["Vulkan"]["200"].update(change)
            with self.assertRaises(ValueError, msg=str(change)):
                suite["audit"](report)

    def test_repeated_files_do_not_cover_other_platforms(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)/"fixture.json"
            path.write_text(json.dumps(fixture()))
            with self.assertRaisesRegex(ValueError, "Missing physical runs"):
                suite["verify"]([path, path])


if __name__ == "__main__":
    unittest.main()
