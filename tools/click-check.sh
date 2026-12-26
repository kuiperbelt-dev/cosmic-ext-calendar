#!/bin/bash
# Clicks, drags and keys in the real window, against a private EDS, in vdesk. Every check reads the
# result back from the rig, not from the window.
#
#   tools/click-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins && cargo build --release -p eds-calendar --examples`
#
# The pointer and keyboard are vinput.py's virtual devices on vdesk's own compositor.
# Coordinates are for a 1200x760 window, Week view on Wednesday 10 March 2027 (the frozen clock),
# first column (Sunday) from x=314, columns 124 px wide, the 9 AM line at y=252, 56 px an hour. The last
# checks use a narrow window and a small one. Screenshots are compared with ImageMagick.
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
check() { # NAME COMMAND...: runs the command; it must succeed
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; grep -v "sources\|watching" "$WORK/app.log" | tail -12 >&2; dump 2027-03-01 2027-03-15 >&2 || true; exit 1; fi
}
has() { local out; out=$(dump "$1" "$2"); grep -qxF "$3" <<< "$out"; }
hasnt() { ! has "$@"; }
# has_re FROM TO REGEX: a line of the rig's detailed dump (`calendar|title|start|end|uid=..|attendees=N|alarms=N`) matches
has_re() { local out; out=$(dump "$1" "$2" --detail); grep -qE -- "$3" <<< "$out"; }
hasnt_re() { ! has_re "$@"; }
logged() { grep -q -- "$1" "$WORK/app.log"; }
logged_n() { [ "$(grep -c -- "$1" "$WORK/app.log")" -ge "$2" ]; }
# the column's center x for Sunday=0 .. Saturday=6
colx() { echo $((314 + $1 * 124 + 62)); }
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1-${THEME:-dark}.png"; }

scenario() { # starts a fresh rig and app
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start
    set_theme "${THEME:-dark}"
    # Tasks make the all-day row taller, so the event scenarios run without them.
    set_tasks "${TASKS:-false}"
    : > "$WORK/app.log"
    app_start "$WORK/app.log"
    wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
    sleep 1.5
    vin "move 600 500" "wait 0.2" "move 610 505"
}

# stored REGEX: a line of the rig's calendar files, as written there
stored() { grep -rqE -- "$1" "$RIG/data/evolution/calendar"; }
# same_but A B RECT...: the two screenshots differ nowhere outside the rectangles ("x0,y0 x1,y1")
same_but() {
    local a=$1 b=$2 r args=()
    shift 2
    for r in "$@"; do args+=(-draw "rectangle $r"); done
    magick "$a" -fill black "${args[@]}" "$WORK/a.png"
    magick "$b" -fill black "${args[@]}" "$WORK/b.png"
    [ "$(compare -metric AE "$WORK/a.png" "$WORK/b.png" null: 2>&1 | cut -d' ' -f1)" = 0 ]
}
# The keyboard's blinking cursor and the pointer's own highlights are not what is compared, so the pointer is
# parked and no text field has the keyboard when a screenshot is taken for same_but.
still() { vin "move 1150 700" "wait 0.6"; shot "$1"; }
# A new event titled $1, in the editor.
new_event() {
    click "$NEW_X" 81
    sleep 0.6
    vin "text $1" "wait 0.3" "chord ctrl+enter" "wait 0.8"
}
NEW_X=931

click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.4"; }
# drag X0 Y0 X1 Y1: press, a first small move, then the rest in steps, release
drag() {
    local x0=$1 y0=$2 x1=$3 y1=$4
    vin "move $x0 $y0" "wait 0.25" "down" "wait 0.3" "move $((x0 + 2)) $((y0 + 2))" "wait 0.2" \
        "move $(((x0 + x1) / 2)) $(((y0 + y1) / 2))" "wait 0.2" "move $x1 $y1" "wait 0.3" "up" "wait 0.6"
}
settle() { sleep 1.2; }


# ---------------------------------------------------------------- clicks and the keyboard
scenario
click 624 390   # Dentist, Tuesday 11 AM
check "a click opens the card" logged "event selected"
shotas popover-click
vin "key esc" "wait 0.3"
vin "chord ctrl+down" "wait 0.3" "chord ctrl+down" "wait 0.3" "key enter" "wait 0.5"
check "ctrl+down and enter open an event from the keyboard" logged "event opened from the keyboard"
shotas popover-keyboard
vin "key esc"

