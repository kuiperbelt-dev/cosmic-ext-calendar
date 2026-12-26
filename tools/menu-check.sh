#!/bin/bash
# The menu bar with pointer and keys: every menu that is asked for stays up, Escape closes an open menu and
# nothing else, and the app's own cards and lists still take their Escape.
#
#   tools/menu-check.sh [SHOTDIR]   needs `cargo build --release` and ImageMagick
#   N=60           how many menus to open for each counted check
#   NESTED=1       runs in cosmic-comp (COMP) nested in vdesk, where the window does not fill the screen; only
#                  there can a click land outside the window
#
# Whether a menu is up is read from the app's Wayland log: its popup was created and not destroyed since.
# Coordinates are for a 1200x760 window, as in click-check.sh, and for the window's own corner when nested.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
export VDESK_NAME=${VDESK_NAME:-calendar-menus}
. "$HERE/gui-lib.sh"
SHOTS=${1:-}
[ -z "$SHOTS" ] || { mkdir -p "$SHOTS"; SHOTS=$(cd "$SHOTS" && pwd); }
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
N=${N:-60}
NESTED=${NESTED:-}
command -v magick > /dev/null || gdie "ImageMagick is not installed"
gui_init
if [ -n "$NESTED" ]; then
    SCREEN="1600 1000" AX=267 AY=125 CROP=1046x596+277+185
else
    SCREEN="1200 760" AX=0 AY=0 CROP=1180x690+10+60
fi
vd_start "${SCREEN/ /x}"
vin_start $SCREEN

PASS=0 FAILED=0
ok() { PASS=$((PASS + 1)); gsay "ok   $1"; }
bad() { FAILED=$((FAILED + 1)); gsay "FAIL $1"; }
check() { local name=$1; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }

FILE="83 24" VIEW="182 24" ABOUT="228 672" SETTINGS="203 599" NEW_EVENT="180 60"
EMPTY="600 81" OUTSIDE="800 900" PARK="1040 620"
[ -n "$NESTED" ] || PARK="1150 700"

move() { vin "move $(($1 + AX)) $(($2 + AY))"; }
# A compositor can send the first motion after a popup with the old position.
click() { vin "move $(($1 + 1 + AX)) $(($2 + AY))" "move $(($1 + AX)) $(($2 + AY))" "wait 0.15" "down" "wait 0.08" "up" "wait 0.35"; }
rightclick() { vin "move $(($1 + AX)) $(($2 + AY))" "wait 0.25" "rightclick" "wait 0.5"; }
esc() { vin "key esc" "wait 0.3"; }

popups() { grep -oE 'get_popup\(new id xdg_popup|-> xdg_popup[#@][0-9]+\.destroy|xdg_popup[#@][0-9]+\.popup_done' "$WORK/app.log" || true; }
asked() { popups | grep -c '^get_popup' || true; }
menu_up() { sleep 0.2; local last; last=$(popups | tail -1); [[ $last == get_popup* ]]; }

# picture NAME: the window below its header, with the pointer parked.
picture() {
    move $PARK
    sleep 0.6
    shot "$WORK/$1.png"
    [ -z "$SHOTS" ] || cp "$WORK/$1.png" "$SHOTS/$1${NESTED:+-nested}.png"
    magick "$WORK/$1.png" -crop "$CROP" +repage "$WORK/$1.crop.png"
}
# A blinking cursor is some tens of pixels; a focus ring is hundreds, anything that opens or closes thousands.
same() {
    local n
    n=$(compare -fuzz 4% -metric AE "$WORK/$1.crop.png" "$WORK/$2.crop.png" null: 2>&1 | cut -d' ' -f1) || true
    awk -v n="$n" 'BEGIN { exit !(n + 0 <= 150) }'
}
differ() { ! same "$@"; }

fresh() { # a new rig and app
    [ -z "${APP_PID:-}" ] || { kill "$APP_PID" 2> /dev/null || true; wait "$APP_PID" 2> /dev/null || true; }
    rig_start
    set_theme dark
    : > "$WORK/app.log"
    app_start "$WORK/app.log" WAYLAND_DEBUG=1 ${APP_EXTRA:-}
    wait_for "$WORK/app.log" "first events shown" 30 || gdie "no events"
    sleep 1.5
}

