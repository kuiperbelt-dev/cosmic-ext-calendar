//! Tests of what Google adds to a task: its deadline and its page.

use chrono::Datelike;
use chrono_tz::America::New_York;

use super::*;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 3, d).unwrap()
}

/// Wednesday 10 March 2027, 09:41.
fn now() -> NaiveDateTime {
    day(10).and_hms_opt(9, 41, 0).unwrap()
}

fn key(uid: &str) -> TaskKey {
    TaskKey {
        source: "list".into(),
        uid: uid.into(),
    }
}

fn book(tasks: &[(&str, &str)]) -> TaskBook {
    let mut b = TaskBook::default();
    let todos = tasks.iter().map(|(uid, body)| RawTodo {
        uid: (*uid).into(),
        ics: format!("BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY:{uid}\r\n{body}END:VTODO\r\n"),
    });
    let read = TaskRead {
        todos: todos.collect(),
        writable: true,
    };
    let reads = vec![("list".into(), Ok(read))];
    b.apply(reads, New_York, &Extras::default(), |_| "gtasks".into());
    b
}

fn kept(tasks: &[(&str, Option<u32>, Option<&str>)]) -> google::Kept {
    let mut kept = google::Kept::default();
    let tasks = tasks.iter().map(|(uid, deadline, link)| {
        let extra = google::Extra {
            deadline: deadline.map(day),
            link: link.map(str::to_string),
        };
        (uid.to_string(), extra)
    });
    kept.take("list".into(), 0, Ok(tasks.collect()));
    kept
}

/// The UID, whether it is listed for its deadline, and whether it is overdue.
fn on(b: &TaskBook, d: u32) -> Vec<(String, bool, bool)> {
    let items = b.on_day(day(d), now(), |_| true);
    let say = |i: &Item<'_>| (i.key.uid.clone(), i.deadline, i.overdue);
    items.iter().map(say).collect()
}

fn is(uid: &str, deadline: bool, overdue: bool) -> (String, bool, bool) {
    (uid.to_string(), deadline, overdue)
}

#[test]
fn a_deadline_lists_the_task_on_its_day_and_once_passed_on_today() {
    let mut b = book(&[
        ("undated", ""),
        ("ahead", "DUE;VALUE=DATE:20270311\r\n"),
        ("same", "DUE;VALUE=DATE:20270312\r\n"),
        ("passed", "DUE;VALUE=DATE:20270320\r\n"),
        ("both", "DUE;VALUE=DATE:20270305\r\n"),
        (
            "long-done",
            "STATUS:COMPLETED\r\nCOMPLETED:20270301T120000Z\r\n",
        ),
        (
            "done-today",
            "STATUS:COMPLETED\r\nCOMPLETED:20270310T130000Z\r\n",
        ),
    ]);
    assert_eq!(on(&b, 12), [is("same", false, false)]);
    b.set_google(&kept(&[
        ("undated", Some(12), None),
        ("ahead", Some(12), None),
        ("same", Some(12), None),
        ("passed", Some(9), None),
        ("both", Some(8), None),
        ("long-done", Some(12), None),
        ("done-today", Some(9), None),
    ]));
    assert_eq!(on(&b, 11), [is("ahead", false, false)]);
    // One row for a task due on the day of its deadline.
    assert_eq!(
        on(&b, 12),
        [
            is("ahead", true, false),
            is("same", false, false),
            is("undated", true, false)
        ]
    );
    // Overdue on today, also when the due is still to come; one done today stays under the pointer.
    assert_eq!(
        on(&b, 10),
        [
            is("both", false, true),
            is("done-today", true, false),
            is("passed", true, true)
        ]
    );
    assert_eq!(on(&b, 20), [is("passed", false, false)]);
    let busy: Vec<u32> = b
        .days(day(10), |_| true)
        .iter()
        .map(NaiveDate::day)
        .collect();
    assert_eq!(busy, [5, 8, 9, 10, 11, 12, 20]);
    // Hidden lists stay hidden.
    assert!(b.on_day(day(12), now(), |_| false).is_empty());
}

#[test]
fn the_copy_for_the_next_start_holds_a_task_that_only_has_a_deadline() {
    let mut b = book(&[("undated", ""), ("later", ""), ("passed", "")]);
    b.set_google(&kept(&[
        ("undated", Some(12), None),
        ("later", Some(25), None),
        ("passed", Some(2), None),
    ]));
    let copy = b.dated(day(10), day(15));
    let uids: Vec<&str> = copy[0].todos.iter().map(|t| t.uid.as_str()).collect();
    assert_eq!(uids, ["undated", "passed"]);
}

#[test]
fn a_deadline_takes_the_place_of_a_date_the_repeat_comes_to() {
    let mut b = book(&[("t", "DUE;VALUE=DATE:20270311\r\nRRULE:FREQ=DAILY\r\n")]);
    b.set_google(&kept(&[("t", Some(13), None)]));
    let items = b.on_day(day(13), now(), |_| true);
    assert_eq!(items.len(), 1);
    assert!(items[0].deadline && !items[0].later);
    assert!(b.on_day(day(14), now(), |_| true)[0].later);
}

#[test]
fn a_task_opens_its_own_page_or_google_tasks() {
    let mut b = book(&[("a", ""), ("b", "")]);
    b.set_google(&kept(&[
        ("a", None, Some("https://tasks.google.com/task/a")),
        ("b", Some(12), None),
    ]));
    assert_eq!(b.google_page(&key("a")), "https://tasks.google.com/task/a");
    assert_eq!(b.google_page(&key("b")), "https://tasks.google.com/");
    assert_eq!(b.deadline(&key("b")), Some(day(12)));
    // Turned off, nothing of it stays.
    b.set_google(&google::Kept::default());
    assert_eq!(b.google_page(&key("a")), "https://tasks.google.com/");
    assert_eq!(b.deadline(&key("b")), None);
}