# ---------------------------------------------------------------- drag one event
scenario
drag 624 380 748 436   # the dentist, Tuesday 11:00, to Wednesday 12:00
settle
check "dragging an event moves it a day and an hour" has 2027-03-09 2027-03-11 "Personal|Dentist|2027-03-10 12:00|2027-03-10 13:00"
check "the old time is empty" hasnt 2027-03-09 2027-03-11 "Personal|Dentist|2027-03-09 11:00|2027-03-09 12:00"
shotas undo-moved
vin "chord ctrl+z" "wait 0.6"
settle
check "ctrl+z takes a move back" has 2027-03-09 2027-03-11 "Personal|Dentist|2027-03-09 11:00|2027-03-09 12:00"
check "the moved time is empty again" hasnt 2027-03-09 2027-03-11 "Personal|Dentist|2027-03-10 12:00|2027-03-10 13:00"

# ---------------------------------------------------------------- an invitation does not move
scenario
drag 872 340 994 396   # the review, which Tomas Reyes organizes, Thursday 10:00, towards Friday 11:00
settle
check "an invitation stays where its organizer put it" has 2027-03-11 2027-03-13 "Work|Quarterly design review|2027-03-11 10:00|2027-03-11 11:30"

# ---------------------------------------------------------------- the bottom edge resizes
scenario
vin "move 624 415" "wait 0.25" "down" "wait 0.3" "move 626 417" "wait 0.2" "move 626 432" "wait 0.2" "move 626 445" "wait 0.4"
shotas resize-preview
vin "up" "wait 0.6"
settle
check "dragging the bottom edge moves the end" has 2027-03-09 2027-03-10 "Personal|Dentist|2027-03-09 11:00|2027-03-09 12:30"
vin "chord ctrl+z" "wait 0.6"
settle
check "ctrl+z takes a resize back" has 2027-03-09 2027-03-10 "Personal|Dentist|2027-03-09 11:00|2027-03-09 12:00"

scenario
drag 872 389 874 445   # the review's edge: an invitation keeps its times
settle
check "an invitation cannot be resized" has 2027-03-11 2027-03-13 "Work|Quarterly design review|2027-03-11 10:00|2027-03-11 11:30"

scenario
drag "$(colx 2)" 270 "$(colx 2)" 326   # Tuesday's standup, one hour longer
sleep 0.6
shotas resize-scope
vin "key enter" "wait 0.5"   # This event, as it opens
settle
check "resizing one occurrence changes only that day" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-09 09:00|2027-03-09 10:15"
check "the other days keep their length" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-08 09:00|2027-03-08 09:15"

scenario
drag "$(colx 1)" 270 "$(colx 1)" 298   # Monday's standup, half an hour longer
sleep 0.6
vin "key down" "key down" "key enter" "wait 0.5"   # All events
settle
check "resizing all events changes every day's length" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-09 09:00|2027-03-09 09:45"
check "and keeps their start" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-12 09:00|2027-03-12 09:45"

# ---------------------------------------------------------------- repeating: this event
scenario
drag "$(colx 2)" 262 "$(colx 2)" 332   # Tuesday's standup, 70 px down is 75 minutes
sleep 0.6
shotas scope-dialog
vin "key enter" "wait 0.5"   # This event, as it opens
settle
check "this event moves only that day" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-09 10:15|2027-03-09 10:30"
check "the other days stay" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-08 09:00|2027-03-08 09:15"
check "the moved day's old slot is empty" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-09 09:00|2027-03-09 09:15"

# ---------------------------------------------------------------- repeating: all events
scenario
drag "$(colx 1)" 262 "$(colx 2)" 318   # Monday's standup, a day and an hour later
sleep 0.6
vin "key down" "key down" "key enter" "wait 0.5"   # All events
settle
check "all events moves the whole series" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-09 10:00|2027-03-09 10:15"
check "the series follows to the new weekdays" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-13 10:00|2027-03-13 10:15"
check "Monday no longer has one" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-08 09:00|2027-03-08 09:15"
check "Monday has none at the new time either" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-08 10:00|2027-03-08 10:15"

# ---------------------------------------------------------------- cancel keeps everything
scenario
drag "$(colx 3)" 262 "$(colx 3)" 332
sleep 0.5
vin "key esc" "wait 0.5"   # Cancel
settle
check "cancel changes nothing" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-10 09:00|2027-03-10 09:15"

