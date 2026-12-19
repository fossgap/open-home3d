"""Check the actual graphics API and driver log even if the captures look right."""
import os
import re
import sys
from pathlib import Path


VENDORS = {0x1002: "AMD", 0x10de: "NVIDIA", 0x8086: "Intel"}


def physical(result):
    """Report wgpu hardware types. GL may require matching kernel evidence."""
    renderer = result["adapter"].lower()
    if result["software"] or any(word in renderer for word in
                                 ("llvmpipe", "softpipe", "swiftshader", "virgl", "virtio", "lavapipe")):
        return False
    if result["device_type"] in ("IntegratedGpu", "DiscreteGpu"):
        return True
    # wgpu-hal 26 has no direct way to identify a discrete GPU with GL.
    # Require a matching open graphics node and an actual GPU driver.
    drivers = {0x1002: ("amdgpu", "radeon"), 0x10de: ("nvidia", "nouveau"), 0x8086: ("i915", "xe")}
    return (renderer.startswith("gl · ") and result["device_type"] == "Other"
            and any(node["vendor"] == result["vendor"] and node["driver"] in drivers.get(node["vendor"], ())
                    for node in result.get("drm_devices", [])))


def check_log(path):
    log = re.sub(r"\x1b\[[0-9;]*m", "", Path(path).read_text(errors="replace"))
    errors = [line for line in log.splitlines()
              if "wgpu-hal heuristics" in line or "wgpu error: Validation Error" in line
              or " ERROR wgpu" in line or " ERROR bevy_render" in line
              or "Could not initialise the Wayland graphics surface" in line
              or "panicked at " in line]
    if errors:
        raise RuntimeError(f"{path} contains renderer errors\n" + "\n".join(errors[:4]))
    expected = {"gl": "Gl", "vulkan": "Vulkan"}.get(os.getenv("WGPU_BACKEND"))
    if expected and f"backend: {expected}" not in log:
        raise RuntimeError(f"{path} does not show the requested {expected} adapter")


if __name__ == "__main__":
    for logfile in sys.argv[1:]:
        check_log(logfile)
