#!/bin/bash
# Dialogs, Escape and undo in the real window, against a private EDS, in vdesk. Every check reads the result
# back from the rig. The calendar service is held still where a check needs a write to be unanswered.
#
#   tools/dialog-check.sh    needs `cargo build --release --workspace --bins && cargo build --release -p eds-calendar --examples`
#
# Coordinates are for a 1200x760 window, as in click-check.sh. KEEP_GOING=1 runs past a failed check.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
vd_start 1200x760
vin_start 1200 760

PASS=0 FAILED=0
check() { # NAME COMMAND...
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; return; fi
    gsay "FAIL $name"
    FAILED=$((FAILED + 1))
    grep -v "sources\|watching" "$WORK/app.log" | tail -12 >&2
    [ -n "${KEEP_GOING:-}" ] || exit 1
}
has() { local out; out=$(dump "$1" "$2"); grep -qxF "$3" <<< "$out"; }
hasnt() { ! has "$@"; }
logged() { grep -q -- "$1" "$WORK/app.log"; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.4"; }
drag() { vin "move $1 $2" "wait 0.25" "down" "wait 0.3" "move $(($1 + 2)) $(($2 + 2))" "wait 0.2" \
    "move $(((1 * $1 + $3) / 2)) $((($2 + $4) / 2))" "wait 0.2" "move $3 $4" "wait 0.3" "up" "wait 0.4"; }
settle() { sleep 1.2; }
example() { "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" exec env TZ=America/New_York "$GUI_REPO/target/release/examples/$1" "${@:2}"; }
task_is() { local out; out=$(example dump_tasks "$1"); grep -qF -- "$2" <<< "$out"; }
# hold / go: the rig's calendar service stops answering, and goes on.
service_pid() { cat "$RIG"/pids/evolution-calendar-factory*; }
hold() { kill -STOP $(service_pid); }
go() { kill -CONT $(service_pid); }

scenario() {
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start
    set_theme "${THEME:-dark}"
    set_tasks "${TASKS:-false}"
    : > "$WORK/app.log"
    app_start "$WORK/app.log" ${APP_ENV:-}
    wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
    sleep 1.5
    vin "move 600 500" "wait 0.2" "move 610 505"
}

DENTIST="Personal|Dentist|2027-03-09 11:00|2027-03-09 12:00"
MOVED="Personal|Dentist|2027-03-10 12:00|2027-03-10 13:00"

# ---------------------------------------------------------------- Escape in a text field of the editor
scenario
vin "chord ctrl+n" "wait 0.6" "text first" "wait 0.3" "chord ctrl+enter" "wait 0.8"
click 600 151   # the title field
vin "key esc" "wait 0.5"
vin "chord ctrl+n" "wait 0.6" "text second friday 3pm" "wait 0.3" "key enter" "wait 0.5"
settle
check "one Escape closes the editor from its title field" has 2027-03-12 2027-03-13 "Personal|second|2027-03-12 15:00|2027-03-12 16:00"
check "and saves nothing of it" bash -c "! grep -rq SUMMARY:first '$RIG/data/evolution/calendar'"

# ---------------------------------------------------------------- keys behind an open dialog
click 500 265   # Monday's standup: deleting it asks which events
vin "key delete" "wait 0.6" "key pagedown" "wait 0.4" "chord ctrl+3" "wait 0.4" "chord ctrl+t" "wait 0.4" "key pagedown" "wait 0.4" "key esc" "wait 0.5" "key esc" "wait 0.5"
drag 624 380 748 436   # the dentist is still where it was: this week, in Week
settle
check "view keys wait while a dialog is open" has 2027-03-09 2027-03-11 "$MOVED"

# ---------------------------------------------------------------- undo before the calendar has answered
scenario
hold
drag 624 380 748 436
vin "chord ctrl+z" "wait 0.3"
drag 376 720 500 720   # Family dinner, Sunday to Monday
go
sleep 3
check "undo pressed before the answer holds after another change" has 2027-03-09 2027-03-11 "$DENTIST"
check "and the moved time is empty" hasnt 2027-03-09 2027-03-11 "$MOVED"
check "the other change stays" has 2027-03-08 2027-03-09 "Family|Family dinner|2027-03-08 17:00|2027-03-08 19:00"

scenario
hold
drag 624 380 748 436
vin "chord ctrl+z" "wait 0.3"
sleep 9
go
sleep 3
check "undo pressed before the answer holds past the bar's time" has 2027-03-09 2027-03-11 "$DENTIST"

# ---------------------------------------------------------------- undo after another program's change
TASKS=true scenario
# The window may not have heard of the change when it is clicked right after.
example rename Chores "Do the dishes" "Do all the dishes"
click 696 188   # the overdue dishes
settle
check "checking a task off keeps the title another program just gave it" task_is Chores "|Do all the dishes|COMPLETED"
example rename Chores "Do all the dishes" "Do them all"
vin "chord ctrl+z" "wait 1.5"
check "undo leaves a task that another program changed since" task_is Chores "|Do them all|COMPLETED"
check "and the window says so" logged "a task changed since was not undone\|write [0-9]* failed: changed"

TASKS=true scenario
vin "chord ctrl+n" "wait 0.6" "text task water the plants today #errands" "wait 0.6" "key enter" "wait 0.5"
settle
check "quick add saves a task" task_is Errands "|water the plants|"
example rename Errands "water the plants" "water the ferns"
vin "chord ctrl+z" "wait 1.5"
check "undo leaves a new task that another program changed since" task_is Errands "|water the ferns|"

# A repeating task moves to its next date when checked off, and comes back whole.
TASKS=true scenario
bill() { "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" exec bash -c 'cat "$XDG_DATA_HOME"/evolution/tasks/*/tasks.ics' | tr -d '\r' | sed -z 's/\n //g' \
    | awk '/^BEGIN:VTODO/ {t=""} {t=t $0 "\n"} /^END:VTODO/ && t ~ /\nUID:bill\n/ {printf "%s", t}' | grep -E '^(DUE|RRULE|STATUS|SUMMARY)' | sort; }
was=$(bill)
click 697 309   # the water bill's circle
sleep 7         # EDS writes its files some seconds after a change
rolled=$(bill)
vin "chord ctrl+z" "wait 1"
sleep 7
check "the rig has the repeating task" [ -n "$was" ]
check "checking a repeating task off moves it on" [ "$rolled" != "$was" ]
check "undo gives it back its date and rule" [ "$(bill)" = "$was" ]

scenario
vin "chord ctrl+n" "wait 0.6" "text lunch friday 12:30" "wait 0.6" "key enter" "wait 0.5"
settle
check "quick add saves" has 2027-03-12 2027-03-13 "Personal|lunch|2027-03-12 12:30|2027-03-12 13:30"
example rename Personal lunch "lunch with Ana"
sleep 1
vin "chord ctrl+z" "wait 1.5"
check "undo leaves a new event that another program changed since" has 2027-03-12 2027-03-13 "Personal|lunch with Ana|2027-03-12 12:30|2027-03-12 13:30"
# The line that says so stands above the grid, 45 px lower than before it.
click "$((314 + 5 * 124 + 62))" 620   # Friday afternoon
sleep 0.8
vin "text below the line" "wait 0.3" "key enter" "wait 0.5"
settle
afternoon() { local out; out=$(dump 2027-03-12 2027-03-13); grep -qE '^Personal\|below the line\|2027-03-12 1[45]:' <<< "$out" || { echo "$out" >&2; return 1; }; }
check "the grid keeps its place when a line appears above it" afternoon

# ---------------------------------------------------------------- dates typed as numbers
if locale -a 2> /dev/null | grep -qi '^en_GB.utf-\?8$'; then
    APP_ENV=LC_TIME=en_GB.UTF-8 scenario
    vin "chord ctrl+n" "wait 0.6" "text rent 3/4 at 10am" "wait 0.6" "key enter" "wait 0.5"
    settle
    check "3/4 is April 3 where the day comes first" has 2027-04-03 2027-04-04 "Personal|rent|2027-04-03 10:00|2027-04-03 11:00"
else
    check "the en_GB locale is installed, for dates typed as numbers" false
fi

# ---------------------------------------------------------------- what is closed comes back
stored() { grep -rqE -- "$1" "$RIG/data/evolution/calendar"; }
not_stored() { ! stored "$1"; }
scenario
vin "chord ctrl+n" "wait 0.6" "text kept friday 3pm" "wait 0.4" "key esc" "wait 0.5"
vin "chord ctrl+z" "wait 0.6" "key enter" "wait 0.5"
settle
check "Undo brings back a dismissed quick add, with its words" has 2027-03-12 2027-03-13 "Personal|kept|2027-03-12 15:00|2027-03-12 16:00"
vin "chord ctrl+n" "wait 0.6" "text draft" "chord ctrl+enter" "wait 0.8" "key esc" "wait 0.5"
check "Escape saves nothing of an editor" not_stored SUMMARY:draft
vin "chord ctrl+z" "wait 0.8" "key enter" "wait 0.5"
settle
check "Undo brings back a dismissed editor, and Enter saves it" stored SUMMARY:draft

# ---------------------------------------------------------------- Ctrl+Enter that the app reads late
# Held still while the keys arrive, the app reads them all at once.
scenario
vin "chord ctrl+n" "wait 0.6" "text batched friday 2pm" "wait 0.6"
kill -STOP "$APP_PID"
vin "chord ctrl+enter" "wait 0.3"
kill -CONT "$APP_PID"
settle
BATCHED="Personal|batched|2027-03-12 14:00|2027-03-12 15:00"
check "Ctrl+Enter adds nothing, however late the app reads it" hasnt 2027-03-12 2027-03-13 "$BATCHED"
vin "key enter" "wait 0.5"
settle
check "and opens the editor, where Enter saves" has 2027-03-12 2027-03-13 "$BATCHED"

# ---------------------------------------------------------------- Escape with a list of the editor open
scenario
vin "chord ctrl+n" "wait 0.6" "text listed" "chord ctrl+enter" "wait 0.8"
click 470 373   # the Repeat dropdown
vin "key esc" "wait 0.5" "key enter" "wait 0.5"
settle
check "Escape closes an open list and leaves the editor" has 2027-03-10 2027-03-11 "Personal|listed|2027-03-10 10:00|2027-03-10 11:00"
vin "chord ctrl+n" "wait 0.6" "text twice" "chord ctrl+enter" "wait 0.8"
click 470 197   # the Calendar dropdown
vin "key esc" "wait 0.5" "key esc" "wait 0.5" "key enter" "wait 0.5"
settle
check "and the next Escape closes the editor" hasnt 2027-03-10 2027-03-11 "Personal|twice|2027-03-10 10:00|2027-03-10 11:00"

# ---------------------------------------------------------------- Enter in the editor's fields
vin "chord ctrl+n" "wait 0.6" "text placed" "chord ctrl+enter" "wait 0.8"
click 594 462   # Location
vin "text Room 4" "key enter" "wait 0.5"
settle
check "Enter in Location saves" stored "LOCATION:Room 4"
vin "chord ctrl+n" "wait 0.6" "text wrong" "chord ctrl+enter" "wait 0.8"
click 690 279   # the start time
vin "chord ctrl+a" "text zz" "key enter" "wait 0.5"
settle
check "Enter saves nothing while a time cannot be read" not_stored SUMMARY:wrong
vin "key esc" "wait 0.5"

# A click on an empty slot: Add waits for a title, and the keyboard is in its field.
click 996 534   # Friday, the quarter hour after 2 PM
sleep 0.6
vin "key enter" "wait 0.5" "key enter" "wait 0.5"
settle
UNTITLED="Personal||2027-03-12 14:00|2027-03-12 15:00"
check "Enter adds no event without a title" hasnt 2027-03-12 2027-03-13 "$UNTITLED"
vin "text named" "key enter" "wait 0.5"
settle
check "and one typed after that is added" has 2027-03-12 2027-03-13 "Personal|named|2027-03-12 14:00|2027-03-12 15:00"

vin "chord ctrl+n" "wait 0.6" "text nowhere" "chord ctrl+enter" "wait 0.8"
click 480 462   # the "Location" label
click 462 237   # All day, on
click 462 237   # and off: no field has the keyboard
vin "key enter" "wait 0.5"
settle
check "Enter presses Add when no field has the keyboard" stored SUMMARY:nowhere

# ---------------------------------------------------------------- a list lying over the All day switch
scenario
vin "chord ctrl+n" "wait 0.6" "text listed" "chord ctrl+enter" "wait 0.8"
click 470 197   # the Calendar dropdown
click 467 239   # Personal, over the All day switch
vin "key enter" "wait 0.5"
settle
# The stored event titled $1 starts at a time of day, not on a whole day.
timed() {
    cat "$RIG"/data/evolution/calendar/*/calendar.ics | tr -d '\r' \
        | awk -v want="SUMMARY:$1" '/^BEGIN:VEVENT/ { hit = 0; at = "" } /^DTSTART/ { at = $0 }
            $0 == want { hit = 1 } /^END:VEVENT/ && hit && at ~ /T100000$/ { found = 1 } END { exit !found }'
}
check "choosing a calendar leaves All day alone" timed listed

# ---------------------------------------------------------------- Enter and Escape in a question
STANDUP="Work|Standup|2027-03-08 09:00|2027-03-08 09:15"
scenario
click 500 265   # Monday's standup
vin "key delete" "wait 0.6" "key esc" "wait 0.6"
settle
check "Escape keeps a repeating event" has 2027-03-08 2027-03-09 "$STANDUP"
vin "key delete" "wait 0.8" "chord shift+tab" "wait 0.3" "key enter" "wait 0.6"
settle
check "the question opens with the keyboard on Delete, after Cancel" has 2027-03-08 2027-03-09 "$STANDUP"
vin "key delete" "wait 0.6" "key enter" "wait 0.6"
settle
check "Enter deletes this event alone" hasnt 2027-03-08 2027-03-09 "$STANDUP"
check "and the next day stays" has 2027-03-09 2027-03-10 "Work|Standup|2027-03-09 09:00|2027-03-09 09:15"

# ---------------------------------------------------------------- the accounts tool is missing
rm -f "$FAKES/gnome-online-accounts-gtk"
APP_ENV=PATH=$FAKES scenario
click 80 508   # Accounts… in the sidebar
vin "wait 0.3"
# What the dialog looks like.
dialog_looks() { shot "$WORK/dialog.png"; magick "$WORK/dialog.png" -crop 570x215+315+275 +repage rgba:- | md5sum; }
before=$(dialog_looks)
# Where the Close button is drawn.
close_looks() { shot "$WORK/dialog.png"; magick "$WORK/dialog.png" -crop 80x40+693+427 +repage rgba:- | md5sum; }
close_before=$(close_looks)
vin "key enter" "wait 0.4"
check "Close does not move when Copy says Copied" [ "$(close_looks)" = "$close_before" ]
check "the button says Copied at once" [ "$(dialog_looks)" != "$before" ]
sleep 2.5
check "and Copy again two seconds later" [ "$(dialog_looks)" = "$before" ]
copied() { [ "$(vdesk sh wl-paste -n 2> /dev/null)" = "sudo apt install gnome-online-accounts-gtk" ]; }
check "Enter copies the install command" copied
vin "key esc" "wait 0.6" "chord ctrl+n" "wait 0.6" "text after friday 4pm" "wait 0.4" "key enter" "wait 0.5"
settle
check "one Escape closes the accounts dialog" has 2027-03-12 2027-03-13 "Personal|after|2027-03-12 16:00|2027-03-12 17:00"

# ---------------------------------------------------------------- the toolbar at 600x500
vdesk stop > /dev/null 2>&1 || true
vd_start 600x500
vin_start 600 500
sleep 0.7
scenario
click 288 126   # New event, a plus on its own row under the month
vin "text small friday 2pm" "wait 0.4" "key enter" "wait 0.5"
settle
check "New event is reachable at 600x500" has 2027-03-12 2027-03-13 "Personal|small|2027-03-12 14:00|2027-03-12 15:00"

# ---------------------------------------------------------------- the week's day names at 600 wide
vdesk stop > /dev/null 2>&1 || true
vd_start 600x760
vin_start 600 760
sleep 0.7
scenario
vin "chord ctrl+2" "wait 1"
shot "$WORK/week.png"
# The width and height of today's circle: the only colored thing in the row of days.
circle() {
    magick "$WORK/week.png" -crop 280x34+320+190 +repage -depth 8 txt:- | python3 -I -c '
import re, sys
at = []
for line in sys.stdin:
    m = re.match(r"(\d+),(\d+): \((\d+),(\d+),(\d+)", line)
    if m:
        x, y, r, g, b = map(int, m.groups())
        if max(r, g, b) - min(r, g, b) > 60:
            at.append((x, y))
if not at:
    sys.exit("no circle")
xs, ys = [p[0] for p in at], [p[1] for p in at]
print(max(xs) - min(xs) + 1, max(ys) - min(ys) + 1)'
}
round_today() {
    local w h
    read -r w h <<< "$(circle)" || return 1
    gsay "today's circle is ${w}x${h:-0}"
    [ "${w:-0}" -ge 18 ] && [ "$((w - h))" -le 1 ] && [ "$((h - w))" -le 1 ]
}
check "today's circle is whole and round at 600 wide" round_today

# ---------------------------------------------------------------- a window that becomes narrow
# The window opens at its usual size and the desktop makes it 360 wide, which lays the grid out anew.
vdesk stop > /dev/null 2>&1
vd_start 360x740
vin_start 360 740
scenario
click 283 475   # Friday, below the middle of the grid
sleep 0.8
vin "text narrow" "wait 0.3" "key enter" "wait 0.5"
settle
in_the_morning() { local out; out=$(dump 2027-03-12 2027-03-13); grep -qE '^Personal\|narrow\|2027-03-12 1[01]:' <<< "$out" || { echo "$out" >&2; return 1; }; }
check "a narrow window still opens on the day's hours" in_the_morning

gsay "$PASS checks passed, $FAILED failed"
[ "$FAILED" = 0 ]
