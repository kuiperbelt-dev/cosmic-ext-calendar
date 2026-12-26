//! Checking a task off or on, shared by the window and the applet.

use calendar_core::tasks::{Stored, TaskBook, TaskKey};
use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;
use eds_calendar::Source;
use reminders_core::{Change, Due, Extras, Freq, Repeat, as_stored, ical, store};

use crate::fl;
use crate::task_io::{Done, Outcome, Step, What};

/// A task that has been checked or unchecked on the views, and the write that stores it.
pub struct Toggled {
    /// Absent for a series' entry, which no list holds.
    pub step: Option<Step>,
    /// The task as it was.
    pub before: Stored,
    /// It was open and has been checked off (a repeating one has moved to its next due).
    pub completed: bool,
}

/// Completes the open task, or opens the finished one, the way Listastic does. `None` for a task that is
/// gone or in a list that cannot be changed. What the list cannot store is left in `extras`, for the
/// caller to save.
pub fn toggle(
    book: &mut TaskBook,
    extras: &mut Extras,
    source: &Source,
    key: &TaskKey,
    zone: Tz,
) -> Option<Toggled> {
    let caps = book.caps(&key.source).filter(|c| c.writable)?;
    let before = book.get(key)?.clone();
    let mut task = before.task.clone();
    let completed = !task.done;
    if completed {
        task.complete(Utc::now());
    } else {
        task.reopen();
    }
    let step = save(book, extras, source, task, &caps, zone);
    Some(Toggled {
        step,
        before,
        completed,
    })
}

/// Puts a changed task on the views and keeps what its list cannot store. The write that stores it, or `None`
/// for a series' entry.
fn save(
    book: &mut TaskBook,
    extras: &mut Extras,
    source: &Source,
    task: reminders_core::Task,
    caps: &reminders_core::Caps,
    zone: Tz,
) -> Option<Step> {
    let task = store::stamped(&task);
    let key = TaskKey {
        source: source.uid.clone(),
        uid: task.uid.clone(),
    };
    let was = book.get(&key).map(|s| s.task.clone());
    let kept = extras.clone();
    let sent = extras.strip(&task, caps);
    let ics = ical::write_todo_in(&sent, &zone);
    // An entry has no text, so nothing of it can be sent.
    let step = was
        .and_then(|was| Change::new(&was, &task, sent, kept, *caps))
        .map(|change| modify(source, change, zone));
    book.replace(task, ics);
    step
}

fn modify(source: &Source, change: Change, zone: Tz) -> Step {
    Step::ModifyTask {
        source: source.clone(),
        change: Box::new(change),
        zone,
    }
}

/// Puts a task that a change `left` as it is back to what it was `before`, on the views and in `extras`. The write
/// that does so in its list, or `None` for a series' entry.
pub fn take_back(
    book: &mut TaskBook,
    extras: &mut Extras,
    source: &Source,
    left: &reminders_core::Task,
    before: reminders_core::Task,
    zone: Tz,
) -> Option<Step> {
    let caps = book.caps(&source.uid)?;
    let kept = extras.clone();
    // `restore_fields` keeps the fields; this is what is left of them for the list.
    let sent = extras.clone().strip(&before, &caps);
    let change = Change::new(left, &before, sent, kept, caps);
    restore_fields(book, extras, before, Some(caps), zone);
    change.map(|c| modify(source, c.undoing(), zone))
}

/// The words for a write that did not happen; `None` for one that did.
pub fn failed_text(done: &Done) -> Option<String> {
    Some(match (done.outcome, done.what) {
        (Outcome::Written, _) => return None,
        (Outcome::Failed, _) => fl!("write-failed"),
        (_, What::UndoEvent) => fl!("undo-changed"),
        (_, What::UndoTask) => fl!("undo-task-changed"),
        (Outcome::Changed, What::DeleteTask) => fl!("task-delete-changed"),
        (Outcome::Gone, What::DeleteTask) => fl!("task-gone"),
        (Outcome::Changed, What::Edit) => fl!("task-changed"),
        (Outcome::Gone, What::Edit) => fl!("task-gone"),
    })
}

/// Sets the repeat the card's dropdown chose. An undated open task is dated `today` first, as a repeat counts
/// from a date. `None` when nothing is to be changed.
pub fn set_repeat(
    book: &mut TaskBook,
    extras: &mut Extras,
    source: &Source,
    key: &TaskKey,
    repeat: Option<Repeat>,
    today: NaiveDate,
    zone: Tz,
) -> Option<Option<Step>> {
    let caps = book.caps(&key.source).filter(|c| c.writable)?;
    let mut task = book.get(key)?.task.clone();
    // A rule that already says what the row does stays as it is written.
    let day = task.due.map_or(today, |d| d.date());
    let row = |r: &Option<Repeat>| repeat_row_of(r.as_ref(), day, zone);
    if task.repeat == repeat || row(&task.repeat).is_some() && row(&task.repeat) == row(&repeat) {
        return None;
    }
    if repeat.is_some() && task.due.is_none() && !task.done {
        task.due = Some(Due::Date(today));
    }
    task.repeat = repeat;
    Some(save(book, extras, source, task, &caps, zone))
}