# ---------------------------------------------------------------- delete, with undo
DENTIST="Personal|Dentist|2027-03-09 11:00|2027-03-09 12:00"
scenario
click 624 390   # Dentist
vin "key delete" "wait 0.6"
sleep 0.4
shotas delete-undo
check "a delete is written at once" hasnt 2027-03-09 2027-03-10 "$DENTIST"
vin "chord ctrl+z" "wait 1.2"
check "ctrl+z undoes the delete" logged "change undone"
check "undo puts the event back" has 2027-03-09 2027-03-10 "$DENTIST"
sleep 9.5
check "an undone delete stays" has 2027-03-09 2027-03-10 "$DENTIST"
click 624 390
vin "key delete" "wait 0.6"
sleep 9.5
check "a delete stays after the undo time runs out" hasnt 2027-03-09 2027-03-10 "$DENTIST"

# Undo of a delete with people and an alert brings them back, and so does undo of the whole series.
scenario
click "$(colx 3)" 262   # Wednesday's standup
vin "key delete" "wait 0.6"
vin "key down" "key down" "key enter" "wait 0.5"   # All events
sleep 1
check "deleting all events is written at once" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-10 09:00|2027-03-10 09:15"
vin "chord ctrl+z" "wait 1.5"
check "undo brings the whole series back with its attendee and alert" has_re 2027-03-10 2027-03-11 '^Work\|Standup\|2027-03-10 09:00\|2027-03-10 09:15\|uid=standup\|attendees=1\|alarms=1$'
check "and its skipped day" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-03 09:00|2027-03-03 09:15"
check "and its moved day" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-04 10:00|2027-03-04 10:15"

scenario
click 624 390
vin "key delete" "wait 0.6"
sleep 0.6
vin "chord ctrl+q"
for _ in $(seq 50); do app_alive || break; sleep 0.1; done
check "quitting writes the delete that waits and ends the app" hasnt 2027-03-09 2027-03-10 "$DENTIST"
check "the app has ended" bash -c "! kill -0 $APP_PID 2> /dev/null"

# ---------------------------------------------------------------- edit an existing event
scenario
click 624 390   # Dentist
click 604 533   # Edit in its card
sleep 0.6
shotas editor-edit
vin "chord ctrl+a" "text checkup" "wait 0.2" "key enter" "wait 0.5"
settle
check "editing renames the event and keeps its time" has 2027-03-09 2027-03-10 "Personal|checkup|2027-03-09 11:00|2027-03-09 12:00"

# ---------------------------------------------------------------- the card beside events at the window's edges
scenario
click 872 340   # the review, in the right half
sleep 0.5
shotas popover-right
vin "key esc" "wait 0.3" "chord ctrl+1" "wait 0.8"
click 500 262   # Day view: the standup spans the whole width
sleep 0.5
shotas popover-day
vin "key esc"

# ---------------------------------------------------------------- the move shows where it will land
scenario
vin "move 624 380" "wait 0.25" "down" "wait 0.3" "move 626 382" "wait 0.2" "move 686 420" "wait 0.2" "move 748 450" "wait 0.5"
shotas drag-preview
vin "up" "wait 0.6"
settle
check "a drag that ends elsewhere still lands" has 2027-03-09 2027-03-11 "Personal|Dentist|2027-03-10 12:15|2027-03-10 13:15"

# ---------------------------------------------------------------- new event
scenario
click 931 81   # New event
sleep 0.8
shotas editor-new
vin "text lunch" "wait 0.3" "key enter" "wait 0.5"
settle
check "a new event is added from the editor" has 2027-03-10 2027-03-11 "Personal|lunch|2027-03-10 10:00|2027-03-10 11:00"
shotas after-new

# ---------------------------------------------------------------- create from an empty slot
scenario
click "$(colx 5)" 534   # Friday, the quarter hour after 2 PM
sleep 0.6
shotas slot-click
vin "text slotclick" "wait 0.3" "key enter" "wait 0.5"
settle
check "a click on an empty slot adds an hour-long event there" has 2027-03-12 2027-03-13 "Personal|slotclick|2027-03-12 14:00|2027-03-12 15:00"

scenario
vin "move $(colx 5) 534" "wait 0.25" "down" "wait 0.3" "move $(($(colx 5) + 2)) 536" "wait 0.2" "move $(($(colx 5) + 2)) 570" "wait 0.2" "move $(($(colx 5) + 2)) 590" "wait 0.5"
shotas create-drag
vin "up" "wait 0.8"
vin "text dragmade" "wait 0.3" "key enter" "wait 0.5"
settle
check "dragging over empty slots adds an event as long as the drag" has 2027-03-12 2027-03-13 "Personal|dragmade|2027-03-12 14:00|2027-03-12 15:15"

