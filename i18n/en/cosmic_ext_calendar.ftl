app-title = Calendar



menu-file = File
menu-edit = Edit
menu-view = View
menu-accounts = Accounts…
menu-close = Close window
menu-quit = Quit
menu-today = Go to today
menu-previous = Previous
menu-next = Next
menu-refresh = Refresh
menu-sidebar = Show sidebar
menu-day = Day
menu-week = Week
menu-month = Month
menu-year = Year
menu-settings = Settings…

today = Today
previous = Previous
next = Next
add-account = Accounts…
all-day = all day
on-this-computer = On this computer
calendar-here = { $name } (this computer)
calendar-read-only = Read only
calendar-subscribed = subscribed
calendar-from-contacts = from Contacts
calendar-failed = Could not read this calendar
more = { $count } more
week-number = Week { $week }

untitled = (No title)
repeats = Repeats
video-call = Video call
join = Join
map = Map
invited = { $count } invited
organizer = organizer
reply-accepted = yes
reply-declined = declined
reply-tentative = maybe
reply-waiting = waiting
alert-none = None
alert-at-start = At start
alert-minutes = { $count ->
    [one] 1 minute before
   *[other] { $count } minutes before
}
alert-hours = { $count ->
    [one] 1 hour before
   *[other] { $count } hours before
}
alert-days = { $count ->
    [one] 1 day before
   *[other] { $count } days before
}
alert-weeks = { $count ->
    [one] 1 week before
   *[other] { $count } weeks before
}
alert-after = { $count } minutes after the start
alert-on-day = On the day at { $time }
alert-morning = { $when } at { $time }
alert-at-end = At the end
alert-before-end = { $count } minutes before the end
alert-after-end = { $count } minutes after the end
alert-at = At { $when }
alert-email = { $when }, by email
alert-sound = { $when }, with sound
alert-other = { $when }, another kind
alert-repeats = { $when }, repeating
unit-minutes-before = { $count ->
    [one] minute before
   *[other] minutes before
}
unit-hours-before = { $count ->
    [one] hour before
   *[other] hours before
}
unit-days-before = { $count ->
    [one] day before
   *[other] days before
}
unit-weeks-before = { $count ->
    [one] week before
   *[other] weeks before
}
unit-days-morning = { $count ->
    [one] day before at { $time }
   *[other] days before at { $time }
}
unit-weeks-morning = { $count ->
    [one] week before at { $time }
   *[other] weeks before at { $time }
}
editor-alert = Alert
editor-alert-add = Add alert
editor-every = Every
editor-on = On
editor-stops = Stops
ends-never = Never
ends-on = On a date
ends-after = After
ends-times = times
every-days = { $count ->
    [one] day
   *[other] days
}
every-weeks = { $count ->
    [one] week
   *[other] weeks
}
every-months = { $count ->
    [one] month
   *[other] months
}
every-years = { $count ->
    [one] year
   *[other] years
}
month-on-day = On day { $day }
month-on-nth = On the { $nth } { $day }
repeat-custom-row = Custom…
repeat-other = Other repeat
repeat-other-daily = Other daily repeat
repeat-other-weekly = Other weekly repeat
repeat-other-monthly = Other monthly repeat
repeat-other-yearly = Other yearly repeat
repeat-and = { $first } and { $last }
repeat-day-month = { $month } { $day }
form-repeat-every = Every: a number from 1 to 999
form-repeat-times = Times: a number from 1 to 999
form-repeat-until = Can't read the repeat's last day
form-repeat-before = The repeat ends before it starts
form-alert = Alert: a number from 0 to 999
canceled = Canceled
tentative = Tentative
all-day-date = { $weekday }, { $month } { $day }
all-day-range = { $first } to { $last }
date-time = { $date }, { $time }
close = Close

unavailable-title = Your calendars can’t be opened
unavailable-body = Your accounts did not answer. Try again.
unavailable-not-installed = A part is missing. Install the “evolution-data-server” package, then try again.
no-calendars-title = No calendars yet
no-calendars-body = Add an account to see its calendars.
loading = Loading