/// The rules of the card's Repeat dropdown, in the order of the event editor's: Never, daily, weekdays,
/// weekly, monthly, yearly.
pub fn repeat_choices() -> [Option<Repeat>; 6] {
    [
        None,
        Some(Repeat::every(Freq::Daily, 1)),
        Some(Repeat::weekdays()),
        Some(Repeat::every(Freq::Weekly, 1)),
        Some(Repeat::every(Freq::Monthly, 1)),
        Some(Repeat::every(Freq::Yearly, 1)),
    ]
}

/// The dropdown row that says what a task's rule does, for a task due on `day`; None for a rule of its own.
pub fn repeat_row_of(repeat: Option<&Repeat>, day: NaiveDate, zone: Tz) -> Option<usize> {
    use calendar_core::repeat::{PLAIN, read, row};
    let Some(rule) = repeat else {
        return Some(0);
    };
    let said = row(&read(rule.rrule(), day, zone), day)?;
    PLAIN.iter().position(|p| *p == said)
}

/// Puts a task's kept fields back as they were before a change, in `extras` and on the views. A task with no
/// `caps` did not exist before, and is forgotten.
pub fn restore_fields(
    book: &mut TaskBook,
    extras: &mut Extras,
    task: reminders_core::Task,
    caps: Option<reminders_core::Caps>,
    zone: Tz,
) {
    match caps {
        Some(caps) => {
            extras.strip(&task, &caps);
            // The text is kept for the next start, so it has nothing a series gave the task.
            let text = as_stored(&task);
            let ics = ical::write_todo_in(text.as_ref().unwrap_or(&task), &zone);
            book.replace(task, ics);
        }
        None => extras.forget(&task.uid),
    }
}

#[cfg(test)]
mod tests {
    use chrono_tz::America::New_York;
    use eds_calendar::{Kind, RawTodo, TaskRead};

    use super::*;

    fn source() -> Source {
        Source {
            uid: "list".into(),
            name: "Chores".into(),
            color: None,
            kind: Kind::TaskList,
            backend: "local".into(),
            account: String::new(),
            enabled: true,
            needs_sign_in: false,
            account_uid: String::new(),
            provider: String::new(),
            status: String::new(),
            order: 0,
        }
    }

    fn book(body: &str, writable: bool) -> TaskBook {
        let mut b = TaskBook::default();
        let read = TaskRead {
            todos: vec![RawTodo {
                uid: "t".into(),
                ics: format!("BEGIN:VTODO\r\nUID:t\r\nSUMMARY:t\r\n{body}END:VTODO\r\n"),
            }],
            writable,
        };
        b.apply(
            vec![("list".into(), Ok(read))],
            New_York,
            &Extras::default(),
            |_| "local".into(),
        );
        b
    }

    /// What the step makes of the task when its list still holds `before`.
    fn text(step: Option<&Step>, before: &str) -> String {
        let Some(Step::ModifyTask { change, .. }) = step else {
            panic!("a task is modified");
        };
        let written = change.onto(before, &New_York).unwrap().ics;
        written.unwrap_or_else(|| before.to_string())
    }

    fn run(b: &mut TaskBook) -> Option<(String, bool)> {
        let key = TaskKey {
            source: "list".into(),
            uid: "t".into(),
        };
        let t = toggle(b, &mut Extras::default(), &source(), &key, New_York)?;
        Some((text(t.step.as_ref(), &t.before.ics), t.completed))
    }

    #[test]
    fn checking_off_writes_the_task_done_and_again_opens_it() {
        let mut b = book("DUE;VALUE=DATE:20270310\r\n", true);
        let (ics, completed) = run(&mut b).unwrap();
        assert!(completed && ics.contains("STATUS:COMPLETED"), "{ics}");
        let (ics, completed) = run(&mut b).unwrap();
        assert!(!completed && !ics.contains("STATUS:COMPLETED"), "{ics}");
    }

    #[test]
    fn a_repeating_task_moves_to_its_next_due_and_stays_open() {
        let mut b = book("DUE;VALUE=DATE:20270310\r\nRRULE:FREQ=MONTHLY\r\n", true);
        let (ics, completed) = run(&mut b).unwrap();
        assert!(completed);
        assert!(ics.contains("DUE;VALUE=DATE:20270410"), "{ics}");
        assert!(!ics.contains("STATUS:COMPLETED"), "{ics}");
    }

