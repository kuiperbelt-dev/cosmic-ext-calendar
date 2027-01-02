# Calendar changelog

## 0.2.0 (2027-01-01)

- Open calendar files (.ics): drop one on the window, choose File > Open calendar file (Ctrl+O), or open it from
  your file manager. Calendar shows what is in it and adds only what you confirm, with Undo.
- Drag an event out of the window to give it to another app: as a calendar file, or as one line of text with its title
  and time. The file leaves out the notes, the guests, attachments and alerts.
- Drop text on a day to start a new event there. A time in the text, such as "1pm", becomes the event's time.

## 0.1.5 (2026-12-31)

- Checking a task off draws the check mark in its circle.

## 0.1.4 (2026-12-30)

- A time, repeat or flag you give a Google task in Listastic stays when you check the task off or take that back in
  Calendar while both are open.
- A Google task made while offline keeps its time and repeat once you are back online.
- The words of the notifications are ready for translation. English is the only language so far.

## 0.1.3 (2026-12-30)

- Security: an event in a shared calendar or an invitation could make the calendar service send a file of your
  computer to the server when you changed or answered it (CVE-2026-110777 in Evolution Data Server). Calendar leaves
  such attachments out.
- Buttons and spacing follow the density set in COSMIC.
- The search button at the top is shown whole.
- The applet's popup keeps its bottom buttons in view; what is between them and the month scrolls.
- Add alert in the event editor and Undo in the message at the bottom are buttons.
- Sign in in the sidebar and Undo check-off in the applet are buttons.

## 0.1.2 (2026-12-28)

- **+ New** is over the calendar now, beside **Today**.

## 0.1.1 (2026-12-28)

- A new application ID, `dev.kuiperbelt.Calendar`, and a new icon. Your settings, pin and applet stay.
- An alert has one snooze button, 10 minutes, instead of three.
- Settings, keyboard shortcuts, invitations and About stand beside the calendar where the window has room.
- A new sidebar, like those of our other apps.
- Search and **New** are in the header. **Search…** is in the Edit menu.
- The menus check mark the view on show and the sidebar.
- **Delete** is no longer red, since Undo brings things back.
- The second time zone's city search opens from its button.
- The first-run and empty screens are simpler.
- Past events are fainter than coming ones.
- About has a link to send feedback.
- Tasks show their titles in every view.
- Overlapping events can be read: blocks are solid, and those that start close together stand side by side.
- In Month, click a day for a new event, or its number to open it. Arrow keys and Enter work there too.
- A full day in Month lists events first, then open tasks, then finished ones.
- **New** works on the first screen too.
- New events go to the calendar used last, and the first one to your account, not to this computer.
- New events with a time alert 15 minutes before. Change it in quick add, the editor or Settings.
- Checking off or deleting a task no longer flickers back for a moment.
- Typing an afternoon start time, such as 3pm, no longer puts the end before it.
- Adding something for another week says where it went, with **Show**.
- In the panel popup, an event opens its card in Calendar, and a day of the month opens that day.
- The panel popup lists events first; several overdue tasks are one row.
- Deleting or moving a repeating event asks what it is about to do, and **Delete** is gray there.
- Ctrl+↓ and Ctrl+↑ start at the event nearest to now, and scroll to it.
- Right-click an event to edit, duplicate or delete it.
- The first time, the heading says that the calendars are still being fetched.
- The line about missing alerts has a **Download** button.
- Narrow event blocks show their title over several lines instead of icons and "…".
- The View menu writes arrow keys as arrows, and the event keys have a group of their own.
- In Day view the small month marks the day, not its whole week.
- Picking a day in a narrow window’s sidebar opens it in the morning, not at midnight.
- After opening a search result, Escape closes its card, and Escape again goes back to the results.
- On Fedora, the command offered for installing Online Accounts uses dnf, not apt.
- Messages in plain words.

## 0.1.0 (2026-12-26)

The first version.

- Day, Week, Month and Year views, search, and a second time zone.
- The calendars and task lists of your Google, Microsoft, Nextcloud and other online accounts, and local ones.
- Make, edit, move, resize and delete events, with undo.
- Repeating events: change one day, this and following, or all of them.
- Says when a calendar's server did not keep a change, or only a part of it.
- Quick add from one typed line, such as "lunch friday 12:30 at Cafe".
- Accept, maybe or decline invitations. Invite guests where the calendar's server can.
- Tasks on their due day, with a circle to check them off. Delete one with a right click or the Delete key, with Undo.
- Deadlines of Google tasks, when switched on in Settings, and a button that opens a task in Google Tasks.
- Change the color of a calendar or task list.
- A panel applet with the month, the next event, and today's and tomorrow's events.
- Alerts as COSMIC notifications, with `cosmic-ext-alerts`.
- Says when an online account needs you to sign in again.
- Packages for Ubuntu 24.04 and Debian 13.