accounts-missing-title = Online Accounts isn't installed
accounts-missing-body = Copy this command, paste it into Terminal and press Enter. Then try again.

settings-title = Settings
settings-week = Week
settings-week-start = The week starts on
week-start-locale = Automatic
week-start-sunday = Sunday
week-start-monday = Monday
week-start-saturday = Saturday

menu-new-event = New event
menu-open-file = Open calendar file…
new = New
new-tip = New (Ctrl+N)
search-tip = Search… (Ctrl+F)
menu-focus-next = Next event
menu-focus-previous = Previous event
new-event = New event
edit = Edit
delete = Delete
cancel = Cancel
save = Save
add = Add
editor-new-title = New event
editor-edit-title = Edit event
editor-title = Title
editor-calendar = Calendar
editor-all-day = All day
editor-starts = Starts
editor-ends = Ends
editor-date-text = { $weekday }, { $month } { $day }, { $year }
editor-repeat = Repeat
editor-location = Location
editor-notes = Notes
repeat-never = Never
repeat-daily = Daily
repeat-weekdays = Weekdays
repeat-weekly = Weekly on { $day }
repeat-monthly = Monthly
repeat-yearly = Yearly
repeat-custom = Custom
repeat-short-weekly = Weekly
repeat-every-days = Every { $count } days
repeat-every-weeks = Every { $count } weeks on { $days }
repeat-every-months = Every { $count } months
repeat-month-day = Monthly on day { $day }
repeat-every-months-day = Every { $count } months on day { $day }
repeat-month-last = Monthly on the last day
repeat-every-months-last = Every { $count } months on the last day
repeat-month-nth = Monthly on the { $nth } { $day }
repeat-every-months-nth = Every { $count } months on the { $nth } { $day }
repeat-every-years = Every { $count } years
repeat-first = first
repeat-second = second
repeat-third = third
repeat-fourth = fourth
repeat-fifth = fifth
repeat-last = last
repeat-until = { $rule } until { $date }
repeat-date = { $month } { $day }, { $year }
repeat-times = { $count ->
    [one] { $rule }, once
   *[other] { $rule }, { $count } times
}
form-start-date = Can't read the start date
form-start-time = Can't read the start time
form-end-date = Can't read the end date
form-end-time = Can't read the end time
form-end-before-start = Ends before it starts
scope-removes = { $count ->
    [one] 1 changed event will be removed
   *[other] { $count } changed events will be removed
}
scope-last = Last one: { $date }
scope-this = This event
scope-all = All events
scope-delete-title = Delete { $name }?
scope-move-title = Move { $name }?
scope-resize-title = Change { $name }?
scope-save-title = Save { $name }?
delete-title = Delete this event?
write-failed = Could not save the change. The calendar may be read-only.
not-kept = Not saved. The calendar did not keep the change.
days-missing = { $count ->
    [one] 1 changed day of { $event } is missing on the server.
   *[other] { $count } changed days of { $event } are missing on the server.
}
partly-kept = The calendar did not keep all of { $event }. Missing: { $fields }.
kept-not-title = title
kept-not-place = place
kept-not-notes = notes
kept-not-alerts = alerts
kept-not-time = date and time
changed-there = { $event } was changed on the server.
not-removed = Not deleted. The event is still in the calendar.
copy-left = Moved. The old copy may still be in { $calendar }.
half-written = Not saved: { $event }
half-written-restore = Restore
restore-changed = Not restored. The event has changed since.
restore-not-kept = Not restored. The calendar did not keep the change.
move-guests = An event with guests stays in its calendar.
read-only-note = This calendar is read-only.
no-writable-calendar = No calendar can take new events.
scope-following = This and following
deleted = Event deleted
task-deleted = Task deleted
organized-by = Organized by { $name }
applet-undo-check = Undo check-off
invitations = Invitations
invitations-none = No invitations are waiting for an answer.
answer-accept = Accept
answer-maybe = Maybe
answer-decline = Decline
answer-sent = The organizer is told your answer.
answer-sent-series = Your reply applies to the whole series.
answer-cannot-send = Replies can’t be sent from this calendar
answer-not-sent = Saved, but not sent. This calendar can’t send replies.
answer-not-sent-series = Saved for the whole series, but not sent. This calendar can’t send replies.
guests-move-title = Move this event?
guests-resize-title = Change this event's length?
guests-save = Change and tell guests
undo-title = Undo this change?
undo-tell-guests = Undo and tell guests
undo-tell-organizer = Undo and tell the organizer
undo-keep = Keep the change
undo-note-guests = Undo sends guests another update.
undo-note-invite = Undo sends guests a new invitation.
undo-note-organizer = Undo sends your reply to the organizer again.
add-and-invite = Add and invite
save-and-invite = Save and invite
save-and-tell = Save and tell guests
told-new-guests = Guests will be invited
told-guests = Guests will be notified
told-organizer-removed = The organizer will be told you declined
editor-guests = Guests
form-guests = Not an email address: { $address }
event-gone = That event is no longer in the calendar.
alerts-cosmic-long = COSMIC notifications
alerts-evolution-long = Evolution's reminders window
settings-alerts = Alerts
settings-alerts-from = Show alerts with
settings-new-alert = Alert for new events
alerts-missing = Alerts need one more part, { $package }.
alerts-download = Download
alerts-not-cosmic = Alerts use the reminders of Evolution (GNOME’s mail and calendar app) on this desktop.
alerts-starting = Starting…
alerts-on-cosmic = Alerts also appear when Calendar is closed.
alerts-on-evolution = Alerts open in the reminders window of Evolution, GNOME’s mail and calendar app.
alerts-on-now-only = Evolution’s reminders are turned off in your startup applications. Alerts stop when you log out.
alerts-off = Alerts are off. Evolution’s reminders are not running.
alerts-off-here = Evolution’s reminders are not running.
alerts-instead = Evolution’s reminders are running and show the alerts.
alerts-start = Start
alerts-not-started = Evolution’s reminders could not be started. Using COSMIC.
alerts-not-started-off = Evolution’s reminders could not be started.
first-run-local-chosen = To add accounts later, use the File menu.
task-google-repeats = Repeating Google tasks may be missing here.
color-of = Color of { $name }
color-current = { $name }, current color
color-custom = Custom…
color-use = Use this color
color-recent = Recent colors
color-copy = Copy
color-copied = Copied
color-hex = Hex
color-rgb = RGB
color-red = Red
color-pink = Pink
color-orange = Orange
color-yellow = Yellow
color-light-green = Light green
color-green = Green
color-blue = Blue
color-indigo = Indigo
color-lavender = Lavender
color-purple = Purple
color-brown = Brown
color-gray = Gray
saved = Event saved
moved = Event moved
resized = Event resized
undo-changed = Not undone. The event has changed since.
undo-task-changed = Not undone. The task has changed since.
task-changed = Not saved. The task has changed since.
task-gone = Not saved. The task was deleted.
task-delete-changed = Not deleted. The task has changed since.
undo = Undo

