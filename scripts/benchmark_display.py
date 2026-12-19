"""An isolated X server for pixel sampling, optionally hosting a native Wayland client."""
from contextlib import contextmanager
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import time


def relaunch():
    if os.environ.get("OH3D_BENCH_DISPLAY") == "private":
        return
    env = os.environ.copy()
    for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XDG_SESSION_TYPE", "DISPLAY"):
        env.pop(key, None)
    env.update(OH3D_BENCH_DISPLAY="private", OH3D_ISOLATED_X11="1", X11_SCALE_FACTOR="1")
    sys.exit(sp.call(["xvfb-run", "-a", "-s", "-screen 0 1920x1080x24 -nolisten tcp",
                      sys.executable, *sys.argv], env=env))


@contextmanager
def session(args, directory):
    """Yield the client environment and the outer X window for test events."""
    env = os.environ.copy()
    env.pop("OH3D_DRAFT", None)
    env.update(OH3D_SIZE="1920x1080", OH3D_LANG="en", XDG_STATE_HOME=directory+"/state",
               XDG_CONFIG_HOME=directory+"/config")
    wayland = args.platform == "wayland"
    env["WINIT_UNIX_BACKEND"] = args.platform
    if wayland:
        env.pop("DISPLAY", None)
    else:
        env.pop("WAYLAND_DISPLAY", None)
        env.pop("WAYLAND_SOCKET", None)
    if args.hardware:
        if not env.get("WAYLAND_DISPLAY" if wayland else "DISPLAY"):
            raise RuntimeError(f"No {args.platform} display for the hardware test.")
        yield {**env, "OH3D_BENCH_FULLSCREEN": "1"}, None
        return
    if os.getenv("OH3D_ISOLATED_X11") != "1":
        raise RuntimeError("Pixel tests require a private display.")
    env["XDG_RUNTIME_DIR"] = directory
    if not wayland:
        yield env, None
        return
    # Cage passes the private socket name to its child. Keep it alive until
    # all measurements are complete, without counting startup as client work.
    socket = Path(directory) / "display-name"
    server_env = dict(os.environ, XDG_RUNTIME_DIR=directory, WLR_BACKENDS="x11",
                      WLR_RENDERER="pixman", WLR_X11_OUTPUTS="1")
    with (args.out / "cage.log").open("w") as log, sp.Popen(
        [os.getenv("CAGE", "cage"), "-d", "--", "sh", "-c",
         'printf "%s" "$WAYLAND_DISPLAY" > "$1" && exec cat', "cage-probe", socket],
        env=server_env, stdin=sp.PIPE, stdout=log, stderr=log,
    ) as server:
        try:
            for _ in range(120):
                if server.poll() is not None:
                    break
                tree = sp.check_output(["xwininfo", "-root", "-tree"], text=True)
                match = re.search(r"^\s+(0x[0-9a-f]+) .+\d+x\d+[+-]", tree, re.M)
                if match and socket.is_file() and socket.stat().st_size:
                    window = match.group(1)
                    break
                time.sleep(.05)
            else:
                raise RuntimeError("Timed out waiting for the private Wayland display.")
            if server.poll() is not None:
                raise RuntimeError(f"Cage terminated. See {args.out / 'cage.log'}.")
            sp.run(["xdotool", "windowsize", "--sync", window, "1920", "1080",
                    "windowfocus", window], check=True, timeout=5)
            env["WAYLAND_DISPLAY"] = socket.read_text()
            yield env, window
        finally:
            server.stdin.close()
            try:
                server.wait(timeout=5)
            except sp.TimeoutExpired:
                server.kill()


def drag(binary, count, out, env, outer, probe):
    """Measure from XTest motion to rendered pixels, including any nested compositor."""
    path = out / f"{count}-latency.log"
    with path.open("w") as log, sp.Popen(
            [binary, "--stress", str(count)], env=env, stdout=log, stderr=log) as client:
        try:
            window = outer or sp.check_output(
                ["xdotool", "search", "--onlyvisible", "--sync", "--pid", str(client.pid),
                 "--name", "^Open Home 3D"], text=True, timeout=25).splitlines()[0]
            sp.run(["xdotool", "windowfocus", window], check=True)
            time.sleep(float(os.getenv("OH3D_SETTLE", 6)))
            if client.poll() is not None:
                raise RuntimeError(f"Editor failed to start. See {path}.")
            return sp.check_output([probe, window, str(count)], text=True, timeout=30)
        finally:
            client.terminate()
            try:
                client.wait(timeout=5)
            except sp.TimeoutExpired:
                client.kill()
