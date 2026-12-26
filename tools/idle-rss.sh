#!/bin/bash
# Resident memory of the idle window, read from /proc, in a virtual desktop against a private EDS.
#
#   tools/idle-rss.sh [SECONDS]     waits SECONDS (default 60) after the first events, then prints VmRSS and CPU ticks
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
rig_start
vd_start 1200x760
set_theme dark
app_start "$WORK/app.log"
wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
sleep 5
rss() { awk '/^VmRSS/ {print $2 " kB"}' /proc/$APP_PID/status; }
ticks() { awk '{print $14 + $15}' /proc/$APP_PID/stat; }
gsay "after 5 s: rss $(rss), cpu ticks $(ticks)"
t0=$(ticks)
sleep "${1:-60}"
gsay "after $((${1:-60} + 5)) s: rss $(rss), cpu ticks $(ticks) (+$(($(ticks) - t0)) in the last ${1:-60} s, 100 ticks = 1 s)"
