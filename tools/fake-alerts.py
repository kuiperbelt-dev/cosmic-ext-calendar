#!/usr/bin/python3
"""A stand-in for the alert service on a rig's private bus: owns NAME and writes MARKER."""

import sys

from gi.repository import Gio, GLib

name, marker = sys.argv[1], sys.argv[2]
loop = GLib.MainLoop()


def owned(_connection, _name):
    with open(marker, "w") as f:
        f.write("started\n")


Gio.bus_own_name(Gio.BusType.SESSION, name, Gio.BusNameOwnerFlags.NONE, None, owned, lambda *_: loop.quit())
# The rig's cleanup does not know this process: it ends on its own.
GLib.timeout_add_seconds(120, loop.quit)
loop.run()
