"""Check the actual graphics API and driver log even if the captures look right."""
import os
import re
import sys
from pathlib import Path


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
