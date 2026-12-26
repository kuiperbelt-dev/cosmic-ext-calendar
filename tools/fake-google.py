#!/usr/bin/env python3
"""A stand-in for GNOME Online Accounts with one Google account, and for the Google Tasks API, on a private test bus.

  fake-google.py DIR

The account's id is rig_goa. DIR/tasks.json is what the API answers for the list "chores"; DIR/status, when present,
holds a status to answer with instead. It writes DIR/port once it listens, and adds a line to DIR/requests for each
request: "METHOD PATH" and "token" or "no token". Every token is made up and new. DIR/tokens has them all, to look for
where none may be. It refuses to run on a bus under /run/user, where the real service lives.
"""
import os
import sys
import threading
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from gi.repository import Gio, GLib

ROOT = "/org/gnome/OnlineAccounts"
PATH = f"{ROOT}/Accounts/rig_goa"
ACCOUNT = "org.gnome.OnlineAccounts.Account"
OAUTH2 = "org.gnome.OnlineAccounts.OAuth2Based"
MANAGER = "org.freedesktop.DBus.ObjectManager"
XML = f"""
<node>
  <interface name="{MANAGER}">
    <method name="GetManagedObjects"><arg type="a{{oa{{sa{{sv}}}}}}" direction="out"/></method>
  </interface>
  <interface name="{ACCOUNT}">
    <property name="ProviderType" type="s" access="read"/>
    <property name="ProviderName" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="PresentationIdentity" type="s" access="read"/>
    <property name="Identity" type="s" access="read"/>
    <property name="AttentionNeeded" type="b" access="read"/>
    <property name="CalendarDisabled" type="b" access="read"/>
  </interface>
  <interface name="{OAUTH2}">
    <method name="GetAccessToken"><arg type="s" direction="out"/><arg type="i" direction="out"/></method>
  </interface>
</node>
"""
address = os.environ.get("DBUS_SESSION_BUS_ADDRESS", "")
if not address or "/run/user/" in address:
    sys.exit("fake-google: refusing to run outside a private bus")
root = sys.argv[1]
tokens = []


def note(name, line):
    with open(f"{root}/{name}", "a") as f:
        f.write(line + "\n")


class Api(BaseHTTPRequestHandler):
    def do_GET(self):
        known = self.headers.get("Authorization", "").removeprefix("Bearer ") in tokens
        note("requests", f"GET {self.path} {'token' if known else 'no token'}")
        status, body = 200, b"{}"
        if not known:
            status = 401
        elif os.path.exists(f"{root}/status"):
            status = int(open(f"{root}/status").read())
        elif self.path.startswith("/tasks/v1/lists/chores/tasks?"):
            body = open(f"{root}/tasks.json", "rb").read()
        else:
            status = 404
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


node = Gio.DBusNodeInfo.new_for_xml(XML)
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
text, flag = (lambda v: GLib.Variant("s", v)), (lambda v: GLib.Variant("b", v))
account = {
    "ProviderType": text("google"), "ProviderName": text("Google"), "Id": text("rig_goa"),
    "PresentationIdentity": text("river@example.test"), "Identity": text("river@example.test"),
    "AttentionNeeded": flag(False), "CalendarDisabled": flag(False),
}


def on_call(_conn, _sender, _path, _iface, method, _params, invocation):
    if method == "GetManagedObjects":
        invocation.return_value(GLib.Variant("(a{oa{sa{sv}}})", ({PATH: {ACCOUNT: account, OAUTH2: {}}},)))
        return
    tokens.append(f"made-up-{uuid.uuid4().hex}")
    note("tokens", tokens[-1])
    invocation.return_value(GLib.Variant("(si)", (tokens[-1], 3600)))


bus.register_object(ROOT, node.lookup_interface(MANAGER), on_call, None, None)
bus.register_object(PATH, node.lookup_interface(ACCOUNT), None, lambda *a: account[a[4]], None)
bus.register_object(PATH, node.lookup_interface(OAUTH2), on_call, None, None)
server = ThreadingHTTPServer(("127.0.0.1", 0), Api)
threading.Thread(target=server.serve_forever, daemon=True).start()
loop = GLib.MainLoop()


def named(*_):
    with open(f"{root}/port.new", "w") as f:
        f.write(str(server.server_port))
    os.rename(f"{root}/port.new", f"{root}/port")


Gio.bus_own_name_on_connection(bus, "org.gnome.OnlineAccounts", Gio.BusNameOwnerFlags.NONE, named, lambda *_: loop.quit())
loop.run()
