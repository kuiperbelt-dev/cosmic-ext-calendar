# Calendar for COSMIC

See what is next without opening a browser. Calendar is a calendar app and panel applet for the COSMIC desktop: your
Google, Microsoft and Nextcloud calendars and task lists, and ones kept only on your computer. You add online accounts
in GNOME Online Accounts; no account is needed to start.

![Week view](docs/images/week.png)

## What it does

- Day, Week, Month and Year views, search, and an optional second time zone
- Create, edit, move, resize and delete events, including repeating ones
- Quick add: type "lunch with Ana friday 12:30 to 1:30 at Cafe" and check what was read before saving
- Accept, maybe or decline invitations
- Tasks on their due day: check them off or delete them
- Undo for deleting, moving, resizing, saving a repeating event, checking off, quick add and closing an editor
- `cosmic-ext-calendar-applet`: a panel clock with a month, the next event, and today's and tomorrow's events

The [manual](docs/MANUAL.md) explains each of these.

## What needs something else

| For | You need |
| --- | --- |
| Google, Microsoft, Nextcloud, Exchange and other CalDAV calendars | an account in GNOME Online Accounts (`gnome-online-accounts-gtk`) |
| Alerts as COSMIC notifications | `cosmic-ext-alerts`, released with Calendar |
| Editing tasks and managing task lists | Listastic (`cosmic-ext-listastic`), the reminders app |

Local calendars and tasks need none of these. Calendar itself only needs `evolution-data-server`.

## Install

On Ubuntu 24.04, Debian 13 or another system that uses .deb packages, download
`cosmic-ext-calendar_0.1.0_amd64.deb` and `cosmic-ext-alerts_0.1.0_amd64.deb` from the
[releases page](https://github.com/prestonbrown/cosmic-ext-calendar/releases) and install them:

```sh
sudo apt install ./cosmic-ext-calendar_0.1.0_amd64.deb ./cosmic-ext-alerts_0.1.0_amd64.deb
```

`cosmic-ext-alerts` shows alerts for events and tasks as COSMIC notifications. Calendar works without it. To install
from source, see [Building](#building), then run `sudo just install` here and `sudo just install` in
`vendor/cosmic-ext-eds`.

Add the applet in COSMIC Settings, under the panel's applets.

## Keys

Ctrl+1 to Ctrl+4 switch views, Ctrl+N is quick add, Ctrl+F searches, Ctrl+Z undoes, Ctrl+T goes to today.
Ctrl+? lists every key.

## Where data is stored

Events and tasks are stored by Evolution Data Server, which also syncs your accounts. Calendar keeps:

| Where | What |
| --- | --- |
| `~/.config/cosmic/io.github.prestonbrown.cosmic_ext_calendar/` | Settings |
| `~/.cache/io.github.prestonbrown.cosmic_ext_calendar/` | A copy of what the window last showed, event details and account names included, so there is something to show at once. Only you can read it. |
| `google-tasks.json` in the same folder | With **Show deadlines** on: ids, deadlines and page addresses of Google tasks, no titles. Removed when you switch it off. |
| `~/.local/share/io.github.prestonbrown.cosmic_ext_listastic/` | Fields a task list cannot store, such as a due time on a Google list. Shared with Listastic. |

The alert service keeps what it has shown and snoozed in `~/.local/state/cosmic-ext-alerts/`.

Log lines hold times, counts and error codes, never titles, places, notes or account names.

## What it connects to

Evolution Data Server, Online Accounts and the alert service, on this computer. Evolution Data Server talks to your
accounts; Calendar has no sign-in of its own. Video call links open in your browser.

Calendar itself asks Google in one case only: when **Show deadlines** is on for a Google account in Settings. It is off
at first. Then, about once an hour and when you refresh:

- It gets a sign-in token from Online Accounts, uses it for that question and does not store or log it.
- It sends the token and the id of each of the account's task lists to `tasks.googleapis.com`, and nothing else.
- It reads the ids, deadlines and page addresses of the open tasks. It changes nothing.

**Open in Google Tasks** opens the task's page, or Google Tasks, in your browser. The address holds no sign-in.

Calendar never sends mail. For a calendar whose server writes to guests, saving a change to an event with guests
makes the server write to them. Calendar says so before you do it: a line in the editor, a
question before a drag, a delete or an undo, and a line on the card before you accept or decline.

## Known limits

- Tried with test servers, and repeating events also on one Google account. Not tried with real Nextcloud, iCloud
  or Microsoft accounts. Keep a copy of calendars that matter.
- An event's guests can be set on a new event or one that does not repeat. An answer to an invitation covers the
  whole series.
- An event with guests cannot be moved to another calendar that writes to guests.
- On Google, a repeating event with changed days cannot be switched between timed and all-day. It stays as it was.
- While a repeating event is being saved, another device may show its changed days wrong for a moment.
- Moving all events a day later on Google can leave single days stored apart that look like the others.
- **This and following** with a new title keeps the old title on days you had changed. **All events** renames them.
- A change made elsewhere in the same second as your save may not be seen.
- **Restore**, offered when a save stops half way, is gone once you quit Calendar.
- Calendars cannot be created or subscribed to from the app.
- Quick add reads English. The app is in English only.

## Building

Needs a Rust toolchain (edition 2024), `just`, `pkg-config`, `libcurl4-openssl-dev`, `zlib1g-dev`,
`libwayland-dev` and `libxkbcommon-dev`. The alerts
package also needs `libglib2.0-dev` and the runtime libraries `libecal-2.0` and `libedataserver-1.2`.

```sh
cargo build --release
cargo test --workspace
(cd vendor/cosmic-ext-eds && just build-release)    # the alerts service
```

`just package` builds Calendar's `.deb`; `tools/check-deb-local.sh` builds and checks both packages in containers.
The window checks (`tools/*-check.sh`, `tools/screenshots.sh`) need `vdesk`, a headless desktop wrapper that is not
part of this repository.

`vendor/` holds code shared with other apps ([vendor/README.md](vendor/README.md)).

## License

The source is GPL-3.0-or-later. The built programs link GPL-3.0-only crates from libcosmic and the COSMIC panel, so
the binaries are distributed under GPL-3.0. [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md) lists everything
linked in. COSMIC is a trademark of System76, Inc.; this is an independent project.
