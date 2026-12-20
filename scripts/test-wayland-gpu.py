#!/usr/bin/env python3
"""Verify actual editor pixels on a dedicated, headless Wayland GPU display."""
import argparse
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile
import time

from graphics import check_log, check_wayland_images


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except sp.TimeoutExpired:
            process.kill()
            process.wait()


def run(args, session):
    env = os.environ.copy()
    for key in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY", "SWAYSOCK",
                "I3SOCK", "XDG_SESSION_ID", "XDG_SEAT", "WGPU_FORCE_FALLBACK_ADAPTER"):
        env.pop(key, None)
    env.update(HOME=str(session), XDG_RUNTIME_DIR=str(session), XDG_SESSION_TYPE="wayland",
               XDG_CACHE_HOME=str(session / "cache"), XDG_CONFIG_HOME=str(session / "config"),
               XDG_DATA_HOME=str(session / "data"), XDG_STATE_HOME=str(session / "state"),
               DBUS_SESSION_BUS_ADDRESS=f"unix:path={session}/no-bus",
               WINIT_UNIX_BACKEND="wayland", OH3D_SIZE="1280x720", OH3D_LANG="en")
    server_env = dict(env, WLR_BACKENDS="headless", WLR_HEADLESS_OUTPUTS="1", WLR_RENDERER="gles2",
                      WLR_RENDER_DRM_DEVICE=str(args.render_node.resolve(strict=True)))
    # Apply the user's PRIME selection only to the client.
    for key in ("__NV_PRIME_RENDER_OFFLOAD", "__NV_PRIME_RENDER_OFFLOAD_PROVIDER", "DRI_PRIME",
                "__EGL_VENDOR_LIBRARY_FILENAMES", "__EGL_EXTERNAL_PLATFORM_CONFIG_DIRS"):
        server_env.pop(key, None)
    conf = session / "sway.conf"
    conf.write_text("xwayland disable\ndefault_border none\nfocus_follows_mouse no\n"
                    "output HEADLESS-1 mode --custom 1280x720@60Hz\nseat seat0 fallback true\n")
    with (args.out / "sway.log").open("w") as log:
        server = sp.Popen(["sway", "--unsupported-gpu", "-V", "-c", conf],
                          env=server_env, stdout=log, stderr=sp.STDOUT)
    try:
        for _ in range(100):
            sockets = [p for p in session.glob("wayland-*") if p.is_socket()]
            ipc = list(session.glob("sway-ipc.*.sock"))
            if len(sockets) == len(ipc) == 1:
                break
            if server.poll() is not None:
                raise RuntimeError(f"Private compositor failed. See {args.out / 'sway.log'}")
            time.sleep(.05)
        else:
            raise RuntimeError("Private compositor did not start")
        env.update(WAYLAND_DISPLAY=sockets[0].name, SWAYSOCK=str(ipc[0]))

        def private(*cmd):
            if server.poll() is not None or not sockets[0].is_socket() or not ipc[0].is_socket():
                raise RuntimeError("Private compositor disconnected")
            return sp.check_output(cmd, env=env, timeout=5)

        output, = json.loads(private("swaymsg", "-r", "-t", "get_outputs"))
        if output["name"] != "HEADLESS-1":
            raise RuntimeError("Expected a single private output")
        logfile = args.out / "wayland.log"
        with logfile.open("w") as log:
            editor = sp.Popen([args.binary.resolve()], env=env, stdout=log, stderr=sp.STDOUT)
        try:
            time.sleep(float(env.get("OH3D_SETTLE", 6)))
            if editor.poll() is not None:
                raise RuntimeError(f"Editor failed. See {logfile}")
            private("grim", "-o", "HEADLESS-1", args.out / "split.png")
            # Give the compositor time to attach each new virtual keyboard
            # to the private seat before sending the first key.
            private("wtype", "-s", "600", "-P", "Control_L", "-M", "ctrl", "-s", "120",
                    "-P", "p", "-s", "95", "-p", "p", "-s", "120", "-m", "ctrl",
                    "-p", "Control_L", "-s", "300")
            time.sleep(2)
            private("grim", "-o", "HEADLESS-1", args.out / "print.png")
            private("wtype", "-s", "400", "-P", "Escape", "-s", "80", "-p", "Escape", "-s", "250")
            time.sleep(.5)
            private("swaymsg", "kill")
            if editor.wait(timeout=8):
                raise RuntimeError(f"Editor exited abnormally. See {logfile}")
        finally:
            stop(editor)
        check_log(logfile)
        adapter = next(s for s in logfile.read_text().splitlines() if "AdapterInfo {" in s)
        if args.adapter not in adapter:
            raise RuntimeError(f"Unexpected renderer. {adapter}")
        print(adapter)
        check_wayland_images(args.out)
    finally:
        stop(server)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--render-node", type=Path, required=True, help="Compositor DRM render node")
    parser.add_argument("--adapter", required=True, help="Expected editor adapter name or substring")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="oh3d-wayland-") as tmp:
        run(args, Path(tmp))