scenario
click "$(colx 5)" 163   # Friday in the all-day row
sleep 0.6
shotas allday-click
vin "text banner" "wait 0.3" "key enter" "wait 0.5"
settle
check "a click in the all-day row adds an all-day event" has 2027-03-12 2027-03-13 "Personal|banner|2027-03-12 00:00|2027-03-13 00:00"

# ---------------------------------------------------------------- the date picker
# A new event's editor: the Starts button at (528,279), Add at (832,706). Its month has a day every 32 px,
# Sunday the 14th at (467,432).
scenario
new_event picked
click 528 279   # Starts
shotas date-picker
click 563 432   # Wednesday the 17th
sleep 0.5
click 832 706   # Add
settle
check "a date picked from the month is the date saved, and the end follows" has 2027-03-17 2027-03-18 "Personal|picked|2027-03-17 10:00|2027-03-17 11:00"

scenario
new_event keyed
click 528 279
vin "key right" "wait 0.2" "key down" "wait 0.2"
shotas date-picker-keys
vin "key enter" "wait 0.6" "chord ctrl+a" "wait 0.2"
click 832 706
settle
check "arrows and Enter pick a date" has 2027-03-18 2027-03-19 "Personal|keyed|2027-03-18 10:00|2027-03-18 11:00"

scenario
new_event paged
click 528 327   # Ends
vin "key pagedown" "wait 0.2" "key enter" "wait 0.6"
click 528 327
shotas date-picker-range
vin "key esc" "wait 0.5"
click 832 706
settle
check "Page Down goes a month on" has_re 2027-03-10 2027-03-11 '^Personal\|paged\|2027-03-10 10:00\|2027-04-10 11:00\|'

scenario
new_event homed
click 528 279
vin "key pagedown" "wait 0.2" "key t" "wait 0.2" "key left" "wait 0.2" "key enter" "wait 0.6"
click 832 706
settle
check "T goes back to today" has 2027-03-09 2027-03-10 "Personal|homed|2027-03-09 10:00|2027-03-09 11:00"

scenario
new_event escaped
click 528 279
vin "key right" "wait 0.2" "key esc" "wait 0.6"
check "Escape saves nothing by itself" hasnt 2027-03-10 2027-03-11 "Personal|escaped|2027-03-10 10:00|2027-03-10 11:00"
click 832 706   # Add: there only if the editor is still open
settle
check "Escape closes the month alone, with the date as it was" has 2027-03-10 2027-03-11 "Personal|escaped|2027-03-10 10:00|2027-03-10 11:00"

scenario
new_event outside
click 528 279
click 760 105   # beside the Task switch, outside the month
click 832 706
settle
check "a click outside closes the month alone" has 2027-03-10 2027-03-11 "Personal|outside|2027-03-10 10:00|2027-03-10 11:00"

# ---------------------------------------------------------------- quick add keeps its size and place
scenario
vin "chord ctrl+n" "wait 0.8"
still "$WORK/quick-empty.png"
vin "text lunch with Ana friday 12:30 at Cafe weekly" "wait 0.8"
still "$WORK/quick-typed.png"
# The line with what was read from it, and the two buttons that become usable.
check "typing in quick add moves nothing" same_but "$WORK/quick-empty.png" "$WORK/quick-typed.png" "318,286 882,520" "340,532 866,570"

# ---------------------------------------------------------------- all day moves nothing
scenario
click 624 390   # Dentist
click 604 533   # Edit
sleep 0.6
click 462 193   # All day, on
click 462 193   # and off: the keyboard has left the title, as it has after the next click
still "$WORK/timed.png"
click 462 193
still "$WORK/allday.png"
shotas editor-all-day
check "All day keeps the dialog and every row where it was" same_but "$WORK/timed.png" "$WORK/allday.png" "438,181 488,205" "628,217 742,303"
check "and the times are gone" bash -c "! magick compare -metric AE '$WORK/timed.png' '$WORK/allday.png' null: 2> /dev/null"

# ---------------------------------------------------------------- notes on several lines
scenario
new_event noted
click 640 540   # Notes
vin "text first line" "key enter" "key enter" "text third" "wait 0.3"
shotas editor-notes
vin "chord ctrl+enter" "wait 0.5"
settle
check "Enter breaks the line and Ctrl+Enter saves" stored '^DESCRIPTION:first line\\n\\nthird'

