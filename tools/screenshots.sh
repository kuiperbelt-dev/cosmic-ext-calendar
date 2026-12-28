#!/bin/bash
# Screenshots of the views in vdesk against a private EDS, dark and light.
#
#   tools/screenshots.sh OUTDIR     writes OUTDIR/<scene>-<theme>.png; needs a release build
#
# The clock is frozen on 2027-03-10 09:41 New York time, the day of the rig's fixture. Only made-up events.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
OUT=${1:?usage: screenshots.sh OUTDIR}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
rig_start
# A task to do, a finished one and a repeating one, beside the fixture's overdue ones.
awk '/^END:VCALENDAR/ {
    ORS = "\r\n"
    head = "DTSTAMP:20270301T080000Z"
    print "BEGIN:VTODO"; print "UID:paper"; print head; print "SUMMARY:Order printer paper"
    print "DUE;VALUE=DATE:20270311"; print "STATUS:NEEDS-ACTION"; print "END:VTODO"
    print "BEGIN:VTODO"; print "UID:ferry"; print head; print "SUMMARY:Book the ferry"
    print "DUE;VALUE=DATE:20270310"; print "STATUS:COMPLETED"; print "COMPLETED:20270309T120000Z"; print "END:VTODO"
    print "BEGIN:VTODO"; print "UID:plants"; print head; print "SUMMARY:Water the plants"
    print "DUE;VALUE=DATE:20270312"; print "RRULE:FREQ=DAILY"; print "STATUS:NEEDS-ACTION"; print "END:VTODO"
    ORS = "\n"
} { print }' "$RIG/data/evolution/tasks/rig-errands/tasks.ics" > "$WORK/errands.ics"
cp "$WORK/errands.ics" "$RIG/data/evolution/tasks/rig-errands/tasks.ics"
vd_start 1200x760

chord() { vdesk sh wtype -M "$1" -k "$2" -m "$1" > /dev/null; sleep 0.5; }

for theme in dark light; do
    set_theme "$theme"
    for scene in week popover day month settings; do
        extra=()
        [ "$scene" = popover ] && extra=(CALENDAR_SELECT="Quarterly design review")
        app_start "$WORK/app.log" "${extra[@]}"
        wait_for "$WORK/app.log" "first events shown" 30 || { cat "$WORK/app.log" >&2; gdie "no events at $scene $theme"; }
        sleep 1.5
        case $scene in
            week | popover) chord ctrl 2 ;;
            day) chord ctrl 1 ;;
            month) chord ctrl 3 ;;
            settings) chord ctrl comma ;;
        esac
        sleep 0.8
        shot "$OUT/$scene-$theme.png"
        kill "$APP_PID" 2> /dev/null; wait "$APP_PID" 2> /dev/null || true
        sleep 0.3
    done
done
gsay "screenshots in $OUT"