    #[test]
    fn taking_back_a_check_off_shows_the_task_open_again() {
        let mut b = book("DUE;VALUE=DATE:20270310\r\n", true);
        let key = TaskKey {
            source: "list".into(),
            uid: "t".into(),
        };
        let mut extras = Extras::default();
        let t = toggle(&mut b, &mut extras, &source(), &key, New_York).unwrap();
        let caps = b.caps("list");
        restore_fields(&mut b, &mut extras, t.before.task, caps, New_York);
        assert!(!b.get(&key).unwrap().task.done);
    }

    #[test]
    fn a_check_off_is_taken_back_in_the_list_unless_the_task_changed_since() {
        let mut b = book("DUE;VALUE=DATE:20270310\r\nRRULE:FREQ=MONTHLY\r\n", true);
        let (at, mut extras) = (key("t"), Extras::default());
        let t = toggle(&mut b, &mut extras, &source(), &at, New_York).unwrap();
        let now = text(t.step.as_ref(), &t.before.ics);
        let left = b.get(&at).unwrap().task.clone();
        let step = take_back(
            &mut b,
            &mut extras,
            &source(),
            &left,
            t.before.task,
            New_York,
        );
        let Some(Step::ModifyTask { change, .. }) = &step else {
            panic!("a task is modified");
        };
        assert!(change.is_undo());
        assert!(text(step.as_ref(), &now).contains("DUE;VALUE=DATE:20270310"));
        let changed = now.replace("SUMMARY:t", "SUMMARY:other");
        assert!(change.onto(&changed, &New_York).is_err());
    }

    #[test]
    fn the_words_for_a_failed_write_tell_an_undo_from_an_edit() {
        let said = |outcome, what| {
            failed_text(&Done {
                id: 1,
                outcome,
                what,
            })
        };
        assert_eq!(said(Outcome::Written, What::Edit), None);
        let all = [
            said(Outcome::Changed, What::UndoTask),
            said(Outcome::Changed, What::UndoEvent),
            said(Outcome::Changed, What::Edit),
            said(Outcome::Gone, What::Edit),
            said(Outcome::Failed, What::Edit),
        ];
        let texts: std::collections::HashSet<_> = all.iter().flatten().collect();
        assert_eq!(texts.len(), 5);
    }

    /// Google hands out single tasks with a due date and no rule, whatever repeats on its side.
    #[test]
    fn a_google_task_shows_when_due_and_checking_it_off_creates_nothing() {
        let day = |d| chrono::NaiveDate::from_ymd_opt(2027, 3, d).unwrap();
        let now = day(10).and_hms_opt(9, 0, 0).unwrap();
        let mut b = TaskBook::default();
        let read = TaskRead {
            todos: vec![RawTodo {
                uid: "t".into(),
                ics:
                    "BEGIN:VTODO\r\nUID:t\r\nSUMMARY:t\r\nDUE;VALUE=DATE:20270308\r\nEND:VTODO\r\n"
                        .into(),
            }],
            writable: true,
        };
        b.apply(
            vec![("list".into(), Ok(read))],
            New_York,
            &Extras::default(),
            |_| "gtasks".into(),
        );
        assert_eq!(b.on_day(day(8), now, |_| true).len(), 1);
        let today = b.on_day(day(10), now, |_| true);
        assert!(today.len() == 1 && today[0].overdue);
        let (ics, completed) = run(&mut b).unwrap();
        assert!(completed && ics.contains("STATUS:COMPLETED"), "{ics}");
        assert!(ics.contains("DUE;VALUE=DATE:20270308"), "{ics}");
        assert_eq!(b.count("list"), 1);
    }

    #[test]
    fn a_list_that_cannot_be_changed_is_left_alone() {
        assert!(run(&mut book("", false)).is_none());
    }

    fn google(body: &str, extras: &Extras) -> (TaskBook, Source) {
        let mut source = source();
        source.backend = "gtasks".into();
        let mut b = TaskBook::default();
        let read = TaskRead {
            todos: vec![RawTodo {
                uid: "t".into(),
                ics: format!("BEGIN:VTODO\r\nUID:t\r\nSUMMARY:t\r\n{body}END:VTODO\r\n"),
            }],
            writable: true,
        };
        b.apply(vec![("list".into(), Ok(read))], New_York, extras, |_| {
            "gtasks".into()
        });
        (b, source)
    }

