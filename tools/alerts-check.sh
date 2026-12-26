#!/bin/bash
# The alert service and `--show-event`, in the real window against a private EDS, in vdesk. The service is
# a stand-in on the rig's private bus; the real one is never started.
#
#   tools/alerts-check.sh [SHOTDIR]    needs `cargo build --release --workspace --bins && cargo build --release -p eds-calendar --examples`
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
vd_start 1200x760
vin_start 1200 760
SERVICE=io.github.prestonbrown.cosmic_ext_alerts

PASS=0
check() { # NAME COMMAND...
    local name=$1; shift
    if "$@"; then PASS=$((PASS + 1)); gsay "ok   $name"; else gsay "FAIL $name"; grep -v eds-calendar "$WORK/app.log" | tail -12 >&2; cat "$WORK/second.log" >&2 2> /dev/null || true; exit 1; fi
}
logged() { grep -q -- "$1" "$WORK/app.log"; }
shotas() { [ -z "$SHOTS" ] || shot "$SHOTS/$1-${THEME:-dark}.png"; }
click() { vin "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait 0.5"; }
# fresh [VAR=value...]: stops the app and starts a new rig; `launch` starts the app in it.
fresh() {
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start
    set_theme "${THEME:-dark}"
    # The panel applet and the first-run screen are not under test.
    : > "$WORK/app.log"
}
launch() {
    app_start "$WORK/app.log" "$@"
    wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
    sleep 1.5
}
install_service() {
    mkdir -p "$RIG/services"
    printf '[D-BUS Service]\nName=%s\nExec=/usr/bin/python3 -I %s %s %s\n' \
        "$SERVICE" "$HERE/fake-alerts.py" "$SERVICE" "$WORK/alerts-started" > "$RIG/services/$SERVICE.service"
    sleep 0.5 # the bus reads new service files
}
setting() { cat "$RIG/config/cosmic/$SERVICE/v1/alerter"; }
is_setting() { [ "$(setting)" = "$1" ]; }

# A stand-in for Evolution's notifier: it takes the notifier's name on the rig's bus.
notifier() {
    printf '#!/bin/bash\nDBUS_SESSION_BUS_ADDRESS=unix:path=%s/run/bus exec /usr/bin/python3 -I %s %s %s\n' \
        "$RIG" "$HERE/fake-alerts.py" org.gnome.Evolution-alarm-notify "$WORK/notifier-started" > "$WORK/notifier"
    chmod +x "$WORK/notifier"
}
choose() { # the row of the open dropdown
    click ${DROPDOWN:-1060 283}
    click $1
}
COSMIC_ROW=${COSMIC_ROW:-"1060 325"}
EVOLUTION_ROW=${EVOLUTION_ROW:-"1060 361"}

# ---------------------------------------------------------------- COSMIC without asking
fresh
install_service
rm -f "$WORK/alerts-started" "$WORK/notifier-started"
launch XDG_CURRENT_DESKTOP=COSMIC CALENDAR_EVOLUTION_NOTIFY="$WORK/no-such-program"
check "the alert service is started" wait_for "$WORK/app.log" "alert service: Running" 10
check "by the bus" test -f "$WORK/alerts-started"
shotas alerts-no-question
vin "chord ctrl+comma" "wait 0.8"
shotas alerts-settings
choose "$EVOLUTION_ROW"
sleep 1
check "a notifier that does not start is said so" logged "did not start"
check "and COSMIC stays chosen" is_setting Cosmic
shotas alerts-not-started

# ---------------------------------------------------------------- choosing Evolution starts it
fresh
install_service
notifier
rm -f "$WORK/notifier-started"
launch XDG_CURRENT_DESKTOP=COSMIC CALENDAR_EVOLUTION_NOTIFY="$WORK/notifier"
wait_for "$WORK/app.log" "alert service: Running" 10
vin "chord ctrl+comma" "wait 0.8"
choose "$EVOLUTION_ROW"
check "choosing Evolution starts its notifier" wait_for "$WORK/notifier-started" "" 10
check "and saves the choice" is_setting Evolution
sleep 1
shotas alerts-evolution
choose "$COSMIC_ROW"
sleep 1
check "COSMIC can be chosen again" is_setting Cosmic

# ---------------------------------------------------------------- closing while Evolution is being started
fresh
install_service
printf '#!/bin/bash\nexec sleep 40\n' > "$WORK/notifier"
chmod +x "$WORK/notifier"
launch XDG_CURRENT_DESKTOP=COSMIC CALENDAR_EVOLUTION_NOTIFY="$WORK/notifier"
wait_for "$WORK/app.log" "alert service: Running" 10
vin "chord ctrl+comma" "wait 0.8"
choose "$EVOLUTION_ROW"
check "Evolution is being started" is_setting Evolution
vin "chord ctrl+q" "wait 1"
check "the app waits for the choice to be settled" app_alive
check "and then ends" timeout 20 bash -c "while kill -0 $APP_PID 2> /dev/null; do sleep 0.2; done"
check "with COSMIC chosen again" is_setting Cosmic

