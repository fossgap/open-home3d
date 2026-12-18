#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app=${1:-target/release/open-home3d}
result=${2:-target/performance}
mkdir -p "$result"
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
cc -O2 -Wall scripts/drag-probe.c -lXtst -lX11 -lm -o "$temp/probe"
export XDG_RUNTIME_DIR="$temp" XDG_STATE_HOME="$temp/state" XDG_CONFIG_HOME="$temp/config"
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export OH3D_SIZE=1920x1080 WINIT_UNIX_BACKEND=x11 OH3D_LANG=en X11_SCALE_FACTOR=1
for n in 200 1000;do
    xvfb-run -a -s '-screen 0 1920x1080x24 -nolisten tcp' env OH3D_ISOLATED_X11=1 bash -euo pipefail -c '
        "$1" --stress "$2" > "$3/$2-latency.log" 2>&1 &
        pid=$!
        trap "kill $pid 2>/dev/null || true" EXIT
        window=$(timeout 25 xdotool search --onlyvisible --sync --pid "$pid" --name "^Open Home 3D" | head -1)
        xdotool windowfocus "$window"
        sleep 6
        "$4/probe" "$window" "$2" | tee "$3/$2-drag.json"
        test -s "$3/$2-drag.json"
    ' -- "$app" "$n" "$result" "$temp"
done
