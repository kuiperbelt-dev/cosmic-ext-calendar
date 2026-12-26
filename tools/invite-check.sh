#!/bin/bash
# Invitations in the real window against a private EDS, in vdesk: answering on a local calendar, and on a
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
# same_but A B RECT...: the two screenshots differ nowhere outside the rectangles ("x0,y0 x1,y1")
same_but() {
    local a=$1 b=$2 r args=()
    shift 2
    for r in "$@"; do args+=(-draw "rectangle $r"); done
    magick "$a" -fill black "${args[@]}" "$WORK/a.png"
    magick "$b" -fill black "${args[@]}" "$WORK/b.png"
    [ "$(compare -metric AE "$WORK/a.png" "$WORK/b.png" null: 2>&1 | cut -d' ' -f1)" = 0 ]
}
# unfolded FILE: its lines with the folds removed
unfolded() { tr -d '\r' < "$1" | sed -z 's/\n //g'; }
work_has() { unfolded "$RIG/data/evolution/calendar/rig-work/calendar.ics" | grep -qx -- "$1"; }
sent() { grep -l . "$DAV"/puts/*.ics > /dev/null 2>&1 && unfolded "$(ls "$DAV"/puts/*.ics | tail -1)" | grep -qE -- "$1"; }
config_set() { local d=$RIG/config/cosmic/io.github.prestonbrown.cosmic_ext_calendar/v1; mkdir -p "$d"; printf '%s' "$2" > "$d/$1"; }

# ---------------------------------------------------------------- a local calendar
scenario
launch
shotas invite-grid
click 120 78     # Invitations in the sidebar
check "the sidebar lists the invitations" wait_for "$WORK/app.log" "events with guests read" 5
sleep 0.5
shotas invitations-drawer
vin "key esc" "wait 0.5"
click 872 340
shotas invite-card
click ${ACCEPT:-496 657}
check "Accept is stored as the answer" within 10 work_has "ATTENDEE;PARTSTAT=ACCEPTED:mailto:$ME"
sleep 1
shotas invite-answered
click 872 340
shotas invite-card-answered
vin "key esc"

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
# A series with a guest, whose occurrence of Monday 10 AM has none.
printf '%b' "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\nBEGIN:VEVENT\r\nUID:sync\r\nDTSTAMP:20270301T080000Z\r\n\
SUMMARY:Sync\r\nDTSTART;TZID=America/New_York:20270301T100000\r\nDTEND;TZID=America/New_York:20270301T110000\r\n\
RRULE:FREQ=WEEKLY;COUNT=4\r\nORGANIZER:mailto:$ME\r\nATTENDEE;PARTSTAT=ACCEPTED:mailto:$ME\r\n\
ATTENDEE;CN=Lena Holt;PARTSTAT=ACCEPTED:mailto:lena@example.test\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:sync\r\nDTSTAMP:20270301T080000Z\r\nRECURRENCE-ID;TZID=America/New_York:20270308T100000\r\n\
SUMMARY:Sync\r\nDTSTART;TZID=America/New_York:20270308T100000\r\nDTEND;TZID=America/New_York:20270308T110000\r\n\
END:VEVENT\r\nEND:VCALENDAR\r\n" > "$DAV/sync.ics"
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

# A new event with a guest.
vin "chord ctrl+n" "wait 1"
vin "text Site visit" "wait 0.3" "chord ctrl+enter" "wait 0.8"
shotas new-details
vin "move 1150 700" "wait 0.6"
shot "$WORK/team.png"
click 470 197 # the Calendar dropdown
click 467 239 # Personal, which invites nobody
vin "move 1150 700" "wait 0.6"
shot "$WORK/personal.png"
# The Calendar value, and the Guests row that empties.
check "a calendar without invitations leaves the editor where it is" \
    same_but "$WORK/team.png" "$WORK/personal.png" "430,178 580,218" "330,490 852,534" "431,130 852,172"
click 470 197
click 467 275 # Team again
click ${GUESTS:-642 511}
vin "text nobody" "wait 0.3"
shotas guests-bad
vin "text @example.test" "wait 0.3"
shotas guests-field
click 830 706   # Add
check "the new event reaches the server with its guest" within 15 sent "mailto:nobody@example.test"
check "with the user as organizer" sent "^ORGANIZER:mailto:$ME\$"
check "and nothing tells the server not to send" bash -c "! grep -q SCHEDULE-AGENT '$DAV'/puts/*.ics"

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
# Taking that back mails the guest again, so it asks, and the question outlasts the bar's 8 seconds.
before=$(puts)
vin "chord ctrl+z" "wait 1"
shotas guests-undo
check "undo waits for a yes before guests are told again" [ "$(puts)" = "$before" ]
vin "key esc" "wait 1.5"
check "keeping the change sends nothing" [ "$(puts)" = "$before" ]
shotas guests-kept
vin "chord ctrl+z" "wait 9"
check "and it can still be undone, however long the question stays" [ "$(puts)" = "$before" ]
vin "key enter" "wait 0.6"
check "the yes sends the old time" within 15 sent "^DTSTART;TZID=America/New_York:20270311T130000"
sleep 1.5
click 872 495
vin "key delete" "wait 0.8"
shotas guests-delete
stored() { grep -lq "UID:demo" "$DAV"/*.ics; }
gone() { ! stored; }
check "a delete waits for a yes" stored
vin "key enter" "wait 0.6"
check "and then removes the event from the server" within 15 gone
sleep 1
vin "chord ctrl+z" "wait 1"
shotas guests-undo-delete
check "undoing the delete waits for a yes too" gone
vin "key enter" "wait 0.6"
check "and then puts the event back, with its guest" within 15 stored
check "which the server hears" within 15 sent "mailto:lena@example.test"

# Ctrl+Z with an event held by the pointer does nothing, and the bar of the change before still runs out.
sleep 1.5
before=$(puts)
drag_demo
vin "key enter" "wait 0.6"
more() { [ "$(puts)" -gt "$before" ]; }
check "the event moves again" within 15 more
sleep 1.5
before=$(puts)
vin "move 872 551" "wait 0.25" "down" "wait 0.3" "move 874 555" "wait 0.2" "move 874 590" "wait 0.2" \
    "chord ctrl+z" "wait 9" "move 874 607" "wait 0.3" "up" "wait 1"
shotas guests-undo-in-drag
vin "key esc" "wait 1"
shotas guests-undo-in-drag-over
vin "chord ctrl+z" "wait 1"
vin "key enter" "wait 0.6"
sleep 2
check "an undo pressed during a drag neither writes nor keeps the bar" [ "$(puts)" = "$before" ]
vin "key esc" "wait 0.5" "key esc" "wait 0.5"

# Deleting an invitation declines it, and taking that back answers the organizer again: both ask.
offsite() { grep -lq "UID:offsite" "$DAV"/*.ics; }
no_offsite() { ! offsite; }
click ${OFFSITE:-996 510}
vin "key delete" "wait 0.8"
shotas organizer-delete
vin "key enter" "wait 0.6"
check "a deleted invitation leaves the server" within 15 no_offsite
sleep 1
vin "chord ctrl+z" "wait 1"
shotas organizer-undo
check "undoing that waits for a yes" no_offsite
vin "key enter" "wait 0.6"
check "and then puts the invitation back" within 15 offsite

# An occurrence without guests, in a series that has some.
sleep 1
click ${SYNC:-499 335}
vin "key delete" "wait 0.8"
shotas series-delete
before=$(puts)
vin "key enter" "wait 0.6"
check "the occurrence is deleted" within 15 more
sleep 1
before=$(puts)
vin "chord ctrl+z" "wait 1.5"
shotas series-undo
check "undoing it waits for a yes, for the guests of the series" [ "$(puts)" = "$before" ]
vin "key enter" "wait 0.6"
check "and then writes the series" within 15 more

gsay "$PASS checks passed"
