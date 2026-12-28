#!/bin/bash
# Shared by screenshots.sh and idle-rss.sh: a private EDS, a virtual desktop (vdesk), the app inside both,
# and fake programs for every action. Nothing here touches the live desktop, session bus or calendars.
#
# Source it, then call gui_init. Everything it starts is stopped by pid in gui_cleanup (an EXIT trap).

GUI_HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
GUI_REPO=$(dirname "$GUI_HERE")
BIN=${BIN:-$GUI_REPO/target/release/cosmic-ext-calendar}
export VDESK_NAME=${VDESK_NAME:-calendar}

gts() { date +%H:%M:%S.%3N; }
gsay() { echo "$(gts) $*" >&2; }
gdie() { gsay "FAIL: $*"; exit 1; }

GUI_PIDS=()
APP_ARGV=()
RIG=""
VD_UP=0

gui_init() {
    command -v vdesk > /dev/null || gdie "vdesk is not installed"
    [ -x "$BIN" ] || gdie "build first: cargo build --release ($BIN)"
    WORK=$(mktemp -d "${TMPDIR:-/tmp}/calendar-gui.XXXXXX")
    trap gui_cleanup EXIT
    FAKES=$WORK/fakes
    mkdir -p "$FAKES"
    : > "$WORK/fake.log"
    # Every action opens one of these; each writes its arguments to fake.log.
    cat > "$FAKES/xdg-open" <<EOF
#!/bin/bash
echo "xdg-open \$*" >> "$WORK/fake.log"
EOF
    cat > "$FAKES/gnome-online-accounts-gtk" <<EOF
#!/bin/bash
echo "gnome-online-accounts-gtk \$*" >> "$WORK/fake.log"
EOF
    printf '#!/bin/bash\necho "cosmic-ext-listastic $*" >> "%s"\n' "$WORK/fake.log" > "$FAKES/cosmic-ext-listastic"
    chmod +x "${FAKES:?}"/*
}

gui_cleanup() {
    local p
    for p in "${GUI_PIDS[@]}"; do
        kill "$p" 2> /dev/null || true
    done
    for p in "${GUI_PIDS[@]}"; do
        for _ in $(seq 50); do kill -0 "$p" 2> /dev/null || break; sleep 0.1; done
        kill -9 "$p" 2> /dev/null || true
    done
    [ "$VD_UP" = 1 ] && vdesk stop > /dev/null 2>&1 || true
    [ -n "$RIG" ] && "$GUI_REPO/tools/test-eds.sh" stop "$RIG" > /dev/null 2>&1 || true
    [ -n "${WORK:-}" ] && rm -rf "$WORK"
}

rig_start() {
    [ -z "$RIG" ] || "$GUI_REPO/tools/test-eds.sh" stop "$RIG" > /dev/null 2>&1 || true
    local out
    out=$("$GUI_REPO/tools/test-eds.sh" start "$@" 2> "$WORK/rig.log") || { cat "$WORK/rig.log" >&2; gdie "the rig did not start"; }
    RIG=$(echo "$out" | tail -1)
    gsay "rig $RIG"
}

vd_start() { # WxH: device pixels
    vdesk start "$1" > /dev/null 2>&1 || gdie "vdesk did not start"
    VD_UP=1
    local env=$XDG_RUNTIME_DIR/vdesk-$VDESK_NAME/env
    SOCK=$XDG_RUNTIME_DIR/$(sed -n 's/^WAYLAND_DISPLAY=//p' "$env")
    [ -S "$SOCK" ] || gdie "no Wayland socket at $SOCK"
}

# The rig's environment as arguments for `env -i`.
rig_env() { "$GUI_REPO/tools/test-eds.sh" env "$RIG"; }

# app_start LOGFILE [VAR=value...]: runs the app in the rig's environment inside vdesk, in the background, with the
# clock frozen on the fixture's day. APP_ARGS (words, no spaces inside) are added after the program, then the
# array APP_ARGV, whose words may be empty. Sets APP_PID.
app_start() {
    local log=$1; shift
    local rigvars=()
    while IFS= read -r l; do rigvars+=("$l"); done < <(rig_env)
    env -i PATH="$FAKES:$PATH" "${rigvars[@]}" TZ=America/New_York LC_TIME=en_US.UTF-8 CALENDAR_NOW=2027-03-10T09:41 \
        WAYLAND_DISPLAY="$SOCK" COSMIC_DISABLE_DIRECT_SCANOUT=1 "$@" "$BIN" ${APP_ARGS:-} "${APP_ARGV[@]}" > "$log" 2>&1 &
    APP_PID=$!
    GUI_PIDS+=("$APP_PID")
}

app_alive() { kill -0 "$APP_PID" 2> /dev/null; }

# wait_for LOGFILE REGEX SECONDS: succeeds when a line matches.
wait_for() {
    local log=$1 re=$2 secs=${3:-20} i
    for i in $(seq $((secs * 10))); do
        grep -Eq -- "$re" "$log" && return 0
        sleep 0.1
    done
    return 1
}

shot() { vdesk shot "$1" > /dev/null; }

# set_theme dark|light: the app follows the COSMIC theme mode in its (scratch) config.
set_theme() {
    local d=$RIG/config/cosmic/com.system76.CosmicTheme.Mode/v1
    mkdir -p "$d"
    [ "$1" = dark ] && echo -n true > "$d/is_dark" || echo -n false > "$d/is_dark"
}

# set_tasks true|false: whether the window draws tasks, set before it starts.
set_tasks() {
    local d=${RIG:?}/config/cosmic/dev.kuiperbelt.Calendar/v1
    mkdir -p "$d"
    echo -n "$1" > "$d/show_tasks"
}

# set_new_alert VALUE: the alert new events start with, as cosmic-config writes it (`None`), set before it
# starts. Without the alert service a saved alert brings a line that moves the grid down.
set_new_alert() {
    local d=${RIG:?}/config/cosmic/dev.kuiperbelt.Calendar/v1
    mkdir -p "$d"
    echo -n "$1" > "$d/new_alert"
}

# vin_start W H: a virtual pointer and keyboard on the vdesk's own compositor (never the live one).
# vin COMMAND...: sends one command to it (move X Y, down, up, key NAME, chord ctrl+n, text abc, wait S).
vin_start() {
    local outer=$SOCK
    [ -S "$outer" ] || gdie "start vdesk first"
    VIN_SOCK=$WORK/vinput.sock
    setsid python3 -I "$GUI_HERE/vinput.py" "$outer" "$1" "$2" --listen "$VIN_SOCK" > "$WORK/vinput.log" 2>&1 < /dev/null &
    GUI_PIDS+=("$!")
    for _ in $(seq 50); do [ -S "$VIN_SOCK" ] && return 0; sleep 0.1; done
    cat "$WORK/vinput.log" >&2
    gdie "vinput did not start"
}

vin() { printf '%s\n' "$@" | python3 -I "$GUI_HERE/vinput-send.py" "$VIN_SOCK"; }

# dump FROM TO [--detail]: the rig's events for the days, as `calendar|title|start|end` lines.
dump() {
    "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" exec env TZ=America/New_York \
        "$GUI_REPO/target/release/examples/dump" "$@"
}

# add_event CALENDAR TITLE START MINUTES: another program adds an event to the rig.
add_event() {
    "$GUI_REPO/tools/test-eds.sh" ctl "$RIG" exec env TZ=America/New_York \
        "$GUI_REPO/target/release/examples/add" "$@"
}
