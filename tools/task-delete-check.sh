#!/bin/bash
# Deletes tasks in the real window (right-click menu, card, Delete key, Edit menu), takes it back, and reads
# every result from the files of a private EDS.
#
#   tools/task-delete-check.sh [SHOTDIR]   build first as for click-check.sh
#
# Coordinates are for a 1200x760 window in Week view on Wednesday 10 March 2027.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
export VDESK_NAME=${VDESK_NAME:-calendar-delete}
gui_init
vd_start 1200x760
vin_start 1200 760

PASS=0
check() { # NAME COMMAND...
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else
        gsay "FAIL $name"; grep -v "sources\|watching" "$WORK/app.log" | tail -12 >&2
        [ -z "$SHOTS" ] || shot "$SHOTS/failed.png"
        exit 1
    fi
}
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1-${THEME:-dark}.png"; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.6"; }
right_click() { vin "move $1 $2" "wait 0.25" "rightclick" "wait 0.6"; }
file() { cat "$RIG/data/evolution/tasks/rig-chores/tasks.ics"; }
# task UID: the task as the list's file holds it, its lines in order, without the stamps of the write.
task() {
    file | tr -d '\r' | awk -v uid="UID:$1" '/^BEGIN:VTODO$/ {t = ""; hit = 0} {t = t $0 "\n"} $0 == uid {hit = 1}
        /^END:VTODO$/ && hit {printf "%s", t}' | grep -vE '^(DTSTAMP|CREATED|LAST-MODIFIED)[:;]' | sort
}
there() { [ -n "$(task "$1")" ]; }
gone() { ! there "$1"; }
same() { [ "$(task "$1")" = "$2" ]; }
# A repeat kept on this computer, as for a list that stores none: with no task for it, it shows as its next date.
series_kept() { grep -q '^task=followed-series:plants$' "$EXTRAS"; }
series_gone() { ! series_kept; }

rig_start
set_theme "${THEME:-dark}"
set_tasks true
# No EDS has read the file yet. The trip gets a date, an alert and a rule, so that there is much to bring back.
sed -i 's/^SUMMARY:Plan the trip\r$/&\nDUE;VALUE=DATE:20270311\r\nRRULE:FREQ=YEARLY\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER;RELATED=END:-PT1H\r\nEND:VALARM\r/' \
    "$RIG/data/evolution/tasks/rig-chores/tasks.ics"
EXTRAS=$RIG/data/io.github.prestonbrown.cosmic_ext_listastic/eds-extras.txt
mkdir -p "$(dirname "$EXTRAS")"
printf 'task=followed-series:plants\ndue=20270312T000000\nrepeat=FREQ=WEEKLY\nsection=Water the plants\nparent=rig-chores\n\n' > "$EXTRAS"
: > "$WORK/app.log"
app_start "$WORK/app.log"
wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
sleep 2
vin "move 600 500"

DISHES=(745 188)   # "Do the dishes", carried into today's all-day row
TRIP=(868 164)     # "Plan the trip", Thursday
PLANTS=(992 164)   # "Water the plants", Friday

# The first change makes EDS write the file its own way.
click 696 188
sleep 1.5
vin "chord ctrl+z" "wait 2"
dishes=$(task dishes) trip=$(task trip) flights=$(task flights) bill=$(task bill)

right_click "${DISHES[@]}"
shotas menu
click $((DISHES[0] + 10)) 218   # Delete
sleep 1.5
shotas deleted
check "the right-click menu deletes the task" gone dishes
check "and nothing else" same trip "$trip"
vin "chord ctrl+z" "wait 2"
check "ctrl+z brings it back with all it said" same dishes "$dishes"
shotas undone

click "${TRIP[@]}"
shotas card
vin "key delete" "wait 2"
check "the Delete key deletes the task whose card is open" gone trip
check "and its subtask" gone flights
check "and leaves the others" same bill "$bill"
vin "chord ctrl+z" "wait 2.5"
check "Undo brings back the date, rule, alert and unknown properties" same trip "$trip"
check "and the subtask under it" same flights "$flights"

right_click "${PLANTS[@]}"
shotas series-menu
click $((PLANTS[0] + 10)) 194   # Delete
sleep 1
check "deleting a date of a kept repeat ends the repeat" series_gone
vin "chord ctrl+z" "wait 1.5"
check "and Undo brings it back" series_kept

click "${DISHES[@]}"
click 400 600   # outside the card, which closes it
shotas focused
click 130 23   # Edit
shotas edit-menu
click 150 108  # Delete
sleep 1.5
check "Edit, Delete deletes the task last opened" gone dishes
sleep 8
vin "chord ctrl+z" "wait 2"
check "after the undo time it stays deleted" gone dishes

gsay "$PASS checks passed"