    fn march(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, d).unwrap()
    }

    fn key(uid: &str) -> TaskKey {
        TaskKey {
            source: "list".into(),
            uid: uid.into(),
        }
    }

    fn weekly() -> Option<Repeat> {
        Some(Repeat::every(Freq::Weekly, 1))
    }

    const ENTRY: &str = "followed-series:t";

    fn entry_due(book: &TaskBook) -> Option<Due> {
        book.get(&key(ENTRY)).and_then(|s| s.task.due)
    }

    /// The finished copy of March 1 with Weekly chosen on it: the book shows the entry of the 8th.
    fn followed() -> (TaskBook, Source, Extras) {
        let mut extras = Extras::default();
        let (mut b, source) = google("DUE;VALUE=DATE:20270301\r\nSTATUS:COMPLETED\r\n", &extras);
        let before = b.get(&key("t")).unwrap().ics.clone();
        let step = set_repeat(
            &mut b,
            &mut extras,
            &source,
            &key("t"),
            weekly(),
            march(10),
            New_York,
        );
        let ics = text(step.flatten().as_ref(), &before);
        assert!(!ics.contains("RRULE"), "{ics}");
        b.follow(&extras);
        (b, source, extras)
    }

    #[test]
    fn a_repeat_set_on_a_finished_google_task_shows_the_next_one() {
        let (b, _, _) = followed();
        assert_eq!(entry_due(&b), Some(Due::Date(march(8))));
    }

    #[test]
    fn a_copy_put_back_keeps_no_time_or_alert_of_its_series_in_its_text() {
        let mut extras = Extras::from_text(
            "task=followed-series:seed\ndue=20270308T090000\nrepeat=FREQ=WEEKLY\nnotify=15\nsection=t\n\
             collapsed=1\nparent=list\n",
        );
        let (mut b, _) = google("DUE;VALUE=DATE:20270308\r\n", &extras);
        let copy = b.get(&key("t")).unwrap().task.clone();
        assert_eq!(copy.notify, Some(15));
        let caps = b.caps("list");
        restore_fields(&mut b, &mut extras, copy, caps, New_York);
        let text = &b.get(&key("t")).unwrap().ics;
        assert!(text.contains("DUE;VALUE=DATE:20270308"), "{text}");
        assert!(!text.contains("VALARM"), "{text}");
    }

    #[test]
    fn checking_off_an_entry_and_undoing_it_writes_nothing_to_the_list() {
        let (mut b, source, mut extras) = followed();
        let t = toggle(&mut b, &mut extras, &source, &key(ENTRY), New_York).unwrap();
        assert!(t.step.is_none() && t.completed);
        b.follow(&extras);
        assert_eq!(entry_due(&b), Some(Due::Date(march(15))));
        let left = b.get(&key(ENTRY)).unwrap().task.clone();
        let step = take_back(&mut b, &mut extras, &source, &left, t.before.task, New_York);
        assert!(step.is_none());
        b.follow(&extras);
        assert_eq!(entry_due(&b), Some(Due::Date(march(8))));
        assert_eq!(b.get(&key(ENTRY)).unwrap().ics, "");
    }

    #[test]
    fn never_on_an_entry_ends_the_series_and_writes_nothing() {
        let (mut b, source, mut extras) = followed();
        let at = key(ENTRY);
        let same = set_repeat(
            &mut b,
            &mut extras,
            &source,
            &at,
            weekly(),
            march(10),
            New_York,
        );
        assert!(same.is_none(), "the rule it has");
        let step = set_repeat(&mut b, &mut extras, &source, &at, None, march(10), New_York);
        assert!(matches!(step, Some(None)));
        b.follow(&extras);
        assert_eq!(entry_due(&b), None);
        assert!(extras.series(ENTRY).is_none());
    }

    #[test]
    fn a_list_that_stores_repeats_gets_the_rule_and_an_undated_task_is_dated_today() {
        let mut extras = Extras::default();
        let mut b = book("", true);
        let before = b.get(&key("t")).unwrap().ics.clone();
        let step = set_repeat(
            &mut b,
            &mut extras,
            &source(),
            &key("t"),
            weekly(),
            march(10),
            New_York,
        );
        let ics = text(step.flatten().as_ref(), &before);
        assert!(ics.contains("RRULE:FREQ=WEEKLY"), "{ics}");
        assert!(ics.contains("DUE;VALUE=DATE:20270310"), "{ics}");
    }

    #[test]
    fn the_repeat_choices_are_in_the_order_of_the_rows() {
        let day = NaiveDate::from_ymd_opt(2027, 3, 11).unwrap();
        for (at, choice) in repeat_choices().iter().enumerate() {
            assert_eq!(repeat_row_of(choice.as_ref(), day, New_York), Some(at));
        }
    }

    #[test]
    fn a_rule_written_another_way_is_on_its_row() {
        // A Thursday.
        let day = NaiveDate::from_ymd_opt(2027, 3, 11).unwrap();
        let row = |r| repeat_row_of(Some(&Repeat::from_rrule(r)), day, New_York);
        assert_eq!(row("FREQ=WEEKLY;BYDAY=TH"), Some(3));
        assert_eq!(row("FREQ=WEEKLY;BYDAY=TU"), None);
    }
}