NOTES='DESCRIPTION;LANGUAGE=en:\n  Bring the card.\n\n<b>Room\, 2</b>\n'
kill "$APP_PID" 2> /dev/null || true
wait "$APP_PID" 2> /dev/null || true
APP_PID=
rig_start
set_theme "${THEME:-dark}"
set_tasks false
# No EDS has read the file yet.
# awk -v reads the backslash escapes once, so they are doubled for it.
awk -v notes="${NOTES//\\/\\\\}" '{ print } /^SUMMARY:Dentist/ { printf "%s\r\n", notes }' \
    "$RIG/data/evolution/calendar/system/calendar.ics" > "$WORK/dentist.ics"
cp "$WORK/dentist.ics" "$RIG/data/evolution/calendar/system/calendar.ics"
: > "$WORK/app.log"
app_start "$WORK/app.log"
wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
sleep 1.5
click 624 390   # Dentist
vin "chord ctrl+e" "wait 0.8"
shotas editor-stored-notes
vin "chord ctrl+a" "text recall" "wait 0.2" "key enter" "wait 0.5"
settle
check "the renamed event is stored" stored '^SUMMARY:recall'
check "notes that were not touched are stored as they were" grep -rqF -- "$NOTES" "$RIG/data/evolution/calendar/system/calendar.ics"

# ---------------------------------------------------------------- repeat rules as other programs write them
# A Thursday series as Google writes it (its parts in the order EDS stores them), and the second Tuesday as
# Outlook does, at 2 and 3 PM.
CHESS='RRULE:FREQ=WEEKLY;BYDAY=TH;WKST=SU'
CLUB='RRULE:FREQ=MONTHLY;BYDAY=TU;BYSETPOS=2'
vevent() { # UID START END RULE TITLE
    printf 'BEGIN:VEVENT\r\nUID:%s\r\nDTSTAMP:20270301T000000Z\r\nDTSTART:%s\r\nDTEND:%s\r\n%s\r\nSUMMARY:%s\r\nEND:VEVENT\r\n' "$@"
}
kill "$APP_PID" 2> /dev/null || true
wait "$APP_PID" 2> /dev/null || true
APP_PID=
rig_start
set_theme "${THEME:-dark}"
set_tasks false
ICS="$RIG/data/evolution/calendar/system/calendar.ics"
{
    grep -v '^END:VCALENDAR' "$ICS"
    vevent chess 20270311T140000 20270311T150000 "$CHESS" chess
    vevent club 20270309T150000 20270309T160000 "$CLUB" club
    printf 'END:VCALENDAR\r\n'
} > "$WORK/rules.ics"
cp "$WORK/rules.ics" "$ICS"
: > "$WORK/app.log"
app_start "$WORK/app.log"
wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
sleep 1.5
click 624 600   # the club, Tuesday 3 PM
shotas rule-card
vin "chord ctrl+e" "wait 0.8"
shotas rule-second-tuesday
vin "key esc" "wait 0.3" "key esc" "wait 0.5"
click 872 545   # chess, Thursday 2 PM
vin "chord ctrl+e" "wait 0.8"
shotas rule-thursday
vin "chord ctrl+a" "text gambit" "wait 0.2" "key enter" "wait 0.8"
vin "key down" "key down" "key enter" "wait 0.5"   # All events
settle
check "the renamed series is stored" stored '^SUMMARY:gambit'
check "a rule that was not touched is stored as it was" stored "^$CHESS"$'\r?$'
click 872 545
vin "chord ctrl+e" "wait 0.8"
click 520 235   # Starts
vin "key right" "wait 0.2" "key enter" "wait 0.6"
shotas rule-moved-to-friday
click 830 707   # Save
sleep 0.8
vin "key down" "key down" "key enter" "wait 0.5"   # All events
settle
check "moving a whole series moves the day its rule names" stored '^RRULE:FREQ=WEEKLY;BYDAY=FR;WKST=SU'
check "and its dates" has_re 2027-03-18 2027-03-20 '\|gambit\|2027-03-19 14:00\|'

# ---------------------------------------------------------------- an organizer's event
scenario
click 872 340   # the review
click 487 724   # Edit
sleep 0.8
still "$WORK/before.png"
shotas editor-organizer
click 500 235   # where Starts is: a date and no button
still "$WORK/after.png"
check "an organizer's date opens no month" same_but "$WORK/before.png" "$WORK/after.png" "430,86 860,131"

# ---------------------------------------------------------------- drag all-day and multi-day events
scenario
drag "$(colx 2)" 163 "$(colx 3)" 163   # Spring break, Monday to Wednesday, one day right
settle
check "dragging an all-day bar moves it a day" has 2027-03-08 2027-03-13 "Family|Spring break|2027-03-09 00:00|2027-03-12 00:00"
check "the old first day is empty" hasnt 2027-03-08 2027-03-13 "Family|Spring break|2027-03-08 00:00|2027-03-11 00:00"

