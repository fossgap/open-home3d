"""Check the actual graphics API and driver log even if the captures look right."""
import os
import re
import sys
from pathlib import Path


VENDORS = {0x1002: "AMD", 0x10de: "NVIDIA", 0x8086: "Intel"}


def cpu_ticks():
    """Aggregate counters only. No process names, paths or desktop contents."""
    try:
        with Path("/proc/stat").open() as counters:
            row = counters.readline().split()
        if len(row) < 9 or row[0] != "cpu":
            return None
        # Guest time is already counted in user time. Leave iowait separate
        # from busy work and skip intervals with invalid counter deltas.
        ticks = [int(value) for value in row[1:9]]
        return sum(ticks), sum(ticks[:3]) + ticks[5] + ticks[6]
    except (OSError, ValueError):
        return None


def busy_percent(before, after):
    if before is None or after is None:
        return None
    total, used = after[0] - before[0], after[1] - before[1]
    if total < 1 or not 0 <= used <= total:
        return None
    return round(100 * used / total, 2)


def physical(result, *, expected_device=None):
    """Report wgpu hardware types. GL may require matching kernel evidence."""
    renderer = result["adapter"].lower()
    if result["software"] or any(word in renderer for word in
                                 ("llvmpipe", "softpipe", "swiftshader", "virgl", "virtio", "lavapipe")):
        return False
    # A vendor match alone can identify the wrong GPU in a multi-GPU system.
    # GL sometimes reports device zero. In that case check the open DRM node.
    if expected_device is not None and result["device"] not in (0, expected_device):
        return False
    known = result["device_type"] in ("IntegratedGpu", "DiscreteGpu")
    if known and (expected_device is None or result["device"] == expected_device):
        return True
    # wgpu-hal 26 has no direct way to identify a discrete GPU with GL.
    # Require a matching open graphics node and an actual GPU driver.
    drivers = {0x1002: ("amdgpu", "radeon"), 0x10de: ("nvidia", "nouveau"), 0x8086: ("i915", "xe")}
    return (renderer.startswith("gl · ") and (known or result["device_type"] == "Other")
            and any(node["vendor"] == result["vendor"]
                    and (expected_device is None or node["device"] == expected_device)
                    and node["driver"] in drivers.get(node["vendor"], ())
                    for node in result.get("drm_devices", [])))


def check_log(path):
    log = re.sub(r"\x1b\[[0-9;]*m", "", Path(path).read_text(errors="replace"))
    errors = [line for line in log.splitlines()
              if "wgpu-hal heuristics" in line or "wgpu error: Validation Error" in line
              or " ERROR wgpu" in line or " ERROR bevy_render" in line
              or "Could not initialise the Wayland graphics surface" in line
              or "Unexpected Bevy cube shadow shader" in line
              or "panicked at " in line]
    if errors:
        raise RuntimeError(f"{path} contains renderer errors\n" + "\n".join(errors[:4]))
    expected = {"gl": "Gl", "vulkan": "Vulkan"}.get(os.getenv("WGPU_BACKEND"))
    if expected and f"backend: {expected}" not in log:
        raise RuntimeError(f"{path} does not show the requested {expected} adapter")


def check_wayland_images(directory):
    """Presentation can succeed while the default GL draw buffer is empty."""
    from PIL import Image, ImageChops, ImageStat
    split, preview = (Image.open(Path(directory) / name).convert("RGB")
                      for name in ("split.png", "print.png"))
    assert split.size == preview.size == (1280, 720)
    colors = split.crop((0, 0, 1280, 48)).getcolors(1280 * 48)
    assert sum(n for n, rgb in colors if rgb == (24, 43, 69)) > 16000, "Expected the editor title bar"
    assert ImageStat.Stat(split.crop((750, 160, 1279, 665))).stddev[0] > 18, "Empty 3D viewport"
    assert sum(ImageStat.Stat(ImageChops.difference(split, preview)).mean) > 20, "Print preview did not open"
    print("Wayland split view and print preview passed")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--wayland"]:
        check_log(Path(sys.argv[2]) / "wayland.log")
        check_wayland_images(sys.argv[2])
    else:
        for logfile in sys.argv[1:]:
            check_log(logfile)
