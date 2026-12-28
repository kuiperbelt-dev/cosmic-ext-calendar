#!/bin/bash
# Invitations in the real window against a private EDS, in vdesk: answering and moving on a
# CalDAV calendar whose server does the scheduling (a stand-in on 127.0.0.1 that keeps what it is sent and
# mails nothing). Every check reads the result back from the rig or the server.
#
#   tools/invite-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins && cargo build --release -p eds-calendar --examples`
#
# EDS_REPO names the shared code; by default the copy under vendor/.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
EDS_REPO=${EDS_REPO:-$HERE/../vendor/cosmic-ext-eds}
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
vd_start 1200x760
vin_start 1200 760
ME=river@example.test

PASS=0
check() { # NAME COMMAND...
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; grep -v eds-calendar "$WORK/app.log" | tail -12 >&2; exit 1; fi
}
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1-${THEME:-dark}.png"; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.6"; }
within() { # SECONDS COMMAND...
    local i
    for i in $(seq $(($1 * 10))); do "${@:2}" && return 0; sleep 0.1; done
    return 1
}
scenario() {
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start
    set_theme "${THEME:-dark}"
}
launch() {
    : > "$WORK/app.log"
    app_start "$WORK/app.log"
    wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
    sleep 1.5
    vin "move 600 500" "wait 0.2" "move 610 505"
}
# unfolded FILE: its lines with the folds removed
unfolded() { tr -d '\r' < "$1" | sed -z 's/\n //g'; }
sent() { grep -l . "$DAV"/puts/*.ics > /dev/null 2>&1 && unfolded "$(ls "$DAV"/puts/*.ics | tail -1)" | grep -qE -- "$1"; }
config_set() { local d=$RIG/config/cosmic/dev.kuiperbelt.Calendar/v1; mkdir -p "$d"; printf '%s' "$2" > "$d/$1"; }

# ---------------------------------------------------------------- a calendar whose server sends
scenario
DAV=$RIG/caldav
mkdir -p "$DAV"
printf '%b' "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\nBEGIN:VEVENT\r\nUID:offsite\r\nDTSTAMP:20270301T080000Z\r\n\
SUMMARY:Offsite planning\r\nLOCATION:Lakeside\r\nDTSTART:20270312T180000Z\r\nDTEND:20270312T193000Z\r\n\
ORGANIZER;CN=Tomas Reyes:mailto:tomas@example.test\r\nATTENDEE;CN=Tomas Reyes;PARTSTAT=ACCEPTED:mailto:tomas@example.test\r\n\
ATTENDEE;CN=Lena Holt;PARTSTAT=DECLINED:mailto:lena@example.test\r\nATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:$ME\r\n\
END:VEVENT\r\nEND:VCALENDAR\r\n" > "$DAV/offsite.ics"
# An event the user organizes, with a guest: Thursday 1 PM.
printf '%b' "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\nBEGIN:VEVENT\r\nUID:demo\r\nDTSTAMP:20270301T080000Z\r\n\
SUMMARY:Demo\r\nDTSTART;TZID=America/New_York:20270311T130000\r\nDTEND;TZID=America/New_York:20270311T140000\r\n\
ORGANIZER:mailto:$ME\r\nATTENDEE;PARTSTAT=ACCEPTED:mailto:$ME\r\nATTENDEE;CN=Lena Holt;PARTSTAT=ACCEPTED:mailto:lena@example.test\r\n\
END:VEVENT\r\nEND:VCALENDAR\r\n" > "$DAV/demo.ics"
"$EDS_REPO/tools/fake-caldav.py" "$DAV" &
GUI_PIDS+=("$!")
within 10 test -s "$DAV/port" || gdie "no server"
printf '[Data Source]\nDisplayName=Team\nEnabled=true\n\n[Calendar]\nBackendName=caldav\nColor=#9141ac\n\n[WebDAV Backend]\nResourcePath=/cal/\nCalendarAutoSchedule=true\nEmailAddress=%s\n\n[Authentication]\nHost=127.0.0.1\nPort=%s\nMethod=none\n\n[Security]\nMethod=none\n\n[Offline]\nStaySynchronized=true\n' \
    "$ME" "$(cat "$DAV/port")" > "$RIG/config/evolution/sources/rig-dav.source"
# New events go to the first calendar shown, so only the server's is.
config_set hidden '["system-calendar","rig-work","rig-family","rig-holidays"]'
sleep 2
launch
sleep 1
shotas server-grid
click ${OFFSITE:-996 510}
shotas server-card
click ${MAYBE:-969 375}
check "Maybe reaches the server" within 15 sent "^ATTENDEE;PARTSTAT=TENTATIVE:mailto:$ME\$"
sleep 1
shotas server-answered

# Moving an event with guests asks first: the server tells them.
puts() { find "$DAV/puts" -name '*.ics' | wc -l; }
drag_demo() { vin "move 872 495" "wait 0.25" "down" "wait 0.3" "move 874 499" "wait 0.2" "move 874 530" "wait 0.2" "move 874 551" "wait 0.3" "up" "wait 1"; }
before=$(puts)
drag_demo
shotas guests-move
check "a move waits for a yes before guests are told" [ "$(puts)" = "$before" ]
vin "key esc" "wait 1.5"
check "Escape sends nothing" [ "$(puts)" = "$before" ]
drag_demo
vin "key enter" "wait 0.6"
check "the yes sends the new time" within 15 sent "^DTSTART;TZID=America/New_York:20270311T140000"
check "and keeps the guest" sent "mailto:lena@example.test"
sleep 1.5
click 872 551   # the demo, where it was moved to
vin "key delete" "wait 0.8"
shotas guests-delete
stored() { grep -lq "UID:demo" "$DAV"/*.ics; }
gone() { ! stored; }
check "a delete waits for a yes" stored
vin "key enter" "wait 0.6"
check "and then removes the event from the server" within 15 gone
gsay "$PASS checks passed"