# ---------------------------------------------------------------- Evolution chosen before, not running
fresh
install_service
notifier
rm -f "$WORK/notifier-started"
mkdir -p "$RIG/config/cosmic/$SERVICE/v1"
echo -n Evolution > "$RIG/config/cosmic/$SERVICE/v1/alerter"
launch XDG_CURRENT_DESKTOP=COSMIC CALENDAR_EVOLUTION_NOTIFY="$WORK/notifier"
sleep 1
check "a saved choice is left alone" is_setting Evolution
check "and nothing is started by itself" test ! -e "$WORK/notifier-started"
shotas alerts-off
vin "chord ctrl+comma" "wait 0.8"
shotas alerts-off-settings
click ${START:-799 361}
check "Start them starts the notifier" wait_for "$WORK/notifier-started" "" 10
sleep 1.5
shotas alerts-started

# The line above the week starts them too, and goes away.
fresh
install_service
notifier
rm -f "$WORK/notifier-started"
mkdir -p "$RIG/config/cosmic/$SERVICE/v1"
echo -n Evolution > "$RIG/config/cosmic/$SERVICE/v1/alerter"
launch XDG_CURRENT_DESKTOP=COSMIC CALENDAR_EVOLUTION_NOTIFY="$WORK/notifier"
sleep 1
click ${LINE_START:-1048 127}
check "Start on the line starts the notifier" wait_for "$WORK/notifier-started" "" 10
sleep 1.5
shotas alerts-line-started

# ---------------------------------------------------------------- another app chooses Evolution while this one is open
fresh
install_service
launch XDG_CURRENT_DESKTOP=COSMIC CALENDAR_EVOLUTION_NOTIFY="$WORK/no-such-program"
wait_for "$WORK/app.log" "alerts: Cosmic" 10
mkdir -p "$RIG/config/cosmic/$SERVICE/v1"
echo -n Evolution > "$RIG/config/cosmic/$SERVICE/v1/alerter"
check "an open window notices that nothing alerts" wait_for "$WORK/app.log" "alerts: EvolutionOff" 45
shotas alerts-off-later

# ---------------------------------------------------------------- without the package, and elsewhere
fresh
launch XDG_CURRENT_DESKTOP=COSMIC
check "without the package the service is missing" wait_for "$WORK/app.log" "alert service: Missing" 30
vin "chord ctrl+n" "wait 0.6" "text task call Ana today" "wait 0.4" "key enter" "wait 1"
check "a task without a time says nothing of alerts" bash -c "! grep -q 'nothing shows' '$WORK/app.log'"
vin "chord ctrl+n" "wait 0.6" "text task call Ana tomorrow 9am #chores" "wait 0.4" "key enter" "wait 1"
check "one with a time says that nothing shows its alert" logged "nothing shows"
shotas alerts-missing-task
vin "chord ctrl+comma" "wait 0.8"
shotas alerts-missing
fresh
install_service
rm -f "$WORK/alerts-started"
launch XDG_CURRENT_DESKTOP=GNOME
check "outside COSMIC nothing is started" wait_for "$WORK/app.log" "alert service: NotCosmic" 10
check "the bus was not asked" test ! -e "$WORK/alerts-started"
vin "chord ctrl+comma" "wait 0.8"
shotas alerts-not-cosmic

# ---------------------------------------------------------------- --show-event
fresh
APP_ARGV=(--show-event rig-work review "" 2027-03-11T15:00:00Z)
launch
check "--show-event opens the event at start" wait_for "$WORK/app.log" "event shown" 15
sleep 1
shotas show-event
APP_ARGV=()
# A second launch hands over to the running window and ends.
first=$APP_PID
APP_ARGV=(--show-event system-calendar dentist "" 2027-03-09T16:00:00Z)
app_start "$WORK/second.log"
APP_ARGV=()
second=$APP_PID
APP_PID=$first
check "a second launch ends" timeout 20 bash -c "while kill -0 $second 2> /dev/null; do sleep 0.1; done"
check "and the running window shows the event" bash -c "for i in \$(seq 100); do [ \$(grep -c 'event shown' '$WORK/app.log') -ge 2 ] && exit 0; sleep 0.1; done; exit 1"
sleep 1
shotas show-event-running
# An event months away, which is not read yet.
add_event Family "Far off" 2027-09-14T15:00 60
APP_ARGV=(--show-event rig-family no-such-uid "" 2027-09-14T19:00:00Z)
app_start "$WORK/third.log"
APP_ARGV=()
APP_PID=$first
check "an event that is gone is said so" bash -c "for i in \$(seq 100); do [ \$(grep -c 'asked to show' '$WORK/app.log') -ge 3 ] && exit 0; sleep 0.1; done; exit 1"
sleep 1.5
shotas show-event-gone

gsay "$PASS checks passed"