tomorrow = Tomorrow
applet-go-today = Click for this month
applet-next-minutes = Next · in { $minutes } min
applet-next-hours = Next · in { $hours } h { $minutes } min
applet-nothing = Nothing planned
applet-count = { $count ->
    [one] 1 event
   *[other] { $count } events
}
applet-open = Open Calendar
applet-date-time = Date and time
back = Back

menu-search = Search…
search-placeholder = Search events
search-running = Searching…
search-nothing = No results
search-failed = Some calendars could not be searched.
search-earlier = Earlier
search-more = { $count } more results
date-year = { $date }, { $year }

menu-second-zone = Second time zone
settings-zones = Time zones
settings-zone = Second zone
zone-none = None
zone-search = Search for a city
sign-in = Sign in…
account-signed-out = Sign in to { $name } again.
account-password = { $name } needs a password.
password-next = Update it in the app that added this account.
sign-in-next = Select the account in Online Accounts and choose Sign In.
sign-in-google = Google shows this app as “GNOME”.
account-stale-calendars = Showing saved events.
account-stale-calendars-tasks-missing = Showing saved events. Tasks are not available.
account-stale-both = Showing saved events and tasks.
account-stale-tasks = Showing saved tasks.
account-tasks-missing = Tasks are not available.
account-needs-sign-in = Sign-in needed
account-unreachable = Can’t connect. Showing saved events.
account-error = Could not update this account. Try again later, or sign in again.
account-error-full = Could not update this account. Its storage is full.
account-error-denied = Could not update this account. You don’t have permission on the server.
account-error-gone = A calendar or task list is not on the server anymore. It was deleted, or is no longer shared with you.
first-run-title = Connect your calendars
first-run-body = Sign in with Online Accounts to see your calendars.
first-run-local = Use this computer only

