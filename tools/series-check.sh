#!/bin/bash
# Saving a repeating event in the real window, in vdesk, against a private EDS and a CalDAV stand-in on 127.0.0.1
# that stops taking writes half way: "Not saved" and its Restore, moving a series to another calendar with a new
# repeat, guests on a changed day far from the days on show, a Restore after the event changed or was saved again,
# another device's change at the moment of a save, a changed day it resets, a server that leaves the notes out, and a
# move whose old copy goes late. Every check reads the result back from the server or the rig.
#
#   tools/series-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins`
#
# EDS_REPO names the shared code; by default the copy under vendor/. Coordinates are for a 1200x760 window.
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
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; tail -12 "$WORK/app.log" >&2; exit 1; fi
}
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1-${THEME:-dark}.png"; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.6"; }
within() { # SECONDS COMMAND...
    local i
    for i in $(seq $(($1 * 10))); do "${@:2}" && return 0; sleep 0.1; done
    return 1
}
logged() { grep -q -- "$1" "$WORK/app.log"; }
puts() { find "$DAV/puts" -name '*.ics' | wc -l; }
# The lines of the server's object with the UID $1 that an edit changes, sorted; nothing when it has none.
server() {
    local f
    f=$(grep -l "^UID:$1.\$" "$DAV"/*.ics) || return 0
    tr -d '\r' < "$f" | sed -z 's/\n //g' | sed -n '/^BEGIN:VEVENT/,/^END:VEVENT/p' | grep -E '^(SUMMARY|DTSTART|RRULE|EXDATE|RECURRENCE-ID)' | sort
}
server_all() { cat "$(grep -l "^UID:$1.\$" "$DAV"/*.ics)"; }
is() { [ "$(server "$1")" = "$2" ]; }

day() { # UID TITLE DATE START END MORE
    printf '%b' "BEGIN:VEVENT\r\nUID:$1\r\nDTSTAMP:20270301T080000Z\r\nSUMMARY:$2\r\nRECURRENCE-ID;$NY:$3T$4\r\n\
DTSTART;$NY:$3T150000\r\nDTEND;$NY:$3T160000\r\n${6:-}END:VEVENT\r\n"
}
series() { # UID TITLE START END RULE
    printf '%b' "BEGIN:VEVENT\r\nUID:$1\r\nDTSTAMP:20270301T080000Z\r\nSUMMARY:$2\r\nDTSTART;$NY:20270308T$3\r\n\
DTEND;$NY:20270308T$4\r\nRRULE:$5\r\nEND:VEVENT\r\n"
}
object() { printf '%b' "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\n"; cat; printf '%b' "END:VCALENDAR\r\n"; }
NY=TZID=America/New_York

rig_start
set_theme "${THEME:-dark}"
set_tasks false
DAV=$RIG/caldav
mkdir -p "$DAV"
# Every day at 1 PM; Wednesday and Friday were moved to 3 PM.
{ series gym Practice 130000 140000 "FREQ=DAILY;UNTIL=20270319T170000Z"; day gym Practice 20270310 130000; day gym Match 20270312 130000; } \
    | object > "$DAV/gym.ics"
# The week after, every day at 11 AM; Wednesday and Friday were moved to 3 PM.
{ series swim Swim 110000 120000 "FREQ=DAILY;UNTIL=20270319T150000Z" | sed 's/20270308/20270315/'
    day swim Swim 20270317 110000; day swim Race 20270319 110000; } | object > "$DAV/swim.ics"
# Mondays at 5 PM; one in June has a guest.
{ series talk Talk 170000 180000 "FREQ=WEEKLY"
    day talk Talk 20270607 170000 "" "ORGANIZER:mailto:$ME\r\nATTENDEE:mailto:$ME\r\nATTENDEE:mailto:lena@example.test\r\n"; } \
    | object > "$DAV/talk.ics"
"$EDS_REPO/tools/fake-caldav.py" "$DAV" &
GUI_PIDS+=("$!")
within 10 test -s "$DAV/port" || gdie "no server"
printf '[Data Source]\nDisplayName=Team\nEnabled=true\n\n[Calendar]\nBackendName=caldav\nColor=#9141ac\n\n[WebDAV Backend]\nResourcePath=/cal/\nCalendarAutoSchedule=true\nEmailAddress=%s\n\n[Authentication]\nHost=127.0.0.1\nPort=%s\nMethod=none\n\n[Security]\nMethod=none\n\n[Offline]\nStaySynchronized=true\n' \
    "$ME" "$(cat "$DAV/port")" > "$RIG/config/evolution/sources/rig-dav.source"
sleep 2
: > "$WORK/app.log"
app_start "$WORK/app.log"
wait_for "$WORK/app.log" "all events shown" 30 || gdie "no events"
sleep 1.5
vin "move 600 500" "wait 0.2" "move 610 505"
was=$(server gym)
GYM=${GYM:-499 505}
TALK=${TALK:-499 722}

# ---------------------------------------------------------------- the server stops half way
shotas series-grid
echo 1 > "$DAV/allow"
before=$(puts)
click $GYM
vin "chord ctrl+e" "wait 0.8" "key end" "text  2" "wait 0.3" "key enter" "wait 1"
shotas series-question
vin "key down" "wait 0.2" "key down" "wait 0.2" "key enter"
check "the save fails after its first write" within 25 logged "half written"
sleep 1
shotas not-saved
check "the server has half of it" [ "$(puts)" = $((before + 1)) ]
check "and not the old event" bash -c "! diff -q <(echo '$was') <(echo '$(server gym)') > /dev/null"
# Restore while the server is still away: the bar stays.
RESTORE=${RESTORE:-1135 125}
click $RESTORE
half_twice() { [ "$(grep -c "half written" "$WORK/app.log")" = 2 ]; }
check "a Restore that fails keeps the bar" within 25 half_twice
sleep 1
rm "$DAV/allow"
click $RESTORE
check "Restore puts the event back" within 15 is gym "$was"
sleep 1
shotas restored

# ---------------------------------------------------------------- to another calendar with a new repeat
click $GYM
vin "chord ctrl+e" "wait 0.8"
click 471 153 # the Calendar dropdown
shotas calendar-list
click ${PERSONAL:-467 195}
click 471 328 # the Repeat dropdown
shotas repeat-list
click ${WEEKLY:-467 478}
shotas move-editor
vin "chord ctrl+enter" "wait 0.2" "key enter" "wait 1.2"
shotas move-question
check "a series does not move before the answer" is gym "$was"
vin "key enter"
gone() { [ -z "$(server gym)" ]; }
check "the yes takes it off the server" within 20 gone
sleep 1.5
shotas move-saved
vin "chord ctrl+z"
check "and Undo brings back all of it" within 20 is gym "$was"
sleep 1.5
shotas move-undone

# ---------------------------------------------------------------- guests on a changed day far away
click $TALK
vin "chord ctrl+e" "wait 0.8" "key end" "text  2" "wait 0.3" "key enter" "wait 1.2"
vin "key down" "wait 0.2" "key down" "wait 0.4"
shotas far-guests
vin "key enter"
renamed() { server talk | grep -qx "SUMMARY:Talk 2"; }
check "the series is saved" within 15 renamed
sleep 1.5
shotas far-guests-saved
now=$(server talk)
vin "chord ctrl+z" "wait 3"
check "with no Undo, since the guest was told" is talk "$now"

# ---------------------------------------------------------------- Restore after something else happened
rename_all() { # X,Y TEXT  adds it to the title of the event there, for all events
    click ${1/,/ }
    vin "chord ctrl+e" "wait 0.8" "key end" "text $2" "wait 0.3" "key enter" "wait 1"
    vin "key down" "wait 0.2" "key down" "wait 0.2" "key enter"
}
halves=$(grep -c "half written" "$WORK/app.log")
fail_half() { # NAME X,Y
    echo 1 > "$DAV/allow"
    rename_all "$2" " 3"
    halves=$((halves + 1))
    new_half() { [ "$(grep -c "half written" "$WORK/app.log")" = "$halves" ]; }
    check "$1" within 25 new_half
    rm "$DAV/allow"
    sleep 1
}
check "the event is as it was" is gym "$was"
fail_half "a save fails half way again" "${GYM/ /,}"
sed -i 's/^SUMMARY:Match/SUMMARY:Phone 555-0100/' "$(grep -l "^UID:gym.\$" "$DAV"/*.ics)"
now=$(server gym)
click $RESTORE
check "Restore finds the event changed since" within 20 logged "failed: changed"
sleep 1.5
shotas restore-changed
check "and leaves it" is gym "$now"
vin "key esc"
click $RESTORE # Close, on the line that says so
sleep 1

vin "key pagedown" "wait 1.5"
shotas next-week
SWIM=${SWIM:-499,391}
fail_half "one more save fails half way" "$SWIM"
shotas not-saved-again
done_before=$(grep -c "write .* done" "$WORK/app.log")
rename_all "${SWIM_UNDER_BAR:-499,435}" " 4"
saved() { [ "$(grep -c "write .* done" "$WORK/app.log")" -gt "$done_before" ]; }
check "the next save works" within 20 saved
tidy() { ! server_all swim | grep -q RDATE && [ "$(server_all swim | grep -c '^SUMMARY')" = 3 ]; }
check "and nothing of the half one is left" tidy
sleep 1.5
shotas saved-again
now=$(server swim)
# Without the bar this is the 19th's heading, which opens the day.
click $RESTORE
sleep 3
check "and there is nothing left to restore" is swim "$now"

# ---------------------------------------------------------------- another device at the same moment
# The server's reads are 2 s behind, so its change shows after the save was answered.
later() { # X Y  drags the event there three quarters of an hour down, for all events
    vin "move $1 $2" "wait 0.2" "down" "wait 0.1" "move $1 $(($2 + 20))" "wait 0.1" "move $1 $(($2 + 56))" "wait 0.2" "up" "wait 1"
    vin "key down" "wait 0.2" "key down" "wait 0.2" "key enter"
}
vin "chord ctrl+2" "wait 1"
SWIM_X=499 SWIM_Y=428 # with no bar above the days
puts_before=$(puts)
done_before=$(grep -c "write .* done" "$WORK/app.log")
later "$SWIM_X" "$SWIM_Y"
check "a series moves" within 10 saved
sleep 1
writes=$(($(puts) - puts_before))
echo 2 > "$DAV/lag"
echo "$writes|$NY:20270319T173000=>$NY:20270319T180000" > "$DAV/after"
done_before=$(grep -c "write .* done" "$WORK/app.log")
later "$SWIM_X" $((SWIM_Y + 56))
check "the save is answered while the server's reads are behind" within 5 saved
sleep 0.5
shotas behind
check "then the other device's change is found" within 15 logged "failed: changed-there"
sleep 1.5
shotas changed-there
both() { server_all swim | grep -q "DTEND.*T180000" && server swim | grep -q "DTSTART.*20270315T123000"; }
check "and both changes stay" both
rm "$DAV/lag"
vin "key esc"
click $RESTORE # Close
sleep 1

# Another device puts a changed day back to the series right after the save.
titled() { server_all swim | grep -c '^SUMMARY'; }
echo "$writes|SUMMARY:Race=>reset" > "$DAV/after"
done_before=$(grep -c "write .* done" "$WORK/app.log")
later "$SWIM_X" $((SWIM_Y + 84))
check "a save with a day reset on another device is answered" within 5 saved
check "then the day is found missing" within 15 logged "changed days are missing"
sleep 1
shotas day-missing
check "it stays away" [ "$(titled)" = 2 ]
puts_before=$(puts)
click ${BAR_RESTORE:-738 725}
back() { [ "$(titled)" = 3 ] && server_all swim | grep -q '^SUMMARY:Race'; }
check "until Restore adds it" within 15 back
check "with one write" [ "$(puts)" = $((puts_before + 1)) ]
sleep 1
shotas day-added

# ---------------------------------------------------------------- the server leaves the notes out
echo DESCRIPTION > "$DAV/drop"
click ${SWIM_LATE:-525 562}
vin "chord ctrl+e" "wait 0.8" "key end" "text  5" "wait 0.2"
click ${NOTES:-560 625}
vin "text Bring a towel" "wait 0.4"
shotas notes-editor
vin "chord ctrl+enter" "wait 1"
vin "key down" "wait 0.2" "key down" "wait 0.2" "key enter"
check "a save without the notes is found" within 20 logged "failed: partly-kept: notes"
sleep 1
shotas partly-kept
titled_five() { server swim | grep -qx "SUMMARY:Swim 4 5"; }
check "and the title it did keep stays" titled_five
rm "$DAV/drop"
vin "key esc" "wait 0.3" "chord ctrl+z"
titled_four() { server swim | grep -qx "SUMMARY:Swim 4"; }
check "until Undo takes the save back" within 15 titled_four
sleep 1.5
shotas partly-kept-undone

# A server that answers without an ETag does not say whether what it has is this save or a later one.
touch "$DAV/noetag"
vin "chord ctrl+n" "wait 0.6" "text solo march 18 at 3pm #team" "wait 0.6" "key enter" "wait 2"
solo() { grep -l "^SUMMARY:$1.\$" "$DAV"/*.ics > /dev/null; }
check "an event is added there" within 10 solo solo
sleep 9 # its own Undo is over
echo DESCRIPTION > "$DAV/drop"
click ${SOLO:-870 660}
vin "chord ctrl+e" "wait 0.8" "key end" "text  two" "wait 0.2"
click ${SOLO_NOTES:-640 550}
vin "text Bring a towel" "wait 0.4"
vin "chord ctrl+enter" "wait 1"
check "a single event without its notes is saved" within 10 solo "solo two"
sleep 2
rm "$DAV/drop"
shotas partly-kept-single
vin "chord ctrl+z" "wait 4"
check "and there is no Undo that could take away someone else's change" solo "solo two"
click ${CLOSE_LINE:-1130 127}
rm "$DAV/noetag"
sleep 1

# ---------------------------------------------------------------- the old copy goes late
echo 28 > "$DAV/delaydelete"
vin "chord ctrl+2" "wait 1" "key pageup" "wait 1.5"
click ${GYM_AFTER_DAY:-499 540}
vin "chord ctrl+e" "wait 0.8"
click 471 153
click ${PERSONAL:-467 195}
vin "chord ctrl+enter" "wait 0.2" "key enter" "wait 1.2"
check "a move whose removal is not answered says so" within 40 logged "copy-left"
sleep 1.5
shotas copy-left
check "and the old copy goes later" within 20 gone

gsay "$PASS checks passed"
