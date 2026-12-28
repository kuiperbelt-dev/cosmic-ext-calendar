#!/bin/bash
# The panel applet against a private EDS, in vdesk: its popup content in an ordinary window (`--window`; no panel
# runs in vdesk), then the Open Calendar button with the pointer.
#
#   tools/applet-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins && cargo build --release -p eds-calendar --examples`
#
# Then the real applet (no `--window`): its panel button in the middle of an 800x800 desktop, and the popup a click on
# it opens, which is what COSMIC's panel does.
#
# The window is 380x740; coordinates below are for that, on Wednesday 10 March 2027 (the frozen clock).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
export BIN=${BIN:-$(dirname "$HERE")/target/release/cosmic-ext-calendar-applet}
export APP_ARGS=--window
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
vd_start 380x740
vin_start 380 740

PASS=0
within() { # SECONDS COMMAND...: tries until the command succeeds
    local end=$((SECONDS + $1))
    shift
    until "$@"; do [ $SECONDS -lt $end ] || return 1; sleep 0.2; done
}
check() { # NAME COMMAND...: the command must succeed, within 20 seconds
    local name=$1; shift
    if within 20 "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; tail -12 "$WORK/app.log" >&2; exit 1; fi
}
logged() { grep -q -- "$1" "$WORK/app.log"; }
example() { "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" exec env TZ=America/New_York "$GUI_REPO/target/release/examples/$1" "${@:2}"; }
chores() { local out; out=$(example dump_tasks Chores); grep -qF "$1" <<< "$out"; }
window_started() { pgrep -P "$APP_PID" -f cosmic-ext-calendar > /dev/null; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.5"; }

for theme in ${THEMES:-dark}; do
    rig_start
    set_theme "$theme"
    : > "$WORK/app.log"
    app_start "$WORK/app.log"
    check "the agenda is read and shown ($theme)" wait_for "$WORK/app.log" "agenda shown" 30
    sleep 1.5
    [ -z "$SHOTS" ] || shot "$SHOTS/applet-$theme.png"
    check "the applet stays up ($theme)" app_alive
    # Month arrows: the next month and back.
    click 332 95
    check "the next month is read" wait_for "$WORK/app.log" "month shown" 10
    [ -z "$SHOTS" ] || shot "$SHOTS/applet-next-month-$theme.png"
    click 288 95 
    click 100 661  # Open Calendar
    check "Open Calendar starts the window" window_started
    # The window the applet started, by its process id.
    for p in $(pgrep -P "$APP_PID" -f cosmic-ext-calendar); do kill "$p" 2> /dev/null || true; done
    # The circle of the overdue task in the Today list.
    click 129 533
    check "a circle in the Today list checks the task off" chores "dishes|Do the dishes|COMPLETED"
    [ -z "$SHOTS" ] || shot "$SHOTS/applet-checked-$theme.png"
    click ${APPLET_UNDO:-305 450}  # Undo check-off, at the head of Today
    check "Undo opens the task again" chores "dishes|Do the dishes|NEEDS-ACTION"
    # Another program renames the task right before each click; the applet may not have heard of it.
    example rename Chores "Do the dishes" "Do all the dishes"
    click 129 533
    check "a check-off keeps the title another program just gave the task" chores "dishes|Do all the dishes|COMPLETED"
    example rename Chores "Do all the dishes" "Do them all"
    click ${APPLET_UNDO:-305 450}
    sleep 1
    check "Undo leaves a task that another program changed since" chores "dishes|Do them all|COMPLETED"
    [ -z "$SHOTS" ] || shot "$SHOTS/applet-not-undone-$theme.png"
done
# ---------------------------------------------------------------- the real applet and its popup
kill "${GUI_PIDS[-1]}" 2> /dev/null || true   # the pointer of the first desktop
vdesk stop > /dev/null 2>&1 || true
rm -f "$WORK/vinput.sock"
vd_start 800x800
vin_start 800 800
export APP_ARGS=
for theme in ${THEMES:-dark}; do
    rig_start
    set_theme "$theme"
    : > "$WORK/app.log"
    app_start "$WORK/app.log"
    check "the panel applet reads its agenda ($theme)" wait_for "$WORK/app.log" "agenda shown" 30
    sleep 1
    vin "move 400 400" "wait 0.3" "move 402 401" "wait 0.3" "down" "wait 0.1" "up" "wait 4"
    [ -z "$SHOTS" ] || shot "$SHOTS/applet-popup-$theme.png"
    check "the applet stays up with its popup open ($theme)" app_alive
    kill "$APP_PID" 2> /dev/null || true
done
gsay "$PASS checks passed"