if [ -n "$NESTED" ]; then
    for d in run state cache share home; do mkdir -p "$WORK/$d"; done
    chmod 700 "$WORK/run"
    bus=$(sed -n 's/^DBUS_SESSION_BUS_ADDRESS=//p' "$XDG_RUNTIME_DIR/vdesk-$VDESK_NAME/env")
    env -i PATH="$PATH" HOME="$WORK/home" XDG_CONFIG_HOME="$WORK/home" XDG_RUNTIME_DIR="$WORK/run" \
        XDG_STATE_HOME="$WORK/state" XDG_CACHE_HOME="$WORK/cache" XDG_DATA_HOME="$WORK/share" \
        DBUS_SESSION_BUS_ADDRESS="$bus" DBUS_SYSTEM_BUS_ADDRESS="unix:path=$WORK/none" \
        WAYLAND_DISPLAY="$SOCK" COSMIC_BACKEND=winit "${COMP:-/usr/bin/cosmic-comp}" > "$WORK/comp.log" 2>&1 &
    GUI_PIDS+=("$!")
    name=""
    for _ in $(seq 100); do
        name=$(ls "$WORK/run" | grep -E '^wayland-[0-9]+$' | head -1) || true
        [ -n "$name" ] && break
        sleep 0.1
    done
    [ -n "$name" ] || { tail -5 "$WORK/comp.log" >&2; gdie "cosmic-comp did not start"; }
    sleep 2
    SOCK=$WORK/run/$name
    APP_EXTRA="XDG_CURRENT_DESKTOP=COSMIC"
fi

# ---------------------------------------------------------------- opening and closing
fresh
click $FILE
missed=0
for i in $(seq "$N"); do
    if ((i % 2)); then move $VIEW; else move $FILE; fi
    menu_up || missed=$((missed + 1))
done
check "sliding along the open menu bar shows each menu ($missed of $N missing)" [ "$missed" = 0 ]
click $EMPTY
if menu_up; then bad "a click in the window closes the menu"; else ok "a click in the window closes the menu"; fi

fresh
missed=0
for _ in $(seq "$N"); do
    click $VIEW
    if menu_up; then click $ABOUT; else missed=$((missed + 1)); fi
    esc; esc
done
check "a menu opens after an entry was chosen ($missed of $N missing)" [ "$missed" = 0 ]

fresh
missed=0 left=0
for i in $(seq "$N"); do
    if ((i % 2)); then click $VIEW; else click $FILE; fi
    menu_up || missed=$((missed + 1))
    esc
    ! menu_up || left=$((left + 1))
done
check "a menu opens after Escape closed one ($missed of $N missing)" [ "$missed" = 0 ]
check "Escape closes the menu ($left of $N left open)" [ "$left" = 0 ]

# Two clicks on an entry: the second can reach the menu while it closes. Both go in one go, or it comes too late.
fresh
tried=0
for _ in $(seq 30); do
    tried=$((tried + 1))
    click $VIEW
    move $ABOUT
    vin "down" "up" "down" "up" "wait 0.3"
    app_alive || break
    esc; esc
done
check "the app survives a double click on a menu entry ($tried of 30 tried)" app_alive

# A drawer, opened from the menu: Escape with a menu open leaves it, the next one closes it.
fresh
picture start
click $VIEW; click $ABOUT
picture drawer
check "About opens its drawer" differ start drawer
click $FILE
check "a menu opens over the drawer" menu_up
esc
if menu_up; then bad "Escape closes that menu"; else ok "Escape closes that menu"; fi
picture drawer-after-menu
check "Escape with a menu open leaves the drawer behind it" same drawer drawer-after-menu
esc
picture drawer-closed
check "the next Escape closes the drawer" differ drawer drawer-closed

if [ -n "$NESTED" ]; then
    fresh
    missed=0 done_=0 unasked=0
    for i in $(seq "$N"); do
        if ((i % 2)); then click $VIEW; else click $FILE; fi
        menu_up || missed=$((missed + 1))
        before=$(asked)
        vin "move $OUTSIDE" "wait 0.15" "down" "wait 0.08" "up" "wait 0.35"
        ! popups | tail -2 | grep -q popup_done || done_=$((done_ + 1))
        move $VIEW; move $FILE; sleep 0.2
        [ "$(asked)" = "$before" ] || unasked=$((unasked + 1))
    done
    check "the compositor closes the menu for a click outside the window ($done_ of $N)" [ "$done_" = "$N" ]
    check "a menu opens after such a click ($missed of $N missing)" [ "$missed" = 0 ]
    check "no menu opens by itself under the pointer after such a click ($unasked of $N)" [ "$unasked" = 0 ]
