# Design

This file records what the code does.

## Data

- Everything comes from Evolution Data Server over D-Bus (`vendor/cosmic-ext-eds/eds-calendar`). The visible range, with
  a margin of one view on each side, is read again when the range changes, when EDS reports a change, and on Refresh.
- Each calendar and task list is read on its own thread and answered when it is there, so a slow server holds up only
  its own. An earlier answer for the same range is taken until the newer one arrives; answers for a range that was left,
  or from before a write, are dropped.
- A calendar's check box in the sidebar is the app's own setting (`hidden` in the config), not EDS's `Enabled` key,
  which would stop syncing for every program. Calendars EDS has disabled are not listed.
- Recurring events are expanded by `eds_calendar::recur` for the range read.
- An invitation (an organizer who is not the account's own address, and guests) cannot be dragged, and its editor shows
  its times and repeat as plain text; the title, place, notes, alerts and calendar stay editable.
- Times are shown in the computer's zone. All-day events keep their dates. Week and Day can show a second column of
  hours in a chosen zone, off unless switched on.

## Starting

Reading from EDS can take many seconds: a calendar or task list on a server answers only after connecting to it.
The window therefore keeps a copy of what it showed (`calendar_core::cache`, written with `eds_calendar::cache`): the sources, the events of the range
around today, and the tasks due in it or overdue, in `$XDG_CACHE_HOME/<app id>/shown.json`, readable by the user
alone, written on its own thread once reads have settled.

- The next start draws the copy before EDS answers. A missing, broken, other-format copy, or one older than 14 days,
  is ignored. Days outside the copy's range are empty until read.
- Each calendar and list is replaced by its real answer; one that is gone leaves when the source list arrives.
- Until then its events open and read, but cannot be changed, dragged, deleted or checked off. New events can still be
  added. Nothing says so: the controls are absent.
- Alerts, invitations and search do not read the copy.
- The panel applet reads the copy's events at start and never writes it. It shows each calendar as it answers
  (`calendar_core::feed`).
- A spinner beside the month title shows once loading has lasted 300 ms, until every calendar and list has answered or
  failed. Its place is kept while it is hidden. With no copy the empty grid shows with it.

## Views

- Week and Day: an all-day row (bars), then the hour grid with a now line on today. Overlapping events cascade, the
  later one starting a third of the way in. Events of 24 hours or more are bars in the all-day row.
- Year: twelve small months, a dot under each day with an event. A day opens in Day, a month's name in Month. Arrow
  keys move a day cursor, Enter opens it.
- Month: weeks as rows. Bars for all-day and multi-day events, one line for each timed event, "N more" when a day's
  own things do not fit, which opens that day.
- Rows (`calendar_core::rows`, for Month and the all-day row): bars and lines share one row height. Each day's lines
  fill the rows its own bars leave free, from the top, above a lower bar too. The count takes the day's lowest free
  row; a day whose rows are all bars hides its lowest bar for it. A week too low for any row counts beside the day
  number, so something hidden is always counted where it can be seen, and nothing is cut in half.
- Past events are dimmed. Repeating events carry a repeat mark, events with a video link a camera mark.
- Week start follows the locale (`LC_TIME`, `LC_ALL`, `LANG`) unless Settings overrides it.

## Search

Ctrl+F. Every word typed has to be in the title, place, notes or a guest's name or address, in calendars that are
shown. It reads five years back and two ahead on its own thread and connection, so typing and the views stay live.
The occurrences of a series that match alike are listed once, by the next one, or the last one when the series is
over. Upcoming matches come first, then earlier ones, at most 100. Choosing one opens its day (or week, when Week was
on show) with the event's card. Escape returns to where the window was.

## Changing times

Events are moved by dragging and resized by dragging the bottom edge, in 15 minute steps, with the same question for a
repeating event. Invitations and read-only calendars do neither. The editor changes times from the keyboard.

## Editor

- One labeled row per field: Title, Calendar, All day, Starts, Ends, Repeat, Alert, Location, Guests, Notes. The controls start
  on one left edge.
- Nothing moves while an event is edited. A part that does not apply (the time of an all-day event, the guests field of a
  calendar that cannot invite) leaves its room empty, and what is wrong with the fields is said beside the buttons.
- The dialog keeps one height, with room for a custom repeat and two alerts, so rows that appear do not move the
  buttons.
- In a window too low for the fields they scroll; the title and the buttons stay. A narrow window has each time under its
  date.
- The Tab key reaches the fields, date buttons, weekday toggles and buttons. libcosmic gives dropdowns and the All day
  switch no keyboard focus.
- A date button reads the date with its weekday and is as wide as the longest date. It opens a small month under it
  (`mini-month`, the same piece as the sidebar's): six weeks, today ringed, the field's day filled, the days from start to
  end shaded. Arrows move by day and week, Page Up and Page Down by month, Home or T to today, Enter chooses. Escape or a
  click outside closes the month alone, and the keyboard goes back to the date button.
- Notes are a text area: Enter breaks the line, Tab leaves it, Ctrl+Enter saves. Notes that were not edited are written
  back as stored, with their parameters; edited ones keep every line break.

## Repeat rules

- A rule is read by its parts, in any order and case (`calendar_core::repeat`). One that means a plain row of the
  dropdown selects it: "Weekly on Thursday" is the start's own weekday.
- A rule the Custom fields can say (`calendar_core::custom`) selects **Custom…** and fills them. Any other gets one more
  row in words, such as "Other monthly repeat", and is written back as stored.
- Words read like "Every 2 weeks on Tue and Thu until Mar 3"; the year is said only when it is not the start's. The card, search, quick add and the task card use the same words.
- The row that stands for the stored rule writes it back as it was. Moving a series to another day moves the weekday or
  day of the month its rule names. EDS stores rule parts in its own order.
- A new rule is offered for this and following or all events, never for one occurrence. For all events the series
  starts on the new rule's first day in the edited occurrence's rhythm. Skipped and moved days outside the new rule go.
- Weekdays and the last day are shown and typed in the viewer's dates, and written in the series'.
- A rule without a week start counts its weeks from Monday; only a new rule takes the person's.
- The question asks EDS what each answer would remove (`eds_calendar::lost`) and says it for the chosen one.
- An end date is the last second of that day in the series' time zone, stored in UTC; a plain date when all day.

## Alerts in the editor

- Alerts are display VALARMs relative to the start (`eds_calendar::alarm`). Rows left as they were write nothing, so a
  server's own alerts are not rewritten by an unrelated save.
- Email, sound, absolute, end-relative and repeating alarms are kept as stored and shown in words. The alert service
  shows display, sound and procedure alarms and drops email ones.

## Invitations

An invitation is an event organized by another address that has guests. The user's addresses are the one the
calendar reports and the account's name; the answer goes on the line of the one invited. The card has Accept, Maybe and Decline; the answer is the user's
PARTSTAT, written to every occurrence, and a calendar whose server does the scheduling (EDS capability
`save-schedules`) mails the organizer. The card says whether a reply is sent. Unanswered invitations are
outlined in the grid. The editor offers a guests field only for such a calendar. The sidebar counts the unanswered
ones from today two years ahead, a series once, and lists them in a drawer.

## Tasks

Tasks of the EDS task lists are drawn on their due day, and open ones also on today once they are overdue. Month and
Week give several overdue ones a single line that opens the day; Day lists them. They are checked off from the grid or
the applet the way Listastic does it. Quick add and a new event's editor can make a task instead. Fields a list cannot
store are kept in Listastic's `eds-extras.txt`. Another program writes it too, so a change here writes only what was
changed (`Extras::strip_change`), and a change of the file is put on the tasks shown within a second. A reminder made
offline gets its server's UID later; what is kept follows it (`reminders_core::waiting`).

A task's card has a Repeat menu in every list that can be written. A list that stores repeats gets the rule itself.
For one that does not, such as Google's, the series is kept in the extras file (`reminders_core::series`): while the
list holds no open copy of the task, an entry stands for the next one. Checking it off, or a finished copy arriving
from the server, moves it on. The entry is never written to a server or into the start copy, and it is laid over the
copy again at start. A change of the file by another program is seen within a second. An open copy with no time or
alert of its own takes the series'; neither is written to the server.

Google gives a task a deadline that EDS does not pass on. The Tasks API has it (tasks.list, `deadline.date`, since
December 2026) and accepts the tasks scope that Online Accounts signs in with, so `src/google.rs` asks for it, and for
each task's own page (`webViewLink`):

- Only for accounts switched on in Settings (`google_tasks`, empty at first), only open tasks, only their id, deadline
  and page. A read request; nothing is ever written.
- On a thread of its own. A list is asked for again after an hour, 15 minutes after no answer, 6 hours after a refusal;
  Refresh asks at once, but not twice in a minute. A failure changes nothing on the views and is only logged.
- The token comes from Online Accounts for each question and is used for that one. It goes into the request's header,
  to tasks.googleapis.com over TLS, through the system's libcurl; redirects are not followed.
- The answer is kept in `google-tasks.json` beside the start copy: dates, pages and ids, no titles. Switching the
  account off removes it.
- A page is opened only when it is on google.com. Without one the button opens Google Tasks.

`calendar_core::google` holds the rules. EDS names a list `gtasks::<Google's id>` in its source, and a task's UID is
Google's id. A day lists a task for its due, or else for its deadline, with a flag. `CALENDAR_GOOGLE_TASKS` names a
stand-in server for the check script, on this computer only.

The views also draw the dates an open repeating task comes to after its own, faded, with a circle that cannot be
checked; a click opens the task's card. The applet's list leaves them out.

`CALENDAR_DATE_ONLY=<list id>,…` is a test hook: those lists are taken for Google's, which store no repeat.

## Undo

One toast and Ctrl+Z take back the last delete, move, resize, saved series, check-off or quick add, or bring back an editor or
quick add closed with words in it. Undo pressed before the calendar has answered waits for the answer. What was changed
since is left alone, and a line says so.

A delete happens at once. It asks first only when the removal mails someone, or the event repeats.

A series is several writes (`eds_calendar::steps`): the changed days first, a chain of them from its far end, then the
places they left are removed, the series last. Between any two writes the calendar has every changed day the edit
keeps. Some servers drop or refuse a changed day whose place the series does not have, so when an edit gives days new
places, the stored series is written before them with those places as extra dates. An event with guests is not, since
each write can mail them, nor one that changes between all day and timed; there the new changed day is written before
the old one goes.

Google changes the changed days itself when a series is written (`eds_calendar::spread`). Another start puts each one
back to the time of its place and leaves its end, another length gives each that length, and another title, place or notes can go
over a day's own. A changed day that was taken away comes back, saying what the series says, once the series has its
place again. The event is read after that write, and every day that differs in no other way is written once more. A
day that only says what its series does counts as none, whoever made it.

A write of a put-back or an Undo that the server refuses with 409 or 412 is tried twice more, when the event is still
the same. One that stops half way offers Restore as long as every part of the event is the save's own.

Only a change with changed days is read back from the server (`eds_calendar::check`). A server can answer the write
and leave out a changed day; an event or a series without any has nothing to leave out, so it costs no request. The
comparison (`eds_calendar::held`) is of days: starts, lengths, and that every changed day with something of its own is
there. Titles, places, notes and alerts never fail a save, since servers store them their own way. While the server
holds something else it is asked again after 0.3, 1, 2 and 4 seconds, because its reads can be behind its writes. The
save is answered at the first look; meanwhile the worker goes on (`eds_calendar::pending`), reads show the plan, and
the next write of the same event waits for the end. A save that is not there after all is answered a second time, with
the error.

An edit that waits this way (`eds_calendar::inbox`) was made on the event as the save shows it. It makes the worker
look once more right away, which ends the wait when another device has clearly changed the event; a server that still
answers with the old event gets its full time, since that says nothing yet. When the save then fails or is taken back,
the edit is not written and fails as well. An Undo or a Restore is tried, since both look at what is there first.
Writes of other events and reads go on meanwhile. While a write itself runs, the worker starts no reads.

EDS keeps the text it sent when a server answers with an ETag, so its copy says nothing about the server; asking for a
day that does not exist makes it load the event anew. It does not when the calendar's ctag is the one it knows, so the
first look comes right after the last write, on the same connection.

An event without changed days is not read back after a write that was answered with an ETag. Without one EDS reads it
itself. When that shows the event as it was before the save, or as it was before an earlier one (`eds_calendar::past`),
the save waits like one with changed days: the views show it as written, and the next edit of the event is made once
the server shows it. When it never does, the save and the edits after it are not saved. A field that still has its old
value, or none, was not kept (`eds_calendar::kept`): the rest of the save stands, and the window names the field.
Anything else a server makes of a text is its own way of writing it.

Nothing is written over what someone else wrote. A save that failed or was not kept is taken back only when the
calendar holds the save's own work: the version (ETag) its last write got. The texts decide only where no version is
known (a local calendar) or the last write failed or was not answered, so that it may have been carried out: then they
have to be a state between the stored event and the plan, with every changed day. For that they are compared composed
(NFC), without HTML entities, and with an empty title equal to "(No title)"; anything unclear counts as someone
else's. Undo and Restore follow the same rule.

Changed days that are missing from any other version can have been left out by the server, or put back to the series on
another device. The save stands, and the window says how many are missing, with a Restore that adds those days to what
the server has then, and nothing else. When adding them would mail guests there is no Restore.

What is someone else's stays: nothing is written, the calendar is read again, and the window says that the event was
changed on the server. Every write of a put-back, a Restore or an Undo looks right before it at what is there, and
carries that version, so EDS sends If-Match and a server that has another one refuses. A normal save does not: the
person's edit wins, as in other calendars.

A server that does not answer the read-back, or asks for a password, leaves the save as answered, after one time limit.

A put-back is tried up to four times on a calendar opened anew. When that fails too, or an undo does, the window keeps
what was stored and shows "Not saved" with the event's title and Restore. The next save or delete of the event first
puts it back (`eds_calendar::half`), so nothing of the half change stays in it, and drops the offer; while the
calendar does not answer it fails, and the offer stays. An edit of an occurrence that only the half change made is
written to what is there and keeps the offer. A Restore that wrote everything and still does not find every day says
so once, and the offer goes. The copy is not written to disk: what is left in the calendar at any point has all days,
and a copy from an earlier day could overwrite later changes. A move to another calendar writes the whole event there,
with the edit, and checks it before it leaves the first one. When that removal is not answered, both calendars are
read again.

An edit of all events writes only the fields that differ from the event as it was opened. A changed day that is only
moved keeps its own length to itself.

The question of a repeating event asks EDS for the stored series (`Request::Preview`): what each answer would remove, and
the guests on days that are not loaded. A save whose answer shows guests has no undo.

## Dialogs

Escape closes the top thing and Enter presses the main button. A dialog with a field starts in it, any other on its
main button. A dialog keeps its size while what it says changes. A repeating event's question is titled with the event
and offers This event, This and following and All events as radio rows, moved by the arrows.

## Telling guests

Where the server does the scheduling, storing a change mails the guests, and removing an event mails a cancellation, or
a decline for an invitation. The app asks before a drag of an event with guests, showing the new time, and the delete and
repeating-event questions and the editor say who is told. An event with guests does not move into or out of such a calendar, since that
would cancel or repeat the invitations.

## Alerts

`cosmic-ext-alerts` shows them; the window starts it on COSMIC, where it alerts unless Settings says Evolution.
Choosing Evolution starts its notifier, and the choice is kept only if it starts; Settings shows whether it runs.
Nothing is asked: a question in passing is answered without being read. `--show-event SOURCE UID RID START` opens an event's card. Where the service cannot be
started, saving an event with an alert puts a line in the window that names the missing package.

## States

- First run: until a calendar comes from an account or a subscription, a local calendar holds an event, or
  "Use this computer only" is chosen.
- A calendar that cannot be read keeps its last events; a line over the view says so and offers "Try again".
- Below 600 wide the sidebar takes the window when shown, the view switch and tools go under the heading, and Month
  lines drop their times.

## Look

COSMIC theme tokens and the system font. The only colors that are not theme tokens are the calendars' own colors
and the palette they are picked from (`calendar_core::colors`), which are data. Text on a calendar color takes
whichever of the theme's two text colors has the higher contrast.

## Accounts

"Accounts…" (File menu and sidebar) runs `gnome-online-accounts-gtk`; when it is missing the app shows the command
that installs it, to copy. Nothing signs in to anything.

EDS answers reads from its saved copy while an account is broken, so `eds_calendar::health` says how each account is
doing, from Online Accounts, the source registry, EDS's error signals and NetworkManager:

- The bar is filled with the theme's warning color, and the sidebar mark has that color (the shared `account-bar`
  crate). Under the message it says what "Sign in…" opens, and for Google accounts that Google will name "GNOME".
  An account with a password of its own gets the bar without "Sign in…": it says to update the password where the
  account was added.
- Signed out: a bar over the views says what is affected (calendars show the saved copy; tasks are saved or missing)
  with "Sign in…", which opens Online Accounts. Close hides it for this run, until the account has worked again. The
  sidebar has a warning mark; its "Sign in…" link shows only while the account has no bar. The applet has a short
  line, and `cosmic-ext-alerts` posts one notification for each sign-out.
- Out of reach (offline included) and other errors: the warning mark only, with the reason on hover.

All of it goes away when the account works, and calendars and tasks are read again.

## Sidebar

Accounts, each with its calendars and then, under "Task lists", its task lists. The built-in task list of this
computer is left out while it is empty and another task list can take a task.

A row's color menu (right-click, or a button on hover and focus) opens inside the sidebar, under the row, so Tab and
screen readers reach it. The color is written to the source in EDS, which keeps it over the server's; a source that
refuses the write keeps the color in the app's settings.