scenario
vin "chord ctrl+3" "wait 1"
drag 500 301 500 423   # Spring break in Month, one week down
settle
check "dragging a Month bar down a row moves it a week" has 2027-03-14 2027-03-20 "Family|Spring break|2027-03-15 00:00|2027-03-18 00:00"

scenario
vin "chord ctrl+3" "wait 1"
drag 300 301 433 301   # Family dinner in Month, Sunday to Monday
settle
check "dragging a Month event moves it a day and keeps its time" has 2027-03-08 2027-03-09 "Family|Family dinner|2027-03-08 17:00|2027-03-08 19:00"

# ---------------------------------------------------------------- this and following
scenario
drag "$(colx 3)" 262 "$(colx 3)" 332   # Wednesday's standup, 75 minutes later
sleep 0.6
shotas scope-following
vin "key down" "key enter" "wait 0.5"   # This and following
settle
check "this and following moves the occurrence" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-10 10:15|2027-03-10 10:30"
check "and the ones after it" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-11 10:15|2027-03-11 10:30"
check "the old series ends before it" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-10 09:00|2027-03-10 09:15"
check "the days before stay" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-09 09:00|2027-03-09 09:15"
check "no later day keeps the old time" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-11 09:00|2027-03-11 09:15"
check "an earlier moved instance stays" has 2027-03-01 2027-03-15 "Work|Standup|2027-03-04 10:00|2027-03-04 10:15"
check "the new series keeps the attendee and the alert" has_re 2027-03-10 2027-03-11 '^Work\|Standup\|2027-03-10 10:15\|2027-03-10 10:30\|uid=[^|]+\|attendees=1\|alarms=1$'
check "the new series has its own UID" hasnt_re 2027-03-10 2027-03-11 'Standup\|2027-03-10 10:15.*uid=standup\|'
check "the old series keeps its attendee and alert" has_re 2027-03-09 2027-03-10 '^Work\|Standup\|2027-03-09 09:00\|2027-03-09 09:15\|uid=standup\|attendees=1\|alarms=1$'

scenario
click "$(colx 3)" 262   # Wednesday's standup
vin "key delete" "wait 0.6"
click 348 376   # the "This and following" row
click 826 466   # Delete
sleep 1
check "deleting this and following ends the series" hasnt 2027-03-10 2027-03-15 "Work|Standup|2027-03-11 09:00|2027-03-11 09:15"
check "and keeps the days before" has 2027-03-08 2027-03-10 "Work|Standup|2027-03-09 09:00|2027-03-09 09:15"
vin "chord ctrl+z" "wait 1.5"
check "undo brings back this and the following days" has 2027-03-10 2027-03-15 "Work|Standup|2027-03-11 09:00|2027-03-11 09:15"
check "as one series with its attendee and alert" has_re 2027-03-10 2027-03-11 '^Work\|Standup\|2027-03-10 09:00\|2027-03-10 09:15\|uid=standup\|attendees=1\|alarms=1$'

# ---------------------------------------------------------------- move to another calendar
scenario
click 624 390   # Dentist
click 604 533   # Edit
sleep 0.6
click 470 153   # the calendar dropdown
sleep 0.5
click 460 266   # Family
shotas editor-calendar
click 830 707   # Save
settle
check "an event moves to the calendar chosen" has 2027-03-09 2027-03-10 "Family|Dentist|2027-03-09 11:00|2027-03-09 12:00"
check "and is gone from the old one" hasnt 2027-03-09 2027-03-10 "Personal|Dentist|2027-03-09 11:00|2027-03-09 12:00"

# An event with people and an alert moves with its UID, people and alert; a series moves whole.
scenario
click 872 340   # the review
click 487 724   # Edit
sleep 0.8
click 470 153   # the calendar dropdown
sleep 0.5
click 460 266   # Family
click 830 707   # Save
settle
check "an event with invitees and an alert moves to the calendar chosen" has_re 2027-03-11 2027-03-12 '^Family\|Quarterly design review\|2027-03-11 10:00\|2027-03-11 11:30\|uid=review\|attendees=4\|alarms=1$'
check "and is gone from the old one" hasnt_re 2027-03-11 2027-03-12 '^Work\|Quarterly'

