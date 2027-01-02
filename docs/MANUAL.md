# Calendar manual

Calendar shows the calendars and task lists of your computer and your online accounts. For installing and building,
see the [README](../README.md).

## Contents

- [Adding accounts](#adding-accounts)
- [The window](#the-window)
- [Making events](#making-events)
- [Opening calendar files](#opening-calendar-files)
- [Changing and deleting events](#changing-and-deleting-events)
- [Undo](#undo)
- [Invitations](#invitations)
- [Colors](#colors)
- [Tasks](#tasks)
- [Alerts](#alerts)
- [Search](#search)
- [Settings](#settings)
- [The panel applet](#the-panel-applet)
- [Keyboard reference](#keyboard-reference)
- [Command line](#command-line)
- [Troubleshooting](#troubleshooting)

## Adding accounts

Online calendars come from GNOME Online Accounts. Press **Accounts…** in the sidebar or the File menu, and sign in
there. The account's calendars appear in the sidebar. If Calendar says Online Accounts is not installed, install the
`gnome-online-accounts-gtk` package.

Calendars on this computer need no account. Birthdays come from your contacts. Calendars you subscribed to in another
program, such as Evolution, appear too.

The first time, if there is nothing to show yet, Calendar offers **Accounts…** or **Use this computer only**.

## The window

![Week view](images/week.png)

Switch between **Day**, **Week**, **Month** and **Year** at the top. The arrows move back and forward, and **Today**
returns to today.

The sidebar lists each account's calendars, then its task lists. Click one to hide or show it. This only changes what
Calendar draws. The task list of this computer appears once it holds a task, or when it is the only one. A lock marks a
calendar you cannot change. A warning mark beside a calendar means it could not be read; beside an account, point at it
for the reason.

Click an event to see its details: time, place, video link with **Join**, guests and their answers, alerts and notes.

![Month view](images/month.png)

In Month, click the empty part of a day for a new event there, or its number to open the day. A day that holds more
than fits says how many **more** there are; click that to open the day too. In Year, a dot marks a day with events; click a day to open it.

![Year view](images/year.png)

## Making events

**Quick add.** Press **New** or Ctrl+N and type one line. Calendar shows what it read before you save.

![Quick add](images/quick-add.png)

| You type | It reads |
| --- | --- |
| `today`, `tomorrow`, `friday`, `next week`, `dec 31`, `12/31`, `in 3 days` | the date |
| `9am`, `12:30`, `noon`, `1-2pm`, `from 1 to 2` | the time |
| `for 90 minutes` | the length |
| `every day`, `every monday`, `every 2 days` | a repeating event |
| `at Cafe`, `@Cafe` | the place |
| `#work` | the calendar or list whose name starts so |

Dates typed as numbers, such as `3/4`, are read in the order of your region.

Press Enter to add. Press **Details** or Ctrl+Enter to finish in the full editor.

**From another app.** Drop text on a day in Day, Week or Month. The new event's editor opens with the text as its
title; add it or cancel it. A time in the text, such as `Lunch with Anna 1pm`, sets the time. The day is the one you
drop on. Text of more than one line goes into the notes. A dropped calendar file is opened, see
[Opening calendar files](#opening-calendar-files).

**On the grid.** In Day or Week, click an empty slot for an hour, or drag down for longer. Click the all-day row for an
all-day event. Type a title, then press Enter.

![Event editor](images/editor.png)

The editor has a guests field when the calendar's server can send invitations. With guests, the button reads
**Add and invite** or **Save and tell guests**. The server mails them.

**A task instead.** Choose **Task** in quick add or in the new-event editor. Lines starting with `task`, `todo` or
`remind me to` are tasks already. A task with no date in its words is due at the time you chose on the grid. `!`, `!!`
and `!!!` set the priority.

## Repeating and alerts

**Repeat** in the editor offers the common choices and **Custom…**:

- **Every** so many days, weeks, months or years.
- For weeks, the weekdays. The event's own day is always on.
- For months, the day number, or the weekday such as the second or last Thursday.
- **Stops** never, on a date, or after a number of times. The date starts at a later repeat and follows the rule until you
  pick one.

A repeat made in another app that these cannot show stays as it is until you pick something else.

**Alert** takes None, a time before the start, or **Custom…** with a number and a unit. **Add alert** gives an event up
to five. All-day events alert at 9 AM on the day, the day before or a week before.

A new event with a time alerts 15 minutes before; an all-day one has no alert. Quick add shows the alert, and you can
change it there. **Alert for new events** in Settings sets another time or None.

A new event goes to the calendar you added to last. The first one goes to a calendar of an online account.
Calendars kept only on this computer say **(this computer)**.

Saving an event without touching its alerts leaves them as stored, including those that
cannot be changed here, such as email or sound alerts. These are listed in words.

## Opening calendar files

Calendar reads `.ics` files, such as the one with a booking or an invitation.

- Drop the file on the window, choose **File > Open calendar file…** (Ctrl+O), or open it from your file manager.
- Calendar shows what is in it. Nothing is saved until you press **Add**. For several events, untick the ones to
  leave out.
- An event that is already in the chosen calendar is not added again or updated.
- An invitation is added without its guests. Nobody gets an answer.
- Alerts, attachments and links in the file are left out. Timed events get your alert for new events.
- Tasks are left out. A file may hold 2,000 events and 5 MB at most.
- **Undo** removes what was just added.

![The question about a calendar file](images/import.png)

## Changing and deleting events

- Press **Edit** on an event's card, or Ctrl+E.
- Drag an event in Day or Week to move it. Drag its bottom edge to change when it ends. Times snap to 15 minutes.
- Drag all-day events, and events in Month, to another day.
- Drag an event out of the window to give it to another app. A file manager gets a file such as `Dentist.ics`, a
  text field gets `Dentist (Mar 9, 11:00 AM)`. The file holds the title, times, place, repeat rule, color and
  categories, never the notes, guests, attachments or alerts. A repeating event goes with its repeat. The event
  stays in your calendar.
- Press **Delete** on the card, or the Delete key.

For a repeating event, Calendar asks whether you mean **This event**, **This and following** or **All events**. A new
repeat rule applies to **This and following** or **All events** only. Skipped and moved days that the new rule still has
stay as they were.

Before you save, Calendar says what else would go:

- **2 changed events will be removed:** events you changed on days the repeat no longer has.
- **Last one: Mar 11, 2026:** the repeat now ends before the event you are editing. **After … times** counts from the
  first event of the series.

Moving a repeating event to another calendar moves **All events**. With a new repeat rule, Calendar asks first and says
what would go.

With **All events**, only what you changed is written: a title of its own on one day stays with that day.

- **Not saved: Practice:** the calendar stopped answering in the middle of a change to that event. Press **Restore** to
  put it back as it was. The line stays until that works, you save or delete the event, or you quit Calendar. Your next
  change to the event starts from what it was before. An event that was changed elsewhere since is left as it is.
- **Not saved. The calendar did not keep the change:** the server left out part of it, so the event is back as it was.
  What you changed in the same event in the seconds after is not saved either.
- **The calendar did not keep all of Practice. Missing: notes:** the rest of the change is saved.
  **Undo**, where the bar has it, takes it back.
- **Practice was changed on the server:** the event looks different there from what you saved, such as when your phone
  changed it at the same moment. Calendar shows what the server has and writes nothing more.
- **1 changed day of Practice is missing on the server:** the event was saved, but not that day. Another device may have
  reset it, or the server left it out. **Restore** adds it again; **Close** leaves it as it is.
- **Moved. The old copy may still be in Work:** that calendar did not answer. Look there, and delete the old copy if it
  is still shown.

Some calendars' servers write to guests. There, Calendar says so before you move, resize, change or delete an event
with guests, and such an event cannot go to another calendar.

Invitations from others and events in locked calendars cannot be moved by dragging. In an invitation, you can change the title,
place and notes, but not the time. Deleting one tells the organizer that you decline, when the calendar's server writes
to people.

## Undo

After you delete, move or resize an event, save a repeating one, check off or delete a task, or quick add something, a bar offers
**Undo** for 8 seconds. Ctrl+Z does the same. It takes back the last of these. A save that told guests and
invitation answers have no undo, and neither has a save of an event that does not repeat.

If an event or task was changed elsewhere in the meantime, it is left as it is and Calendar says so. 
When taking a change back would tell people again, Calendar asks first:

- **Undo and tell guests** (or **the organizer**) takes it back; the calendar's server writes to them.
- **Keep the change** sends nothing. The bar stays for another 8 seconds.

There is no way to take such a change back without telling them.

## Invitations

An invitation you have not answered is drawn as an outline. The sidebar's **Invitations** row shows how many are
waiting and lists them; it is hidden when there are none.

![Invitations](images/invitations.png)

Open one and press **Accept**, **Maybe** or **Decline**. The card says whether the organizer is told. For a repeating
event, one answer covers the whole series.

![An invitation](images/invitation.png)

Some calendars cannot send replies. The card then says your answer is only saved; tell the organizer yourself.

## Colors

Right-click a calendar or task list in the sidebar, or point at it and press the **⋮** button. Pick a color, or choose
**Custom…** to mix your own and press **Use this color**. Escape closes the menu. With the keyboard, Tab to the **⋮**
button, press Enter, and Tab to a color.

The color changes at once, in the panel applet too, and Evolution shows it as well. It stays on this computer: the
account's server and your other devices keep their own color.

![The color menu](images/colors.png)

## Tasks

Tasks with a due date appear on their day: at their time, or in the all-day row. Open overdue tasks also show on today.

- Click the circle to check a task off. A repeating task moves to its next date.
- Click the title for details and **Open in Listastic**.
- Right-click a task and choose **Delete**, or press **Delete** in its details or on the keyboard. **Edit > Delete**
  does the same for the task you last opened. Its subtasks go with it. **Undo** brings them back.
- Deleting one date of a repeat kept on this computer ends the repeat.
- A Google task also has **Open in Google Tasks**, which opens it in your browser.
- **Show tasks** turns all tasks off. **Show completed tasks** is in the View menu.

- Set **Repeat** in a task's details, also on a finished task. Coming dates show faded and cannot be checked off.

To edit anything else or manage task lists, use Listastic, the reminders app.

**Google deadlines.** Turn on **Show deadlines** for the account in Settings.

- A flag marks a task on the day of its deadline.
- A passed deadline shows on today, like an overdue task.
- Deadlines are read about once an hour. **Refresh** reads them now.
- They can be changed in Google Tasks only.
- Calendar asks Google for them itself. Your sign-in is not stored.
- While the switch is off, **Open in Google Tasks** opens Google Tasks, not the task.

**Repeating Google tasks.** Google does not share a task's repeat with other apps.

- Set **Repeat** on the task here. It is kept on this computer.
- The next one shows until Google sends its own.
- Checking it off, here or in Google, moves it to the following date.
- A time and alert set in Listastic stay with it from one date to the next.

## Alerts

Alerts for events and tasks come from `cosmic-ext-alerts`, a separate package on Calendar's
[releases page](https://github.com/kuiperbelt-dev/cosmic-ext-calendar/releases). On COSMIC, Calendar starts it, and alerts
come as **COSMIC** notifications, which you can open, snooze or dismiss. Settings says whether alerts are on. Without the package, Calendar shows no alerts of its own.

To use **Evolution**'s reminders window instead, choose it under **Show alerts with** in Settings. Calendar starts
Evolution's reminders at once. If they cannot be started, COSMIC notifications stay. Settings shows whether they are
running, with **Start** when they are not.

## Search

Press Ctrl+F or the magnifier in the header, or choose **Search…** in the Edit menu, and type. Every word must appear in the title, place, notes or a guest's name or address. Search covers
five years back and two years ahead in the calendars that are shown. Choose a result to open it.

![Search](images/search.png)

## Settings

Press Ctrl+comma.

- **The week starts on**: your language's default, or a day you choose.
- **Show alerts with**: see [Alerts](#alerts).
- Times follow the 12 or 24-hour choice of COSMIC's own clock (**Date and time** in COSMIC Settings), or your region without it.
- **Second time zone**: a second column of hours in Day and Week. Press the button beside it and search for a city.

![Settings](images/settings.png)

## The panel applet

Add **Calendar** to the panel in COSMIC Settings. It runs beside COSMIC's own clock.

![Applet](images/applet.png)

- The popup shows the month, the next event with **Join** for a video call, and today and tomorrow.
- A dot next to the panel clock means an event starts within 15 minutes.
- Click a task's circle to check it off. **Undo check-off** stays for 8 seconds.
- **Open Calendar** opens the window. **Date and time** opens COSMIC's settings for the clock.

## Keyboard reference

Ctrl+? shows this list in the app.

| Key | Does |
| --- | --- |
| Ctrl+1, 2, 3, 4 | Day, Week, Month, Year |
| Ctrl+T | Go to today |
| Page Up, Page Down, Ctrl+Left, Ctrl+Right | Previous, next |
| Arrow keys | Move the day in Month and Year; move through search results |
| Ctrl+N | Quick add |
| Ctrl+Enter | From quick add, open the editor |
| Ctrl+O | Open a calendar file |
| Ctrl+Up, Ctrl+Down | Previous, next event |
| Enter | Open the event or day |
| Ctrl+E | Edit |
| Delete | Delete |
| Ctrl+Z | Undo |
| Ctrl+F | Search |
| Ctrl+R | Read the calendars again |
| F9 | Show or hide the sidebar |
| Ctrl+comma | Settings |
| Ctrl+? | Keyboard shortcuts |
| Escape | Close what is open |
| Ctrl+W, Ctrl+Q | Close the window, quit |

## Command line

- `cosmic-ext-calendar` opens the window, or raises the one that is open.
- `cosmic-ext-calendar --version` and `--help`.
- `cosmic-ext-calendar FILE.ics` opens calendar files.
- `cosmic-ext-calendar --show-day 2027-03-10` opens one day.
- `cosmic-ext-calendar --show-event SOURCE UID RID START` opens one event. Alerts use it.

## Troubleshooting

**"Your calendars can’t be opened".** Install the `evolution-data-server` package, then try again.

**A calendar is missing.** Check that calendars are switched on for the account in Online Accounts, then press Ctrl+R.

**"Sign in to … again".** The account's sign-in ran out, or the system lost it. Until you sign in, Calendar shows
the events and tasks it saved last, and tasks can be missing. Press **Sign in…**: in Online Accounts, select the
account and choose **Sign In**. Your browser follows. For a Google account, Google shows this app as "GNOME", which is
expected. **Close** hides the bar; the mark in the sidebar stays, with its own **Sign in…** under the account's name.
The panel applet says the same, and `cosmic-ext-alerts` sends one notification.

![The bar and sidebar of a signed-out account](images/signed-out.png)

**A warning mark beside an account.** Point at it. An account that can't be reached, for example without a network,
catches up by itself.

**No alerts.** Install `cosmic-ext-alerts`, then check **Alerts** in Settings. Without it, a line says so when you save
an event with an alert.

**"Listastic is not installed".** Install `cosmic-ext-listastic`.

What Calendar cannot do yet is listed under [Known limits](../README.md#known-limits).
