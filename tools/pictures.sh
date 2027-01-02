#!/bin/bash
# The pictures of the manual, README and website, in vdesk against a private EDS and a fake Online Accounts.
#
#   BIN=/usr/bin/cosmic-ext-calendar tools/pictures.sh OUTDIR [SCENE...]
#
# SCALE=2 takes the same pictures with twice the pixels, for the website. APPLET names the applet program
# (the one beside BIN unless set). The clock is frozen on 2027-03-10 09:41 New York time, the day of the
# rig's fixture. Only made-up events.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/gui-lib.sh"
OUT=${1:?usage: pictures.sh OUTDIR [SCENE...]}
shift
SCENES=${*:-week month year quick-add editor invitation invitations search settings colors signed-out import applet}
SCALE=${SCALE:-1}
APPLET=${APPLET:-$BIN-applet}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
gui_init
command -v magick > /dev/null || gdie "ImageMagick is not installed"
SERVICE=dev.kuiperbelt.Alerts

click() { vin "move $(($1 - 1)) $2" "move $1 $2" "wait 0.25" "down" "wait 0.1" "up" "wait ${3:-0.7}"; }
park() { vin "move ${1:-640} ${2:-748}" "wait 0.8"; }

# desktop W H: a virtual desktop of W x H at SCALE, with a pointer.
desktop() {
    vd_start "$(($1 * SCALE))x$(($2 * SCALE))"
    vdesk sh swaymsg output HEADLESS-1 scale "$SCALE" > /dev/null
    vin_start "$1" "$2"
}

# start: a new rig with the fixture and a stand-in alert service, then the program.
start() { # [PREPARE]: runs on the new rig before the program starts
    rig_start --account
    set_theme dark
    mkdir -p "$RIG/services"
    printf '[D-BUS Service]\nName=%s\nExec=/usr/bin/python3 -I %s %s %s\n' \
        "$SERVICE" "$HERE/fake-alerts.py" "$SERVICE" "$WORK/alerts-started" > "$RIG/services/$SERVICE.service"
    sleep 0.5
    ${1:-true}
    : > "$WORK/app.log"
    app_start "$WORK/app.log" XDG_CURRENT_DESKTOP=COSMIC CALENDAR_EVOLUTION_NOTIFY="$WORK/no-such-program"
}
# served: the Work calendar comes from a made-up CalDAV server, so that answers to invitations can be sent.
served() {
    local dav=$RIG/caldav ics=$RIG/data/evolution/calendar/rig-work/calendar.ics uid
    mkdir -p "$dav"
    for uid in standup review; do
        awk -v uid="UID:$uid" '
            BEGIN { RS = "\r\n"; ORS = "\r\n"; print "BEGIN:VCALENDAR"; print "VERSION:2.0"; print "PRODID:-//rig//EN" }
            /^BEGIN:VEVENT/ { block = $0; inside = 1; keep = 0; next }
            inside { block = block ORS $0; if ($0 == uid) keep = 1 }
            /^END:VEVENT/ { if (keep) print block; inside = 0 }
            END { print "END:VCALENDAR" }' "$ics" > "$dav/$uid.ics"
    done
    "$GUI_REPO/vendor/cosmic-ext-eds/tools/fake-caldav.py" "$dav" > "$WORK/caldav.log" 2>&1 &
    GUI_PIDS+=("$!")
    for _ in $(seq 100); do [ -s "$dav/port" ] && break; sleep 0.1; done
    [ -s "$dav/port" ] || gdie "no server"
    printf '[Data Source]\nDisplayName=Work\nEnabled=true\nParent=rig-acct\n\n[Calendar]\nBackendName=caldav\nColor=#E66100\nOrder=1\n\n[WebDAV Backend]\nResourcePath=/cal/\nCalendarAutoSchedule=true\nEmailAddress=river@example.test\n\n[Authentication]\nHost=127.0.0.1\nPort=%s\nMethod=none\n\n[Security]\nMethod=none\n\n[Offline]\nStaySynchronized=true\n' \
        "$(cat "$dav/port")" > "$RIG/config/evolution/sources/rig-work.source"
    sleep 3
}
window() {
    start "${1:-}"
    wait_for "$WORK/app.log" "first events shown" 30 || { cat "$WORK/app.log" >&2; gdie "no events"; }
    sleep 1.5
}
stop_app() {
    kill "$APP_PID" 2> /dev/null || true
    wait "$APP_PID" 2> /dev/null || true
}
take() { park ${2:-} ${3:-}; shot "$OUT/$1.png"; gsay "took $1"; }

desktop 1200 760
for scene in $SCENES; do
    [ "$scene" = applet ] && continue
    if [ "$scene" = invitation ]; then window served; else window; fi
    case $scene in
        week) vin "chord ctrl+2" "wait 1" ;;
        month) vin "chord ctrl+3" "wait 1" ;;
        year) vin "chord ctrl+4" "wait 1" ;;
        quick-add)
            vin "chord ctrl+n" "wait 1" "text meeting friday 12:30 to 1:30 at Office #work" "wait 1" ;;
        editor)
            vin "chord ctrl+n" "wait 1" "text Gym" "wait 0.5" "chord ctrl+enter" "wait 1.2"
            click 470 372 1
            click 470 628 1.2
            click 670 464 ;;
        invitation) click 872 390 1.2 ;;
        invitations) click 75 71 1.2 ;;
        search) vin "chord ctrl+4" "wait 0.8" "chord ctrl+f" "wait 0.8" "text stand" "wait 1.5" ;;
        settings) vin "chord ctrl+comma" "wait 1.2" ;;
        import) # a second start hands the file to the open window, as a file manager does
            printf '%s\r\n' BEGIN:VCALENDAR VERSION:2.0 BEGIN:VEVENT UID:club DTSTART:20270311T190000Z \
                DTEND:20270311T203000Z 'SUMMARY:Garden club' 'LOCATION:Library\, Room 2' 'DESCRIPTION:Bring seeds.' \
                END:VEVENT END:VCALENDAR > "$WORK/club.ics"
            mapfile -t vars < <(rig_env)
            env -i PATH="$FAKES:$PATH" "${vars[@]}" TZ=America/New_York WAYLAND_DISPLAY="$SOCK" \
                timeout 10 "$BIN" "$WORK/club.ics" > /dev/null 2>&1
            sleep 2.5 ;;
        colors) vin "move 100 316" "wait 0.3" "rightclick" "wait 1" ;;
        signed-out)
            "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" attention true > /dev/null
            wait_for "$WORK/app.log" "1 of 1 accounts cannot be updated" 30 || gdie "the sign-out was not noticed"
            sleep 1.5 ;;
    esac
    take "$scene"
    [ "$scene" = colors ] && magick "$OUT/colors.png" -crop "$((560 * SCALE))x$((560 * SCALE))+0+$((44 * SCALE))" +repage "$OUT/colors.png"
    stop_app
done

case " $SCENES " in
    *" applet "*)
        vdesk stop > /dev/null 2>&1 || true
        rm -f "$WORK/vinput.sock"
        for p in "${GUI_PIDS[@]}"; do grep -qa vinput "/proc/$p/cmdline" 2> /dev/null && kill "$p" || true; done
        BIN=$APPLET APP_ARGS=--window
        desktop 380 740
        start
        wait_for "$WORK/app.log" "agenda shown" 30 || gdie "no agenda"
        sleep 1.5
        take applet 190 730
        stop_app
        ;;
esac
gsay "pictures in $OUT"
