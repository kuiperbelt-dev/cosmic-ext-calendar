#!/bin/bash
# A signed-out account in the window and the applet, against a private EDS and a fake Online Accounts, in vdesk.
# The account is signed out and in again while the programs run. A search typed while the bar appears must arrive
# whole, and the scrolled results must stay where they are when it goes away.
#
#   tools/account-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins` and
#                                      `cargo build --release -p eds-calendar --examples`
#
# Coordinates are for a 1200x900 window; the applet's content is 380x800. The fake needs python3-gi.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
WINDOW_BIN=$BIN
APPLET_BIN=$(dirname "$BIN")/cosmic-ext-calendar-applet
gui_init

PASS=0
check() { # NAME COMMAND...
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; tail -15 "$WORK/app.log" >&2; exit 1; fi
}
logged_n() { local i; for i in $(seq 200); do [ "$(grep -c -- "$1" "$WORK/app.log")" -ge "$2" ] && return 0; sleep 0.1; done; return 1; }
opened() { [ "$(grep -c '^gnome-online-accounts-gtk' "$WORK/fake.log")" -ge "$1" ]; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.8"; }
attention() { "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" attention "$1" > /dev/null; }
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1.png"; }
stop_app() { [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }; }

# The account's task lists are left empty, as Google's are while its sign-in is gone.
start() { # THEME
    rig_start --account
    rm -f "${RIG:?}"/data/evolution/tasks/rig-*/tasks.ics
    set_theme "$1"
    : > "$WORK/app.log"
    : > "$WORK/fake.log"
    app_start "$WORK/app.log"
}

# One event at noon on each day of April 2027, "Walk 01" to "Walk 30", added to the Work calendar's file.
add_walks() {
    local f=${RIG:?}/data/evolution/calendar/rig-work/calendar.ics i
    sed -i '/^END:VCALENDAR/d' "$f"
    for i in $(seq -w 1 30); do
        printf 'BEGIN:VEVENT\r\nUID:walk%s\r\nSUMMARY:Walk %s\r\nDTSTART;TZID=America/New_York:202704%sT120000\r\n' "$i" "$i" "$i"
        printf 'DTEND;TZID=America/New_York:202704%sT130000\r\nEND:VEVENT\r\n' "$i"
    done >> "$f"
    printf 'END:VCALENDAR\r\n' >> "$f"
}
# The text of the focused field, by way of the clipboard of the virtual desktop.
field_is() {
    vin "chord ctrl+a" "wait 0.2" "chord ctrl+c" "wait 0.5"
    [ "$(WAYLAND_DISPLAY="$SOCK" timeout 5 wl-paste --no-newline 2> /dev/null)" = "$1" ]
}
walks_left() { dump 2027-04-01 2027-05-01 | grep -c '|Walk '; }
walk_gone() { local i; for i in $(seq 50); do [ "$(walks_left)" = 29 ] && break; sleep 0.2; done
    [ "$(walks_left)" = 29 ] && ! dump 2027-04-01 2027-05-01 | grep -q "|$1|"; }

vd_start 1200x900
vin_start 1200 900
for theme in dark light; do
    stop_app
    start "$theme"
    check "the window reads its events ($theme)" wait_for "$WORK/app.log" "first events shown" 30
    check "the account works ($theme)" logged_n "accounts: 1, 0 not working" 1
    sleep 1.5
    shotas "account-fine-$theme"
    attention true
    check "the sign-out is noticed while running ($theme)" logged_n "accounts: 1, 1 not working" 1
    sleep 1.5
    shotas "account-signed-out-$theme"
    click ${SIGNIN_X:-1041} ${SIGNIN_Y:-156}
    check "Sign in… on the bar opens Online Accounts ($theme)" opened 1
    vin "move ${MARK_X:-209} ${MARK_Y:-286}" "wait 1.5"
    shotas "account-reason-$theme"
    click ${CLOSE_X:-1130} ${SIGNIN_Y:-156}
    sleep 0.5
    shotas "account-bar-closed-$theme"
    click ${LINK_X:-55} ${LINK_Y:-312}
    check "with the bar closed, Sign in… under the account's heading opens Online Accounts ($theme)" opened 2
    attention false
    check "signing in again is noticed ($theme)" logged_n "an account works again" 1
    sleep 2
    shotas "account-back-$theme"
    check "the window stays up ($theme)" app_alive
done
stop_app
rig_start --account
add_walks
set_theme dark
: > "$WORK/app.log"
app_start "$WORK/app.log"
check "the window reads its events (search)" wait_for "$WORK/app.log" "first events shown" 30
check "the account works (search)" logged_n "accounts: 1, 0 not working" 1
sleep 1.5
vin "chord ctrl+f" "wait 0.8" "text wal" "wait 1.0"
attention true
check "the sign-out is noticed while searching" logged_n "accounts: 1, 1 not working" 1
sleep 1.5
vin "text k" "wait 1.5"
shotas account-search-through-bar
check "the whole word typed around the bar's arrival is in the search field" field_is walk
# The results are scrolled with the bar there, then the bar goes away. The row under the clicked point is the walk
# of April 9 while the list is still scrolled; it opens with a card that has Delete.
vin "move 700 600" "scroll 6" "wait 1.0"
attention false
check "signing in again is noticed while searching" logged_n "an account works again" 1
sleep 2
shotas account-search-scrolled
click 640 ${WALK_Y:-450}
shotas account-search-opened
click ${CARD_X:-949} ${CARD_Y:-458}   # Delete on the card that opened
click ${CONFIRM_X:-823} ${CONFIRM_Y:-509}   # and in the dialog that asks
check "the results stayed where they were when the bar went away" walk_gone "Walk 09"
stop_app
# A long account name, and the buttons by keyboard: Tab goes through the header bar and the sidebar to the bar.
export ACCOUNT_NAME=maximiliana.featherstonehaugh@long-company-name.example.test
start dark
check "the window with a long account name reads its events" wait_for "$WORK/app.log" "first events shown" 30
attention true
check "it notices the sign-out" logged_n "accounts: 1, 1 not working" 1
sleep 1.5
tabs() { local i; for i in $(seq "$1"); do vin "key tab" "wait 0.1"; done; }
tabs "${BAR_TABS:-31}"
shotas account-long-name
vin "key enter" "wait 0.8"
check "Enter on the bar's Sign in… opens Online Accounts" opened 1
vin "key tab" "wait 0.1" "key enter" "wait 1.0"
tabs "${LINK_TABS:-13}"
shotas account-long-name-closed
vin "key enter" "wait 0.8"
check "with the bar closed, Enter on the sidebar's Sign in… opens Online Accounts" opened 2
stop_app
unset ACCOUNT_NAME
# A narrow window has the bar's buttons under its text.
kill "${GUI_PIDS[0]}" 2> /dev/null || true   # the pointer of the first desktop
vdesk stop > /dev/null 2>&1 || true
rm -f "$WORK/vinput.sock"
APP_PID=
vd_start 360x760
start dark
check "the narrow window reads its events" wait_for "$WORK/app.log" "first events shown" 30
attention true
check "the narrow window notices the sign-out" logged_n "accounts: 1, 1 not working" 1
sleep 1.5
shotas account-narrow-dark
stop_app

vdesk stop > /dev/null 2>&1 || true
rm -f "$WORK/vinput.sock"
APP_PID=
BIN=$APPLET_BIN
APP_ARGS=--window
vd_start 380x800
vin_start 380 800
for theme in dark light; do
    stop_app
    start "$theme"
    check "the applet reads its agenda ($theme)" wait_for "$WORK/app.log" "agenda shown" 30
    attention true
    check "the applet notices the sign-out ($theme)" logged_n "accounts: 1, 1 not working" 1
    sleep 1.5
    shotas "account-applet-$theme"
    click ${APPLET_X:-84} ${APPLET_Y:-261}
    check "Sign in… in the applet opens Online Accounts ($theme)" opened 1
done
stop_app
gsay "$PASS checks passed"
