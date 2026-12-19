#!/bin/bash
# Cage is a nested Wayland compositor. Only Cage has access to the private
# X server. Removing DISPLAY from the client verifies a native Wayland window.
set -euo pipefail
app=${1:-target/release/open-home3d}
result=${2:-target/wayland-tests}
mkdir -p "$result"
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
export XDG_RUNTIME_DIR="$temp" XDG_STATE_HOME="$temp/state"
export XDG_CONFIG_HOME="$temp/config" XDG_CACHE_HOME="$temp/cache"
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export WLR_BACKENDS=x11 WLR_RENDERER=pixman WINIT_UNIX_BACKEND=wayland
export OH3D_SIZE=1280x720 OH3D_LANG=en
xvfb-run -a -s '-screen 0 1600x900x24 -nolisten tcp' bash -euo pipefail -c '
    timeout 55 "${CAGE:-cage}" -d -- env -u DISPLAY "$1" >"$2/wayland.log" 2>&1 &
    pid=$!
    trap "kill $pid 2>/dev/null || true" EXIT
    # wlroots may set no WM_NAME on a nested X11 output. This X server
    # contains only our compositor, so use its first top-level child.
    for attempt in {1..100}; do
        kill -0 "$pid"
        window=$(xwininfo -root -tree | sed -nE "s/^ +([0-9a-fx]+) .*$/\\1/p" | grep "^0x" | head -1 || true)
        [[ -n "$window" ]] && break
        sleep 0.2
    done
    test -n "$window"
    xdotool windowsize "$window" 1280 720 windowfocus "$window"
    sleep "${OH3D_SETTLE:-6}"
    kill -0 "$pid"
    import -window "$window" "$2/split.png"
    xdotool key --delay 100 ctrl+p
    sleep 2
    import -window "$window" "$2/print.png"
    kill -0 "$pid"
' -- "$app" "$result" || { tail -30 "$result/wayland.log"; exit 1; }
python3 "$(dirname "$0")/graphics.py" "$result/wayland.log"
python3 - "$result" <<'PY'
from pathlib import Path
import sys
from PIL import Image, ImageChops, ImageStat

result = Path(sys.argv[1])
split, preview = (Image.open(result / name).convert("RGB") for name in ("split.png", "print.png"))
assert split.size == preview.size == (1280,720)
ink = sum(count for count, pixel in split.crop((0,0,1280,48)).getcolors(1280*48) if pixel == (24,43,69))
assert ink > 16000, "Expected the editor title bar"
assert ImageStat.Stat(split.crop((750,160,1279,665))).stddev[0] > 18, "Empty 3D viewport"
assert sum(ImageStat.Stat(ImageChops.difference(split,preview)).mean) > 20, "Print preview did not open"
print("Wayland split view and print preview passed")
PY
