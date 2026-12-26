#!/bin/bash
# The window's start against a server that answers slowly, on a private EDS in vdesk: a first start with nothing kept,
# the next one, which draws what the first kept, everything read, and the panel applet drawing the same copy. Times
# are printed.
#
#   tools/start-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins`
#
# DELAY (seconds, default 2) holds back every answer of the server. Coordinates are for a 1200x900 window.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
export VDESK_NAME=${VDESK_NAME:-calendar-start}
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
DELAY=${DELAY:-2}
FAKE=$GUI_REPO/vendor/cosmic-ext-eds/tools/fake-caldav.py
gui_init

PASS=0
check() { # NAME COMMAND...
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; tail -20 "$LOG" >&2; exit 1; fi
}
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1.png"; }
now_ms() { local t=${EPOCHREALTIME/[.,]/}; echo $((t / 1000)); }
logged() { grep -q -- "$1" "$LOG"; }
not_logged() { ! logged "$1"; }
took() { sed -n "s/.*$1 after \([0-9]*\) ms.*/\1/p" "$LOG" | head -1; }
within() { [ -n "$1" ] && [ "$1" -le "$2" ]; }
mode_is() { [ "$(stat -c %a "$1")" = "$2" ]; }

# server NAME SECTION [OPTION...]: a slow CalDAV server with what is in $WORK/NAME, and the rig's source for it.
server() {
    local name=$1 section=$2; shift 2
    python3 -I "$FAKE" --delay "$DELAY" "$@" "$WORK/$name" > "$WORK/$name.log" 2>&1 &
    GUI_PIDS+=("$!")
    for _ in $(seq 100); do [ -s "$WORK/$name/port" ] && break; sleep 0.05; done
    printf '[Data Source]\nDisplayName=%s\nEnabled=true\n\n[%s]\nBackendName=caldav\nColor=#9141ac\n\n[WebDAV Backend]\nResourcePath=/cal/\n\n[Authentication]\nHost=127.0.0.1\nPort=%s\nMethod=none\n\n[Security]\nMethod=none\n\n[Offline]\nStaySynchronized=true\n' \
        "$name" "$section" "$(cat "$WORK/$name/port")" > "$RIG/config/evolution/sources/$name.source"
}

servers() {
    rm -rf "${WORK:?}/far" "${WORK:?}/chores-far"
    mkdir -p "$WORK/far" "$WORK/chores-far"
    printf 'BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\nBEGIN:VEVENT\r\nUID:offsite\r\nDTSTAMP:20270301T080000Z\r\nSUMMARY:Server offsite\r\nDTSTART:20270311T180000Z\r\nDTEND:20270311T200000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n' \
        > "$WORK/far/offsite.ics"
    local i
    for i in $(seq 40); do
        printf 'BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\nBEGIN:VTODO\r\nUID:t%s\r\nDTSTAMP:20270301T080000Z\r\nSUMMARY:Server task %s\r\nDUE;VALUE=DATE:202703%02d\r\nSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\nEND:VCALENDAR\r\n' \
            "$i" "$i" $((8 + i % 20)) > "$WORK/chores-far/t$i.ics"
    done
    server far Calendar
    server chores-far "Task List" --tasks
    sleep 4 # the registry lists them
}

# start LOG: launches the app and waits for its window. Sets WINDOW_MS, from launch to the window.
start() {
    LOG=$1
    : > "$LOG"
    local mapped=$WORK/mapped t0
    rm -f "$mapped"
    ( SWAYSOCK=$SWAY timeout 30 swaymsg -t subscribe '["window"]' > /dev/null && now_ms > "$mapped" ) &
    sleep 0.3
    t0=$(now_ms)
    app_start "$LOG"
    for _ in $(seq 1500); do [ -s "$mapped" ] && break; sleep 0.02; done
    [ -s "$mapped" ] || gdie "no window"
    WINDOW_MS=$(($(cat "$mapped") - t0))
}
stop_app() { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
click() { vin "move $1 $2" "wait 0.2" "down" "wait 0.1" "up" "wait 0.6"; }

vd_start 1200x900
vin_start 1200 900
SWAY=$(sed -n 's/^SWAYSOCK=//p' "$XDG_RUNTIME_DIR/vdesk-$VDESK_NAME/env")
for theme in dark light; do
    rig_start
    set_theme "$theme"
    servers

    start "$WORK/first-$theme.log"
    gsay "first start ($theme): window up after $WINDOW_MS ms"
    sleep 0.7
    shotas "start-1-first-$theme"
    check "a first start has no copy to draw ($theme)" not_logged "copy shown"
    check "the server has not answered yet ($theme)" not_logged "all events shown"
    check "everything is read ($theme)" wait_for "$LOG" "all events shown" 60
    check "a copy is written ($theme)" wait_for "$LOG" "copy saved" 30
    gsay "first start ($theme): first events after $(took 'first events shown') ms, all after $(took 'all events shown') ms"
    cache=$RIG/cache/io.github.prestonbrown.cosmic_ext_calendar
    check "the copy's folder is the user's alone ($theme)" mode_is "$cache" 700
    check "the copy is the user's alone ($theme)" mode_is "$cache/shown.json" 600
    sleep 1
    shotas "start-3-loaded-$theme"
    stop_app

    "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" eds-stop
    start "$WORK/second-$theme.log"
    sleep 0.2 # the first frame is on screen
    shotas "start-2-second-at-once-$theme"
    gsay "second start ($theme): window up after $WINDOW_MS ms, copy drawn $(took 'copy shown') ms after the app began"
    check "the next start draws the copy within 300 ms ($theme)" within "$(took 'copy shown')" 300
    check "the server had not answered when it was drawn ($theme)" not_logged "all events shown"
    sleep 0.7
    shotas "start-2-second-loading-$theme"
    # The server calendar's event, still the copy: its card offers no changes.
    click "${OFFSITE_X:-870}" "${OFFSITE_Y:-600}"
    shotas "start-2-second-card-$theme"
    check "the card was opened before the answer ($theme)" not_logged "all events shown"
    check "everything is read again ($theme)" wait_for "$LOG" "all events shown" 60
    sleep 1
    shotas "start-3-card-fresh-$theme"
    check "the window stays up ($theme)" app_alive
    stop_app

    # The panel applet draws the window's copy too, and leaves the file alone.
    "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" eds-stop
    kept=$(sha256sum "$cache/shown.json"; stat -c %y "$cache/shown.json")
    LOG=$WORK/applet-$theme.log
    BIN=$GUI_REPO/target/release/cosmic-ext-calendar-applet APP_ARGS=--window app_start "$LOG"
    check "the applet draws the window's copy ($theme)" wait_for "$LOG" "copy shown" 10
    sleep 0.3
    check "before any calendar has answered it ($theme)" not_logged "agenda shown"
    shotas "start-4-applet-at-once-$theme"
    check "the applet reads every calendar ($theme)" wait_for "$LOG" "agenda shown" 60
    sleep 1
    shotas "start-4-applet-loaded-$theme"
    check "the applet writes no copy ($theme)" test "$(sha256sum "$cache/shown.json"; stat -c %y "$cache/shown.json")" = "$kept"
    stop_app
done
gsay "$PASS checks passed"
