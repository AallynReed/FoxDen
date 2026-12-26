#!/usr/bin/env bash
# Starts FoxDen on a desktop without a tray: the window opens, a second copy gives way to the first,
# and closing the window ends FoxDen. Usage: linux_start.sh <foxden> <folder for pictures>
set -euo pipefail

app=$1
pictures=$2
mkdir -p "$pictures"
FOXDEN_CONFIG_DIR=$(mktemp -d)
XDG_RUNTIME_DIR=$(mktemp -d)
export FOXDEN_CONFIG_DIR XDG_RUNTIME_DIR

openbox &
# A window that opens while the window manager is still starting can stay hidden.
timeout 20 bash -c 'until wmctrl -m > /dev/null 2>&1; do sleep 0.1; done'
"$app" &
first=$!
window=$(timeout 60 xdotool search --sync --onlyvisible --name '^FoxDen$' | head -1)
sleep 5
import -window root "$pictures/start.png"
xdotool key Escape
sleep 1
import -window root "$pictures/lighting.png"
xdotool mousemove --window "$window" 280 24 click 1
sleep 2
import -window root "$pictures/settings.png"

timeout 20 "$app"
kill -0 "$first"

wmctrl -c FoxDen
for _ in {1..40}; do
    kill -0 "$first" 2> /dev/null || break
    sleep 0.5
done
if kill -0 "$first" 2> /dev/null; then
    echo "FoxDen is still running after its window closed"
    exit 1
fi
wait "$first"
