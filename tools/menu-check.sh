#!/bin/bash
# The menu bar with pointer and keys: a menu that is asked for comes up, and Escape closes it and nothing
# behind it.
#
#   tools/menu-check.sh [SHOTDIR]   needs `cargo build --release` and ImageMagick
#
# Whether a menu is up is read from the app's Wayland log: its popup was created and not destroyed since.
# Coordinates are for a 1200x760 window, as in click-check.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
export VDESK_NAME=${VDESK_NAME:-calendar-menus}
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
command -v magick > /dev/null || gdie "ImageMagick is not installed"
gui_init
vd_start 1200x760
vin_start 1200 760

PASS=0 FAILED=0
ok() { PASS=$((PASS + 1)); gsay "ok   $1"; }
bad() { FAILED=$((FAILED + 1)); gsay "FAIL $1"; }
check() { local name=$1; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }

FILE="83 24" VIEW="182 24" EMPTY="600 81" PARK="1150 700"

# A compositor can send the first motion after a popup with the old position.
click() { vin "move $(($1 + 1)) $2" "move $1 $2" "wait 0.15" "down" "wait 0.08" "up" "wait 0.35"; }
esc() { vin "key esc" "wait 0.3"; }

popups() { grep -oE 'get_popup\(new id xdg_popup|-> xdg_popup[#@][0-9]+\.destroy|xdg_popup[#@][0-9]+\.popup_done' "$WORK/app.log" || true; }
last_is_popup() { [[ $(popups | tail -1) == get_popup* ]]; }
# within SECONDS COMMAND...: tries until the command succeeds.
within() {
    local end=$((SECONDS + $1))
    shift
    until "$@"; do [ $SECONDS -lt $end ] || return 1; sleep 0.1; done
}
menu_up() { within 5 last_is_popup; }
menu_gone() { within 5 eval '! last_is_popup'; }

# picture NAME: the window below its header, with the pointer parked.
picture() {
    vin "move $PARK"
    sleep 0.6
    shot "$WORK/$1.png"
    [ -z "$SHOTS" ] || cp "$WORK/$1.png" "$SHOTS/$1.png"
}
# same A B CROP: the two pictures agree there. A blinking cursor is some tens of pixels; anything that opens
# or closes is thousands.
same() {
    local n
    magick "$WORK/$1.png" -crop "$3" +repage "$WORK/a.png"
    magick "$WORK/$2.png" -crop "$3" +repage "$WORK/b.png"
    n=$(compare -fuzz 4% -metric AE "$WORK/a.png" "$WORK/b.png" null: 2>&1 | cut -d' ' -f1) || true
    awk -v n="$n" 'BEGIN { exit !(n + 0 <= 150) }'
}
differ() { ! same "$@"; }

fresh() { # a new rig and app
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start
    set_theme dark
    : > "$WORK/app.log"
    app_start "$WORK/app.log" WAYLAND_DEBUG=1
    wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
    sleep 1.5
}

# ---------------------------------------------------------------- opening and closing
fresh
for i in 1 2; do
    if ((i % 2)); then click $VIEW; else click $FILE; fi
    check "menu $i comes up" menu_up
    esc
    check "Escape closes menu $i" menu_gone
done

# ---------------------------------------------------------------- a double click on a menu entry
# The second click can reach the menu while it closes. Both go in one go, or it comes too late.
ABOUT="228 636"
click $VIEW
vin "move $ABOUT" "down" "up" "down" "up" "wait 1"
check "the app survives a double click on a menu entry" app_alive

# ---------------------------------------------------------------- Escape with a menu open over a drawer
# A drawer, opened from the menu: Escape with a menu open leaves it, the next one closes it.
WINDOW=1180x690+10+60
fresh
picture start
click $VIEW; click $ABOUT
picture drawer
check "About opens its drawer" differ start drawer "$WINDOW"
click $FILE
check "a menu opens over the drawer" menu_up
esc
check "Escape closes that menu" menu_gone
picture drawer-after-menu
check "and leaves the drawer behind it" same drawer drawer-after-menu "$WINDOW"
esc
picture drawer-closed
check "the next Escape closes the drawer" differ drawer drawer-closed "$WINDOW"

app_alive || bad "the app is gone"
gsay "$PASS checks passed, $FAILED failed"
[ "$FAILED" = 0 ]
