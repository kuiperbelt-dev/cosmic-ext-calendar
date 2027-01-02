<img src="https://raw.githubusercontent.com/kuiperbelt-dev/cosmic-ext-calendar/main/res/dev.kuiperbelt.Calendar.svg" alt="" width="96" align="right">

# Calendar

Your Google, Microsoft and Nextcloud calendars and tasks in one place, in a window and in the panel. Answer invitations and get alerts without opening a browser.

[Manual](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/blob/main/docs/MANUAL.md) · [kuiperbelt.dev/calendar](https://kuiperbelt.dev/calendar/) · [What's new](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/blob/main/CHANGELOG.md)

![Week view](https://raw.githubusercontent.com/kuiperbelt-dev/cosmic-ext-calendar/main/docs/images/week.png)

Drag events around on the week to move them. Your tasks show on the day they're due, and a clock for the panel tells you what's next. You don't need an account. Calendars can stay on this computer.

Open a calendar file (`.ics`) from a booking or an invitation and see what is in it before you add it. Drag an event out to give it to another app, or drop text on a day to start an event from it.

## Install

For Pop!_OS, Ubuntu 24.04 or newer, Debian 13, and Fedora 44 and 45, on 64-bit Intel and AMD processors. Calendar is made for COSMIC. `cosmic-ext-alerts` is what shows the notifications.

On Pop!_OS, Ubuntu and Debian, add my package source once, and you get updates with the rest of your system:

```sh
wget https://apt.kuiperbelt.dev/kuiperbelt-archive.deb
sudo apt install ./kuiperbelt-archive.deb
sudo apt update
sudo apt install cosmic-ext-calendar cosmic-ext-alerts
```

After that all my apps are in COSMIC Store too.

On Fedora:

```sh
sudo curl -Lo /etc/yum.repos.d/kuiperbelt.repo \
  https://dnf.kuiperbelt.dev/kuiperbelt.repo
sudo dnf install cosmic-ext-calendar cosmic-ext-alerts
```

To install without the package source, download both `.deb` files from the [releases page](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/releases), open a terminal in that folder and run `sudo apt install ./cosmic-ext-calendar_*_amd64.deb ./cosmic-ext-alerts_*_amd64.deb`. The Fedora `.rpm` is on the same page.

To edit tasks and task lists, install [Listastic](https://github.com/kuiperbelt-dev/cosmic-ext-listastic). In Calendar you can check them off or delete them.

## First steps

Click **Accounts…** and sign in to your account, or choose **Use this computer only**. Then press Ctrl+N and type an event on one line, like `meeting friday 12:30 to 1:30 at Office`. You see what it understood before you save.

For the clock, open COSMIC Settings, go to Desktop, Panel, Configure panel applets, click **Add applet** and pick **Calendar**.

| Key | Does |
|---|---|
| Ctrl+1 to Ctrl+4 | Day, week, month, year |
| Ctrl+T | Today |
| Ctrl+E | Edit the event |
| Ctrl+F | Search |
| Ctrl+Z | Undo |
| Ctrl+? | All keys |

## Known limits

- It's tested with Google. Real Nextcloud, iCloud and Microsoft accounts haven't been tried yet. Keep a copy of calendars that matter.
- You can't create a calendar or subscribe to one from the app.
- You can't change the guests of a repeating event. Your answer to an invitation covers the whole series.
- An event with guests can't be moved to another calendar that writes to guests.
- On Google, a repeating event with changed days can't be switched between timed and all-day.
- Quick add reads English only, and the app is in English.

## Privacy and files

Calendar doesn't collect anything. Your events are kept and synced by Evolution Data Server, a part of the system that other apps use too, and it talks to your accounts. Calendar never sees your password.

There is one exception. If you switch on **Show deadlines** for a Google account in the settings, Calendar asks Google for the deadlines of your tasks itself, about once an hour. It sends the sign-in it gets from Online Accounts and the ids of your task lists, stores neither the sign-in nor any titles, and changes nothing.

Calendar never sends mail. Some servers write to the guests when you change an event, and Calendar tells you before you do it.

| Where | What |
|---|---|
| `~/.config/cosmic/dev.kuiperbelt.Calendar/` | Settings |
| `~/.cache/dev.kuiperbelt.Calendar/` | A copy of what the window showed last, with event details and account names, so it has something to show at once. Only you can read it |
| `~/.local/share/dev.kuiperbelt.Listastic/` | What a task list can't store, shared with Listastic |
| `~/.local/state/cosmic-ext-alerts/` | Which alerts were shown or snoozed |

## Build it yourself

You need a current stable [Rust](https://rustup.rs) and these packages:

```sh
sudo apt install build-essential just pkg-config libcurl4-openssl-dev zlib1g-dev libxkbcommon-dev \
  libwayland-dev libglib2.0-dev libecal-2.0-3 libedataserver-1.2-27t64
git clone https://github.com/kuiperbelt-dev/cosmic-ext-calendar
cd cosmic-ext-calendar
just build-release
sudo just install
(cd vendor/cosmic-ext-eds && just build-release && sudo just install)
```

The last line builds the notifications. [vendor/README.md](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/blob/main/vendor/README.md) says where the code shared with other apps comes from.

## Feedback and contributing

My apps don't phone home, so I only know what you tell me. What broke, what's missing, what gets on your nerves? [Send feedback](https://kuiperbelt.dev/feedback/) or open an [issue](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/issues). Tell me if you like something, too.

If you like to tinker, it's all here. Take Calendar apart, build your own version, send me a pull request. [docs/DESIGN.md](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/blob/main/docs/DESIGN.md) explains how it works inside.

## License

[GPL-3.0-or-later](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/blob/main/LICENSE). The package includes some GPL-3.0-only code from COSMIC, so the package as a whole is GPL-3.0. [THIRD-PARTY-LICENSES.md](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/blob/main/THIRD-PARTY-LICENSES.md) lists everything built into it.

COSMIC is a trademark of System76, Inc. Calendar is an independent project and is not affiliated with or endorsed by System76.

This project was written with substantial help from AI coding tools, and reviewed and tested by a human.
