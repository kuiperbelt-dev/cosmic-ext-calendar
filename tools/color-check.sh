#!/bin/bash
# A sidebar row's color menu in the real window against a private EDS, in vdesk: the pointer, the keyboard,
# a custom color and Escape, each read back from the key file EDS keeps. Then the applet, which has to
# repaint when a color changes under it.
#
#   tools/color-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins && cargo build --release -p eds-calendar --examples`
#
# The window is 1200x760; coordinates below are for that, on Wednesday 10 March 2027 (the frozen clock).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
vd_start 1200x760
vin_start 1200 760

PASS=0
check() { # NAME COMMAND...
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; grep -v eds-calendar "$WORK/app.log" | tail -12 >&2; exit 1; fi
}
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.7"; }
rightclick() { vin "move $1 $2" "wait 0.25" "rightclick" "wait 0.8"; }
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1.png"; }
color_is() { grep -qix "Color=$2" "$RIG/config/evolution/sources/$1.source"; }
fresh() { # THEME
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start
    set_theme "$1"
    : > "$WORK/app.log"
    app_start "$WORK/app.log"
    wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
    sleep 1.5
}

for theme in dark light; do
    fresh $theme
    vin "move 100 321" "wait 0.8"
    shotas "row-hover-$theme"
    click 218 321 # the menu button of Work
    shotas "menu-$theme"
    click 112 366 # the fourth of the first row of swatches: yellow
    check "a swatch is stored in EDS ($theme)" color_is rig-work '#f6bf26'
    shotas "picked-$theme"
    rightclick 100 362 # Family
    shotas "menu-rightclick-$theme"
    vin "key esc" "wait 0.6"
    shotas "menu-closed-$theme"
    check "Escape leaves the color alone ($theme)" color_is rig-family '#33d17a'
    rightclick 100 403 # Holidays: a calendar that cannot be changed still takes a color
    shotas "menu-readonly-$theme"
    click 86 419       # the third of the second row: lavender
    check "a read-only calendar takes a color ($theme)" color_is rig-holidays '#7986cb'
done

# ---------------------------------------------------------------- the keyboard alone
fresh dark
# Thirteen Tabs reach the menu button of Personal; Enter opens, two Tabs reach the second swatch.
for _ in $(seq 13); do vin "key tab" "wait 0.15"; done
shotas keyboard-button
vin "key enter" "wait 0.6" "key tab" "wait 0.2" "key tab" "wait 0.5"
shotas keyboard-menu
vin "key enter" "wait 1"
check "the keyboard picks a color" color_is system-calendar '#e67c73'

# ---------------------------------------------------------------- a custom color, and a task list
fresh dark
rightclick 100 362
click 92 468 # Custom…
shotas custom-dialog
click 560 489 # the hex field
vin "chord ctrl+a" "text #7a3cbf" "wait 0.6"
shotas custom-typed
click 800 573 # Use this color
check "a custom color is stored" color_is rig-family '#7a3cbf'
rightclick 100 362
shotas custom-marked
vin "key esc" "wait 0.6"
rightclick 100 473 # Chores, a task list: the list scrolls to show the menu
shotas tasklist-menu
click 34 388       # red, first of the first row
check "a task list takes a color" color_is rig-chores '#d50000'
shotas tasklist-red

# ---------------------------------------------------------------- the applet follows
kill "$APP_PID" 2> /dev/null || true
kill "${GUI_PIDS[-2]}" 2> /dev/null || true # the pointer of the first desktop
vdesk stop > /dev/null 2>&1 || true
vd_start 380x740
BIN=$GUI_REPO/target/release/cosmic-ext-calendar-applet APP_ARGS=--window
: > "$WORK/app.log"
app_start "$WORK/app.log"
check "the applet reads its agenda" wait_for "$WORK/app.log" "agenda shown" 30
sleep 1.5
shotas applet-before
heard=$(grep -c ' sources$' "$WORK/app.log")
sed -i 's/^Color=.*/Color=#d50000/' "$RIG/config/evolution/sources/rig-work.source"
check "the applet hears of a new color" timeout 10 bash -c "until [ \$(grep -c ' sources\$' '$WORK/app.log') -gt $heard ]; do sleep 0.2; done"
sleep 2
shotas applet-after
gsay "$PASS checks passed"
