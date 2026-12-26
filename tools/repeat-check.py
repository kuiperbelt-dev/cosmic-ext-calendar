#!/usr/bin/env python3
"""A task Google repeats, followed by the calendar and the applet: a private EDS and a CalDAV server whose task
list the app takes for one that stores no repeat (CALENDAR_DATE_ONLY), in a virtual desktop. Only the finished
copy of December 20 is on the server. Repeat is set on it in the month view, the dates ahead are looked at,
the entry is checked off and undone, the next copy is finished and a later one arrives on the "server", Repeat is
set back to Never, and the applet checks an entry off. The extras file and the server are read at each step.

usage: tools/repeat-check.py [SHOTS_DIR]    needs `cargo build --release --workspace --bins`
env:   THEMES (default "dark light"). HOLD=1 leaves the first window up.

Coordinates are for a 1100x720 window (380x740 for the applet). Nothing here touches the live desktop, session bus
or data.
"""
import os, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
EDS = f"{REPO}/vendor/cosmic-ext-eds/tools"
RIG_SCRIPT = f"{HERE}/test-eds.sh"
BIN = os.environ.get("BIN", f"{REPO}/target/release/cosmic-ext-calendar")
VINPUT = f"{HERE}/vinput.py"
SHOTS = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else None
os.environ["VDESK_NAME"] = os.environ.get("VDESK_NAME", "calendar-repeat")
for v in ("WAYLAND_DISPLAY", "DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
    os.environ.pop(v, None)


def at(name, x, y):
    return (int(os.environ.get(f"{name}_X", x)), int(os.environ.get(f"{name}_Y", y)))


# The month view: the finished copy on December 20, the entry's circle on the 27th, then in January the 3rd and 10th.
FINISHED = at("FINISHED", 318, 519)
CIRCLE = at("CIRCLE", 262, 632)
THIRD = at("THIRD", 318, 274)
TENTH = at("TENTH", 318, 368)
# The card's Repeat dropdown and its choice "Every week"; on January 3, the dropdown and "Never".
REPEAT = at("REPEAT", 516, 340)
WEEKLY = at("WEEKLY", 525, 489)
REPEAT_JAN = at("REPEAT_JAN", 516, 443)
NEVER_JAN = at("NEVER_JAN", 525, 222)
UNDO = at("UNDO", 575, 671)
DAY, WEEK, MONTH = at("DAY", 385, 23), at("WEEK", 495, 23), at("MONTH", 606, 23)
TODAY, NEXT = at("TODAY", 940, 81), at("NEXT", 1047, 81)
APPLET_CIRCLE = at("APPLET_CIRCLE", 130, 374)
APPLET_UNDO = at("APPLET_UNDO", 305, 351)


class Pointer:
    """A virtual pointer and keyboard on the vdesk's own compositor (vinput.py)."""

    def __init__(self, sock, w, h):
        self.p = subprocess.Popen(["python3", "-I", VINPUT, sock, str(w), str(h)], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, stderr=subprocess.DEVNULL)
        procs.append(self.p)
        time.sleep(1.0)

    def send(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()
        assert self.p.stdout.readline().strip() == "done"

    def click(self, x, y):
        self.send(f"move {x} {y}")
        time.sleep(0.2)
        self.send("down")
        time.sleep(0.06)
        self.send("up")
        time.sleep(0.3)

    def key(self, k):
        self.send(f"key {k}")
        time.sleep(0.3)

    def chord(self, c):
        self.send(f"chord {c}")
        time.sleep(0.3)


work = tempfile.mkdtemp(prefix="calendar-repeat.")
procs, rig, passed = [], None, 0


def log(msg):
    print(time.strftime("%H:%M:%S"), msg, file=sys.stderr, flush=True)


def app_log():
    return open(f"{work}/app.log").read()


def check(what, cond, secs=20.0):
    global passed
    end = time.time() + secs
    while not cond():
        if time.time() > end:
            print(app_log()[-3000:], file=sys.stderr)
            print(kept(), file=sys.stderr)
            shot("failed")
            raise SystemExit(f"FAIL {what}")
        time.sleep(0.1)
    passed += 1
    log("ok   " + what)


def vdesk(*a):
    return subprocess.run(["vdesk", *a], capture_output=True, text=True)


def shot(label):
    if SHOTS:
        os.makedirs(SHOTS, exist_ok=True)
        vdesk("shot", f"{SHOTS}/repeat-{theme}-{label}.png")


def rig_cmd(*a):
    r = subprocess.run([RIG_SCRIPT, *a], capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit("the rig failed: " + r.stderr)
    return r.stdout


def kept():
    path = f"{work}/data/listastic/eds-extras.txt"
    return open(path).read() if os.path.exists(path) else ""


def series_due():
    """The next date of the one followed series, as YYYY-MM-DD; None without a series."""
    for block in kept().split("\n\n"):
        if "followed-series" in block:
            for line in block.splitlines():
                if line.startswith("due="):
                    return f"{line[4:8]}-{line[8:10]}-{line[10:12]}"
    return None


def remind_at_nine():
    """Another program gives the series 9:00 and an alert 15 minutes before."""
    path = f"{work}/data/listastic/eds-extras.txt"
    text = kept().replace("due=20270103T000000", "due=20270103T090000\nnotify=15")
    text = text.replace("section=Water the plants", "section=Water the plants\ncollapsed=1")
    with open(path + ".new", "w") as f:
        f.write(text)
    os.replace(path + ".new", path)


def server_task(uid, due, done):
    """Puts a task on the server, as another program or Google would."""
    status = f"STATUS:COMPLETED\r\nCOMPLETED:{due}T120000Z\r\n" if done else "STATUS:NEEDS-ACTION\r\n"
    title = "Water the plants" if uid != "soil" else "Buy soil"
    date = f"DUE;VALUE=DATE:{due}\r\n" if due else ""
    text = ("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\nBEGIN:VTODO\r\n"
            f"UID:{uid}\r\nDTSTAMP:20261224T120000Z\r\nCREATED:20261201T080000Z\r\nSUMMARY:{title}\r\n{date}{status}"
            "END:VTODO\r\nEND:VCALENDAR\r\n")
    with open(f"{work}/far/{uid}.ics", "w", newline="") as f:
        f.write(text)


def server_holds():
    """Every text the server has been given or holds."""
    out = ""
    for folder in (f"{work}/far", f"{work}/far/puts"):
        for name in os.listdir(folder):
            if name.endswith(".ics"):
                out += open(f"{folder}/{name}").read()
    return out + open(f"{work}/far/requests").read()


def sync():
    """Has EDS ask the server for what changed, as it does on its own from time to time."""
    opened = rig_cmd("ctl", rig, "exec", "busctl", "--user", "call", "org.gnome.evolution.dataserver.Calendar8",
                     "/org/gnome/evolution/dataserver/CalendarFactory",
                     "org.gnome.evolution.dataserver.CalendarFactory", "OpenTaskList", "s", "far")
    _, path, name = opened.split()
    for method in ("Open", "Refresh"):
        rig_cmd("ctl", rig, "exec", "busctl", "--user", "call", name.strip('"'), path.strip('"'),
                "org.gnome.evolution.dataserver.Calendar", method)


def stop():
    global rig
    for p in procs:
        p.kill()
        p.wait()
    procs.clear()
    vdesk("stop")
    if rig:
        subprocess.run([RIG_SCRIPT, "stop", rig], capture_output=True)
        rig = None


def start(now="2026-12-24T09:00", view="Month", size=(1100, 720), program=BIN, args=(), fresh=True):
    """The window on the rig's lists; a fresh rig and server with the finished copy of the 20th unless not `fresh`."""
    global rig
    if fresh:
        stop()
        shutil.rmtree(f"{work}/far", ignore_errors=True)
        shutil.rmtree(f"{work}/data", ignore_errors=True)
        os.makedirs(f"{work}/far")
        server_task("copy20", "20261220", True)
        rig = rig_cmd("start").strip().splitlines()[-1]
        server = subprocess.Popen(["python3", "-I", f"{EDS}/fake-caldav.py", "--tasks", f"{work}/far"])
        procs.append(server)
        check("the server listens", lambda: os.path.exists(f"{work}/far/port"), 5)
        port = open(f"{work}/far/port").read().strip()
        with open(f"{rig}/config/evolution/sources/far.source", "w") as f:
            f.write("[Data Source]\nDisplayName=Far\nEnabled=true\n\n[Task List]\nBackendName=caldav\nColor=#9141ac\n\n"
                    f"[WebDAV Backend]\nResourcePath=/cal/\n\n[Authentication]\nHost=127.0.0.1\nPort={port}\n"
                    "Method=none\n\n[Security]\nMethod=none\n\n[Offline]\nStaySynchronized=true\n")
        mode = f"{rig}/config/cosmic/com.system76.CosmicTheme.Mode/v1"
        os.makedirs(mode, exist_ok=True)
        open(f"{mode}/is_dark", "w").write("true" if theme == "dark" else "false")
        time.sleep(3)  # the registry lists it
    else:
        close()
    config = f"{rig}/config/cosmic/io.github.prestonbrown.cosmic_ext_calendar/v1"
    os.makedirs(config, exist_ok=True)
    open(f"{config}/view", "w").write(view)
    open(f"{config}/local_only", "w").write("true")
    if vdesk("start", f"{size[0]}x{size[1]}").returncode != 0:
        raise SystemExit("vdesk did not start")
    venv = dict(line.split("=", 1) for line in
                open(f"{os.environ['XDG_RUNTIME_DIR']}/vdesk-{os.environ['VDESK_NAME']}/env").read().splitlines()
                if "=" in line)
    env = dict(line.split("=", 1) for line in rig_cmd("env", rig).splitlines())
    env.update(PATH=os.environ["PATH"], TZ="America/New_York", LC_TIME="en_US.UTF-8", CALENDAR_NOW=now,
               CALENDAR_DATE_ONLY="far", LISTASTIC_DATA_DIR=f"{work}/data/listastic/lists",
               COSMIC_DISABLE_DIRECT_SCANOUT="1",
               WAYLAND_DISPLAY=f"{os.environ['XDG_RUNTIME_DIR']}/{venv['WAYLAND_DISPLAY']}")
    open(f"{work}/app.log", "w").close()
    app = subprocess.Popen([program, *args], env=env, stdout=open(f"{work}/app.log", "a"), stderr=subprocess.STDOUT)
    procs.append(app)
    ptr = Pointer(env["WAYLAND_DISPLAY"], *size)
    time.sleep(4.0)
    check("the program is up", lambda: app.poll() is None)
    return ptr


def close():
    """Ends the window and its pointer, keeping the rig and the server."""
    for p in procs[1:]:
        p.kill()
        p.wait()
    del procs[1:]
    vdesk("stop")


def run():
    ptr = start()
    if os.environ.get("HOLD"):
        print(f"work={work} rig={rig}", flush=True)
        time.sleep(3600)

    def click(pos, secs=1.2):
        ptr.click(*pos)
        time.sleep(secs)

    def esc():
        ptr.key("esc")
        time.sleep(0.6)

    click(FINISHED)
    shot("1-finished-copy-card")
    click(REPEAT)
    shot("2-choices")
    click(WEEKLY)
    check("a series is kept, next on the 27th", lambda: series_due() == "2026-12-27")
    shot("3-entry-on-the-27th")
    esc()
    click(NEXT, 1.5)
    shot("4-january-ahead")
    click(TENTH)
    shot("5-card-of-a-later-date")
    esc()
    click(TODAY)
    click(CIRCLE, 1.0)
    check("checking the entry off moves it to January 3", lambda: series_due() == "2027-01-03")
    shot("6-checked-off")
    click(UNDO, 1.5)
    check("undo brings back the 27th", lambda: series_due() == "2026-12-27")
    shot("7-undone")
    click(WEEK)
    click(NEXT)
    shot("8-week")
    click(DAY)
    for _ in range(3):
        click(NEXT, 0.8)
    shot("9-day-ahead")
    click(MONTH)
    click(TODAY)
    check("nothing but the copy reached the server", lambda: "followed-series" not in server_holds()
          and "RRULE" not in server_holds())

    server_task("copy27", "20261227", True)
    sync()
    check("the copy finished on the server moves it to January 3", lambda: series_due() == "2027-01-03", 30)
    time.sleep(2.0)
    shot("10-finished-on-the-server")
    remind_at_nine()
    check("the series has a time and an alert", lambda: "notify=15" in kept())
    time.sleep(1.5)
    server_task("copy03", "20270103", False)
    sync()
    time.sleep(3.0)
    click(NEXT, 1.5)
    shot("11-open-copy")
    click(THIRD)
    shot("12-open-copy-card")
    click(REPEAT_JAN)
    click(NEVER_JAN, 1.5)
    check("Never ends the series", lambda: series_due() is None)
    esc()
    shot("13-never")

    # The applet on the day of an entry, on a fresh rig. The series is written by "another program" while the
    # applet runs, and shows without a restart.
    held = server_holds()
    ptr = start(now="2026-12-27T09:00", size=(380, 740), program=f"{BIN}-applet", args=["--window"])
    os.makedirs(f"{work}/data/listastic", exist_ok=True)
    with open(f"{work}/data/listastic/eds-extras.txt", "w") as out:
        out.write("task=followed-series:copy20\ndue=20261227T000000\nrepeat=FREQ=WEEKLY\n"
                  "section=Water the plants\nparent=far\n")
    time.sleep(2.5)
    shot("14-applet-entry")
    click(APPLET_CIRCLE, 1.5)
    check("the applet checks the entry off", lambda: series_due() == "2027-01-03")
    shot("15-applet-checked-off")
    click(APPLET_UNDO, 1.5)
    check("and undoes it", lambda: series_due() == "2026-12-27")
    shot("16-applet-undone")
    held += server_holds()
    check("no entry or repeat ever reached the server", lambda: "followed-series" not in held and "RRULE" not in held)


try:
    for theme in os.environ.get("THEMES", "dark light").split():
        run()
    log(f"{passed} checks passed")
finally:
    stop()
    shutil.rmtree(work, ignore_errors=True)
