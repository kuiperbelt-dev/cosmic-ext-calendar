#!/bin/bash
# Deadlines of Google tasks and "Open in Google Tasks", against a private EDS, a fake Online Accounts and a fake Tasks
# API (fake-google.py), in vdesk. The task list is a local one that the app takes for Google's (CALENDAR_DATE_ONLY).
#
#   tools/google-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins` and python3-gi
#
# Coordinates are for a 1200x760 window. THEMES (default "dark light"). HOLD=1 leaves the first window up.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
export VDESK_NAME=${VDESK_NAME:-calendar-google}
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
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; return; fi
    gsay "FAIL $name"
    tail -n 15 "$WORK/app.log" >&2
    tail -n 3 "$WORK/fake.log" >&2
    [ ! -f "$G/requests" ] || cat "$G/requests" >&2
    shotas failed
    exit 1
}
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/google-$theme-$1.png"; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.8"; }
until_ok() { local i; for i in $(seq 80); do "$@" && return 0; sleep 0.1; done; return 1; }
asked() { [ "$(grep -c ' token$' "$G/requests" 2> /dev/null || true)" = "$1" ]; }
opened() { [ "$(tail -1 "$WORK/fake.log")" = "xdg-open $1" ]; }
logged_n() { [ "$(grep -c -- "$1" "$WORK/app.log")" -ge "$2" ]; }
kept() { [ -f "$CACHE" ]; }
not_kept() { [ ! -f "$CACHE" ]; }
deadline_kept() { grep -q 2027-03-12 "$CACHE"; }
private() { [ "$(stat -c %a "$CACHE")" = 600 ] && ! grep -q "Tax\|Passport" "$CACHE"; }
# No token is anywhere but in the fake's own list.
no_token_left() {
    local t
    [ -s "$G/tokens" ] || return 1
    while IFS= read -r t; do
        ! grep -rqF -- "$t" "$RIG/config" "$RIG/data" "$RIG/cache" "$RIG/state" "$WORK/app.log" "$WORK/fake.log" "$G/requests" || return 1
    done < "$G/tokens"
}
restart() { # keeps the rig
    kill "$APP_PID" 2> /dev/null || true
    wait "$APP_PID" 2> /dev/null || true
    launch
}
launch() {
    : > "$WORK/app.log"
    app_start "$WORK/app.log" CALENDAR_DATE_ONLY=rig-google CALENDAR_GOOGLE_TASKS="http://127.0.0.1:$(cat "$G/port")"
    check "the window reads its events ($theme)" wait_for "$WORK/app.log" "all events shown" 30
    sleep 1.5
    vin "move 600 500" "wait 0.2" "move 610 505"
}

todo() { printf 'BEGIN:VTODO\r\nUID:%s\r\nDTSTAMP:20270301T080000Z\r\nSUMMARY:%s\r\n%sSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\n' "$@"; }