else
    # ------------------------------------------------------------ everything else that Escape closes
    s_settings() { click $VIEW; click $SETTINGS; }
    s_invitations() { click 70 78; }
    s_search() { click 976 81; sleep 0.5; }
    s_focus() { vin "chord ctrl+down" "wait 0.5"; }
    s_card() { click 624 410; }
    s_task() { click 740 188; }
    s_colors() { rightclick 100 362; }
    s_quick() { click 887 81; sleep 0.5; }
    s_editor() { vin "chord ctrl+n" "wait 0.6" "text abc" "wait 0.3" "chord ctrl+enter" "wait 1"; }
    s_picker() { click 525 273; }
    s_list() { click 470 197; }
    s_question() { vin "key delete" "wait 0.8"; }
    # What a state is built on: the editor under its picker and list, the card under the question.
    ground() { case $1 in picker | list) s_editor ;; question) s_card_of_series ;; esac; }
    s_card_of_series() { click 500 285; }
    # region STATE NAME: keeps the part of a picture that the state is judged by. A closed color menu leaves its
    # button in the sidebar, a discarded editor leaves its Undo line at the bottom, and a closed picker or list
    # leaves a focus ring, so those two are judged where their card lies.
    region() {
        case $1 in
            colors) magick "$WORK/$2.png" -crop 920x690+270+60 +repage "$WORK/$2.crop.png" ;;
            editor | quick) magick "$WORK/$2.png" -crop 1180x640+10+60 +repage "$WORK/$2.crop.png" ;;
            picker) magick "$WORK/$2.png" -crop 250x230+443+310 +repage "$WORK/$2.crop.png" ;;
            list) magick "$WORK/$2.png" -crop 105x140+446+260 +repage "$WORK/$2.crop.png" ;;
        esac
    }

    # One Escape closes it when no menu is open, also after menus have been used and closed.
    for state in settings invitations search focus card task colors quick editor picker list question; do
        fresh
        click $VIEW; esc
        click $FILE; click $EMPTY
        ground "$state"
        picture "$state-base"
        s_"$state"
        picture "$state-open"
        [ "$state" = colors ] || { region "$state" "$state-base"; region "$state" "$state-open"; }
        check "$state: it shows" differ "$state-base" "$state-open"
        esc
        picture "$state-esc"
        region "$state" "$state-base"; region "$state" "$state-esc"
        check "$state: one Escape closes it" same "$state-base" "$state-esc"
    done

    # With a menu open over it, Escape closes the menu alone. The dialogs, the event card and the date picker
    # take the press on the menu bar themselves, so no menu can be open over them.
    for state in settings invitations search focus card task colors quick editor picker list question; do
        fresh
        ground "$state"
        s_"$state"
        picture "$state-before"
        click $VIEW
        if ! menu_up; then
            gsay "     $state: no menu opens over it"
            continue
        fi
        # What a press outside closes is gone by now, so the picture to keep is the one under the open menu:
        # the right part of the window, which no menu covers.
        shot "$WORK/under.png"
        [ -z "$SHOTS" ] || cp "$WORK/under.png" "$SHOTS/$state-menu.png"
        magick "$WORK/under.png" -crop 700x690+490+60 +repage "$WORK/$state-under.crop.png"
        esc
        if menu_up; then bad "$state: Escape closes the menu"; else ok "$state: Escape closes the menu"; fi
        picture "$state-after"
        magick "$WORK/$state-after.png" -crop 700x690+490+60 +repage "$WORK/$state-kept.crop.png"
        check "$state: and nothing behind it" same "$state-under" "$state-kept"
    done

    # An entry that opens something: the menu is gone, and one Escape closes what it opened.
    fresh
    picture start
    click $FILE; click $NEW_EVENT; sleep 0.5
    picture from-menu
    check "New event from the menu opens" differ start from-menu
    esc
    picture from-menu-esc
    check "one Escape closes what a menu entry opened" same start from-menu-esc
fi

app_alive || bad "the app is gone"
gsay "$PASS checks passed, $FAILED failed"
[ "$FAILED" = 0 ]