scenario
click "$(colx 3)" 262   # Wednesday's standup
click 728 527   # Edit
sleep 0.8
click 470 153   # the calendar dropdown
sleep 0.5
click 460 266   # Family
shotas editor-calendar-series
click 830 707   # Save
settle
check "a repeating event moves whole, with its UID, attendee and alert" has_re 2027-03-10 2027-03-11 '^Family\|Standup\|2027-03-10 09:00\|2027-03-10 09:15\|uid=standup\|attendees=1\|alarms=1$'
check "with its moved day" has 2027-03-01 2027-03-15 "Family|Standup|2027-03-04 10:00|2027-03-04 10:15"
check "and nothing is left in the old calendar" hasnt 2027-03-01 2027-03-15 "Work|Standup|2027-03-09 09:00|2027-03-09 09:15"

# ---------------------------------------------------------------- another program changes a calendar
scenario
before=$(grep -c "events:" "$WORK/app.log")
t0=$(date +%s%3N)
add_event Family "Added elsewhere" 2027-03-10T15:00 60
t_added=$(date +%s%3N)
for _ in $(seq 250); do [ "$(grep -c "events:" "$WORK/app.log")" -gt "$before" ] && break; sleep 0.02; done
t1=$(date +%s%3N)
gsay "another program's change was read $((t1 - t0)) ms after it started ($((t_added - t0)) ms of that is the other program running)"
check "a change from another program is read within 1.5 seconds" [ $((t1 - t0)) -lt 1500 ]
sleep 0.5
shotas live-update

# ---------------------------------------------------------------- tasks: check off, card, undo
# With tasks on, the all-day row is one task row taller than above.
tlist() { "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" exec "$GUI_REPO/target/release/examples/dump_tasks" "$1"; }
task_is() { local out; out=$(tlist "$1"); grep -qF -- "$2" <<< "$out"; }
TASKS=true scenario
shotas tasks-week
click 696 188   # the overdue dishes, in today's all-day row
settle
check "the circle checks a task off" task_is Chores "dishes|Do the dishes|COMPLETED"
shotas task-done
vin "chord ctrl+z" "wait 1.5"
check "ctrl+z opens it again" task_is Chores "dishes|Do the dishes|NEEDS-ACTION"
click 750 309   # the timed water bill's title
shotas task-card
click 773 521   # Open in Listastic
sleep 0.8
check "the card opens Listastic" grep -q cosmic-ext-listastic "$WORK/fake.log"
click 697 309   # its circle
settle
check "a repeating task is checked off" logged "task checked"
check "and stays open for its next date" task_is Chores "bill|Pay the water bill|NEEDS-ACTION"
shotas task-rolled

# ---------------------------------------------------------------- a new event from a slot, made a task
scenario
click "$(colx 5)" 534   # Friday, the quarter hour after 2 PM
sleep 0.6
vin "text call the roofer" "wait 0.3"
click 446 105   # Task
shotas slot-task
vin "key enter" "wait 1.5"
check "the Task switch saves a task due at the slot's time" grep -rq "^DUE.*:20270312T140000" "$RIG/data/evolution/tasks"
check "with the title typed in the event editor" task_is Personal "|call the roofer|NEEDS-ACTION"

# ---------------------------------------------------------------- quick add, with undo
TASKS=true scenario
vin "chord ctrl+n" "wait 0.6" "text lunch with Ana friday 12:30 to 1:30 at Cafe #work" "wait 0.6"
shotas quick-event
vin "key enter" "wait 0.5"
settle
check "quick add saves the event it read" has 2027-03-12 2027-03-13 "Work|lunch with Ana|2027-03-12 12:30|2027-03-12 13:30"
shotas quick-added
vin "chord ctrl+z" "wait 1.5"
check "and ctrl+z takes it back" hasnt 2027-03-12 2027-03-13 "Work|lunch with Ana|2027-03-12 12:30|2027-03-12 13:30"
vin "chord ctrl+n" "wait 0.6" "text task water the plants today #errands" "wait 0.6"
shotas quick-task
vin "key enter" "wait 1.5"
check "quick add saves a task to the list named" task_is Errands "|water the plants|"
vin "chord ctrl+z" "wait 1.5"
check "and ctrl+z removes it" bash -c "! '$GUI_REPO/tools/test-eds.sh' ctl '$RIG' exec '$GUI_REPO/target/release/examples/dump_tasks' Errands | grep -q 'water the plants'"

