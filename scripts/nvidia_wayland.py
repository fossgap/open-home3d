"""Build the private Wayland EGL provider for NVIDIA PRIME offload."""
import os
from pathlib import Path
import shlex
import shutil
import subprocess as sp
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1] / "vendor/egl-wayland2"
LIBRARY = "liboh3d-egl-wayland.so.1"
LIBS = ["gbm", "libdrm", "wayland-client"]


def available():
    return (shutil.which("wayland-scanner") and shutil.which("pkg-config")
            and sp.run(["pkg-config", "--exists", "egl", *LIBS]).returncode == 0)


def flags(name, default=""):
    return shlex.split(os.environ.get(name, default))


def pkg_config(*args):
    return shlex.split(sp.check_output(["pkg-config", *args], text=True))


def build(directory):
    directory.mkdir(parents=True, exist_ok=True)
    dest = directory / LIBRARY
    base = ROOT / "src/base"
    wayland = ROOT / "src/wayland"
    with tempfile.TemporaryDirectory() as work:
        tmp = Path(work)
        for xml in [wayland / "wayland-drm.xml", *sorted((ROOT / "protocols").glob("*.xml"))]:
            sp.run(["wayland-scanner", "client-header", xml, tmp / f"{xml.stem}-client-protocol.h"],
                   check=True)
            sp.run(["wayland-scanner", "private-code", xml, tmp / f"{xml.stem}-protocol.c"],
                   check=True)
        sp.run([
            *flags("CC", "cc"), "-O2", "-std=gnu99", "-D_GNU_SOURCE", "-D_FILE_OFFSET_BITS=64",
            "-DHAVE_TYPEOF", "-fvisibility=hidden", "-fPIC", "-pthread", "-shared",
            *flags("CPPFLAGS"), *flags("CFLAGS"), f"-I{ROOT / 'include'}", f"-I{base}",
            f"-I{wayland}", f"-I{tmp}", *pkg_config("--cflags", "egl", *LIBS),
            *sorted(base.glob("*.c")), *sorted(wayland.glob("*.c")), *sorted(tmp.glob("*.c")),
            *flags("LDFLAGS"), "-Wl,-z,defs,-z,relro,-z,now", f"-Wl,-soname,{LIBRARY}",
            *pkg_config("--libs", *LIBS), "-ldl", "-o", dest,
        ], check=True)
    return dest


if __name__ == "__main__":
    if not available():
        sys.exit(77)
    build(Path(sys.argv[1]))