menu-shortcuts = Keyboard shortcuts…
shortcuts-title = Keyboard shortcuts
menu-about = About { $app }…
about-comments = Calendar for the COSMIC™ desktop
about-repository = Source code
about-feedback = Send feedback
keys-general = General
keys-views = Views
keys-moving = Moving around
keys-events = Events
keys-escape = Close what is open
keys-cursor-left = Month and Year: day before
keys-cursor-right = Month and Year: day after
keys-cursor-up = Month and Year: week before; search: match above
keys-cursor-down = Month and Year: week after; search: match below
keys-open = Open the event or day
keys-undo = Undo the last change
try-again = Try again
read-failed = Some calendars could not be read.
zone-nothing = No city matches.

quick-event = Event
quick-task = Task
quick-new-task = New task
quick-event-hint = meeting friday 12:30 to 1:30 at Office #work
quick-task-hint = call the dentist tomorrow 9am #home
quick-title = Title
quick-when = When
quick-due = Due
quick-priority = Priority
quick-list = List
quick-details = Details
quick-no-calendar = No calendar starts with “{ $name }”.
quick-no-list = No list starts with “{ $name }”.
quick-no-lists = There is no task list to add to.
quick-date-only = { $list } saves only the date. The time is kept on this computer.

show-tasks = Show tasks
menu-show-completed = Show completed tasks
task-lists = Task lists
task-due = Due { $when }
task-overdue = { $due } (overdue)
task-alert = Alert { $before }
task-alert-at-due = Alert when due
tasks-overdue = { $count } overdue tasks
task-deadline = Deadline { $when }
open-in-google = Open in Google Tasks
settings-google = Google Tasks
settings-google-deadlines = Show deadlines
open-in-reminders = Open in Listastic
reminders-missing = Listastic is not installed.
done = Done
added = Added
added-to = Added to { $date }
show-added = Show
getting-calendars = Getting your calendars…
duplicate = Duplicate
short-date = { $month } { $day }
short-date-year = { $month } { $day }, { $year }
# The line another program gets for an event dragged out of the window
copied-line = { $title } ({ $when })
discarded = Edit discarded

import-choose = Open calendar file
import-filter = Calendar files
import-add-one = Add event
import-add-many = { $count ->
    [0] Add events
    [one] Add 1 event
   *[other] Add { $count } events
}
import-calendar = Calendar
import-when = When
import-where = Where
import-repeats = Repeats
import-notes = Notes
import-here = Already in this calendar
import-invitation = Added without guests. No answer is sent.
import-zone = A time zone in the file is not known. Your own is used.
import-tasks-left = { $count ->
    [one] 1 task left out.
   *[other] { $count } tasks left out.
}
import-unread-left = { $count ->
    [one] 1 event could not be read.
   *[other] { $count } events could not be read.
}
import-unopened = The file could not be opened.
import-unreadable = No events could be read from that.
import-too-large = The file is larger than 5 MB.
import-too-many = The file holds more than { $count } events.
import-cancels = The file cancels an event. There is nothing to add.
import-failed = { $count ->
    [one] 1 event could not be added.
   *[other] { $count } events could not be added.
}
events-added = { $count ->
    [one] Event added
   *[other] { $count } events added
}