# ---------------------------------------------------------------- the first-run screen
kill "$APP_PID" 2> /dev/null || true
wait "$APP_PID" 2> /dev/null || true
rig_start --empty
set_theme "${THEME:-dark}"
: > "$WORK/app.log"
app_start "$WORK/app.log"
check "an empty computer has nothing local" wait_for "$WORK/app.log" "local events: false" 30
sleep 1
shotas first-run-empty
# "Use this computer only" says what it did in a toast, and its Undo brings the screen back.
vin "move 782 298" "wait 0.3" "down" "wait 0.1" "up" "wait 1"
shotas first-run-chosen
: > "$WORK/app.log"
vin "move 725 721" "wait 0.3" "down" "wait 0.1" "up" "wait 1"
check "Undo asks about the local calendars again" wait_for "$WORK/app.log" "local events: false" 10
shotas first-run-undone
# The choice is still there after a restart.
vin "move 782 298" "wait 0.3" "down" "wait 0.1" "up" "wait 1"
kill "$APP_PID" 2> /dev/null || true
wait "$APP_PID" 2> /dev/null || true
: > "$WORK/app.log"
app_start "$WORK/app.log"
check "the restarted window reads its events" wait_for "$WORK/app.log" "first events shown" 30
sleep 1
check "and does not ask about local calendars again" bash -c "! grep -q 'local events' '$WORK/app.log'"
shotas first-run-restarted
# Back to the first-run screen for what follows.
rm "$RIG/config/cosmic/io.github.prestonbrown.cosmic_ext_calendar/v1/local_only"
kill "$APP_PID" 2> /dev/null || true
wait "$APP_PID" 2> /dev/null || true
: > "$WORK/app.log"
app_start "$WORK/app.log"
check "without the setting it asks again" wait_for "$WORK/app.log" "local events: false" 30
add_event Personal "Already here" 2025-06-10T15:00 60
kill "$APP_PID" 2> /dev/null || true
wait "$APP_PID" 2> /dev/null || true
: > "$WORK/app.log"
app_start "$WORK/app.log"
check "an old local event is found" wait_for "$WORK/app.log" "local events: true" 30
sleep 1.5
shotas first-run-with-events

# ---------------------------------------------------------------- About, shortcuts, and leaving
vin "move 182 23" "wait 0.3" "down" "wait 0.1" "up" "wait 0.8"
shotas view-menu
# About is the last entry; its drawer takes the place of the menu.
vin "move 228 671" "wait 0.3" "down" "wait 0.1" "up" "wait 1"
shotas about
vin "chord ctrl+shift+slash" "wait 0.8"
shotas shortcuts
ended() { ! kill -0 "$APP_PID" 2> /dev/null; }
left_cleanly() {
    local i
    for i in $(seq 100); do ended && break; sleep 0.1; done
    ended && wait "$APP_PID"
}
# Quit straight after a new event: the write is answered first.
vin "key esc" "wait 0.3" "chord ctrl+n" "wait 1" "text lastword" "wait 0.3" "key enter" "chord ctrl+q"
check "ctrl+q ends the app with status 0" left_cleanly
check "and the event written just before is stored" grep -rq "SUMMARY:lastword" "$RIG/data/evolution/calendar"
: > "$WORK/app.log"
app_start "$WORK/app.log"
wait_for "$WORK/app.log" "local events: true" 30 || gdie "no events"
sleep 1.5
vin "move 600 500" "wait 0.2" "chord ctrl+w"
check "closing the window ends it too" left_cleanly

# ---------------------------------------------------------------- narrow and small windows
resized() { # WxH W H: a new virtual desktop of this size with its own pointer
    vdesk stop > /dev/null 2>&1
    VD_UP=0
    vd_start "$1"
    rm -f "$WORK/vinput.sock"
    vin_start "$2" "$3"
}
editor_by_keys() { # TITLE
    scenario
    vin "chord ctrl+n" "wait 0.8" "text $1" "wait 0.3" "chord ctrl+enter" "wait 1"
}

resized 520x760 520 760
editor_by_keys slim
vin "move 510 750" "wait 0.3"
click 148 240   # All day, on
click 148 240   # and off
vin "move 510 750" "wait 0.6"
shot "$WORK/timed.png"
shotas narrow-editor
click 148 240
vin "move 510 750" "wait 0.6"
shot "$WORK/allday.png"
shotas narrow-all-day
check "All day moves nothing in a narrow window" same_but "$WORK/timed.png" "$WORK/allday.png" "124,225 174,251" "122,301 236,340" "122,389 236,428"

resized 600x500 600 500
editor_by_keys tiny
shotas small-editor
vin "move 300 300" "wait 0.2" "scroll 30" "wait 0.8"
click 340 330   # Notes, at the end of the fields
vin "text reached" "wait 0.3"
shotas small-editor-scrolled
click 532 447   # Add
settle
check "a small window reaches the notes and the Add button" stored '^DESCRIPTION:reached'

gsay "$PASS checks passed"