scenario() {
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start --account
    set_theme "$theme"
    G=$WORK/google-$theme
    CACHE=$RIG/cache/io.github.prestonbrown.cosmic_ext_calendar/google-tasks.json
    mkdir -p "$G" "$RIG/data/evolution/tasks/rig-google"
    : > "$WORK/fake.log"
    {
        printf 'BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\n'
        todo tax "Tax papers" $'DUE;VALUE=DATE:20270311\r\n'
        todo passport "Passport photos" ""
        todo library "Library books" ""
        printf 'END:VCALENDAR\r\n'
    } > "$RIG/data/evolution/tasks/rig-google/tasks.ics"
    cat > "$G/tasks.json" <<'EOF'
{"items": [
 {"id": "tax", "deadline": {"date": {"year": 2027, "month": 3, "day": 12}}, "webViewLink": "https://tasks.google.com/task/tax?sa=6"},
 {"id": "passport", "deadline": {"date": {"year": 2027, "month": 3, "day": 12}}, "webViewLink": "https://tasks.google.com/task/passport?sa=6"},
 {"id": "library", "deadline": {"date": {"year": 2027, "month": 3, "day": 9}}, "webViewLink": "https://example.test/library"}]}
EOF
    # This Online Accounts takes the place of the rig's, which gives no tokens.
    kill "$(cat "$RIG/pids/fake-goa")"
    sleep 0.3
    setsid "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" exec python3 -I -W ignore "$HERE/fake-google.py" "$G" > "$G/log" 2>&1 < /dev/null &
    echo $! > "$RIG/pids/fake-goa"
    GUI_PIDS+=("$!")
    until_ok test -f "$G/port" || { cat "$G/log" >&2; gdie "the fake Google did not start"; }
    printf '%s\n' '[Data Source]' 'DisplayName=My Tasks' 'Enabled=true' 'Parent=rig-acct' '' '[Task List]' 'BackendName=local' \
        'Color=#3584e4' '' '[Resource]' 'Identity=gtasks::chores' > "$RIG/config/evolution/sources/rig-google.source"
    sleep 3   # the registry lists it
    launch
}

for theme in ${THEMES:-dark light}; do
    scenario
    [ -z "${HOLD:-}" ] || { echo "work=$WORK rig=$RIG g=$G"; sleep 3600; }
    sleep 2
    check "nothing is asked of Google before it is switched on ($theme)" test ! -f "$G/requests"
    check "and no token was asked for ($theme)" test ! -f "$G/tokens"
    click ${TAX_X:-862} ${TAX_Y:-164}   # Tax papers on Thursday the 11th
    shotas 1-card-off
    click ${TAX_GOOGLE_X:-912} ${TAX_GOOGLE_Y:-347}
    check "Open in Google Tasks opens Google Tasks while nothing is known ($theme)" until_ok opened https://tasks.google.com/

    vin "chord ctrl+comma" "wait 1.2"
    shotas 2-settings
    click ${SWITCH_X:-1112} ${SWITCH_Y:-398}
    check "switching it on asks for the one list, with a token ($theme)" until_ok asked 1
    check "the answer is kept ($theme)" until_ok deadline_kept
    check "for this user alone and without titles ($theme)" private
    shotas 3-settings-on
    vin "key esc" "wait 0.8"
    shotas 4-week
    click ${FLAG_X:-1000} ${FLAG_Y:-164}   # Passport photos, on Friday the 12th for its deadline
    shotas 5-card-deadline
    click ${FLAG_GOOGLE_X:-974} ${FLAG_GOOGLE_Y:-347}
    check "Open in Google Tasks opens the task ($theme)" until_ok opened "https://tasks.google.com/task/passport?sa=6"
    vin "chord ctrl+3" "wait 1.0"
    shotas 6-month
    vin "chord ctrl+2" "wait 0.8"

    restart
    sleep 2
    shotas 7-restarted
    check "a start within the hour asks nothing ($theme)" asked 1
    # The answer is made two hours old, and Google fails.
    sed -i "s/\"asked\":[0-9]*/\"asked\":$(($(date +%s) - 7200))/" "$CACHE"
    echo 503 > "$G/status"
    restart
    check "after an hour it is asked again ($theme)" until_ok asked 2
    check "a failure is noticed ($theme)" until_ok logged_n "google: status 503" 1
    sleep 1
    check "and what was known stays ($theme)" deadline_kept
    shotas 8-failed
    check "the window stays up ($theme)" app_alive
    check "no token is in a file, a log or an address ($theme)" no_token_left

    vin "chord ctrl+comma" "wait 1.2"
    click ${SWITCH_X:-1112} ${SWITCH_Y:-398}
    check "switched off, nothing is kept ($theme)" until_ok not_kept
    vin "key esc" "wait 0.5"
    shotas 9-off
    check "and nothing more was asked ($theme)" asked 2
done
gsay "$PASS checks passed"
