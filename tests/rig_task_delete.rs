//! Deleting tasks and undoing it, against a private EDS and `fake-caldav.py`:
//! `cargo test --features rig --test rig_task_delete -- --test-threads=1`.

#[path = "../vendor/cosmic-ext-eds/eds-calendar/tests/common/mod.rs"]
mod common;

use std::sync::mpsc::Sender;
use std::time::Duration;

use chrono_tz::America::New_York;
use common::{Rig, Server, dav_source, wait};
use cosmic_ext_calendar::task_io::{self, Done, Job, Outcome, Removed, Step};
use eds_calendar::{Client, Config, Handle, Request, Source};
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use reminders_core::ical::parse_todo_in;
use reminders_core::{Caps, Extras, Task};

fn todo(uid: &str, lines: &str) -> String {
    format!(
        "BEGIN:VTODO\r\nUID:{uid}\r\nDTSTAMP:20270301T080000Z\r\n{lines}STATUS:NEEDS-ACTION\r\nEND:VTODO\r\n"
    )
}

fn object(components: &[String]) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rig//EN\r\n{}END:VCALENDAR\r\n",
        components.concat()
    )
}

fn pack() -> String {
    object(&[todo(
        "pack",
        "SUMMARY:Pack\r\nDUE;VALUE=DATE:20270310\r\nX-OTHER-APP;X-A=\"b:c\":a\\,b\r\n\
BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Pack\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\n",
    )])
}

fn water() -> String {
    object(&[
        todo(
            "water",
            "SUMMARY:Water\r\nDTSTART;VALUE=DATE:20270308\r\nDUE;VALUE=DATE:20270308\r\nRRULE:FREQ=WEEKLY\r\n",
        ),
        todo(
            "water",
            "RECURRENCE-ID;VALUE=DATE:20270315\r\nSUMMARY:Water the fern too\r\n\
DTSTART;VALUE=DATE:20270316\r\nDUE;VALUE=DATE:20270316\r\n",
        ),
    ])
}

struct Place {
    // The server is dropped before the rig, whose folder it is in.
    server: Server,
    client: Client,
    source: Source,
    jobs: Sender<Job>,
    done: UnboundedReceiver<Done>,
    sent: u64,
    _watch: Handle,
    _rig: Rig,
}

/// A task list on a server that holds `objects`, as (name, text).
fn place(objects: &[(&str, String)]) -> Place {
    let rig = Rig::start();
    // SAFETY: the tests run one at a time, and no thread of the app is running yet.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", rig.dir.join("app-data"));
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &rig.bus);
    }
    let (first, text) = &objects[0];
    let (server, port) = common::caldav(&rig, first, text, &["--tasks"]);
    for (name, text) in &objects[1..] {
        std::fs::write(server.dir.join(format!("{name}.ics")), text).unwrap();
    }
    let (client, source) = dav_source(&rig, "rig-dav", "Server", "Task List", &port, "");
    wait("tasks", || {
        let read = client.read_tasks(&source).ok()?;
        let names: std::collections::HashSet<_> =
            read.todos.iter().map(|t| t.uid.clone()).collect();
        (names.len() == objects.len()).then_some(())
    });
    let watch = eds_calendar::start(Config {
        bus_address: Some(rig.bus.clone()),
        ..Config::default()
    });
    watch.send(Request::Watch(vec![source.clone()]));
    std::thread::sleep(Duration::from_millis(1500));
    let (jobs, done) = task_io::start();
    Place {
        server,
        client,
        source,
        jobs,
        done,
        sent: 0,
        _watch: watch,
        _rig: rig,
    }
}

impl Place {
    fn control(&self, name: &str, text: &str) {
        std::fs::write(self.server.dir.join(name), text).unwrap();
    }

    fn clear(&self, name: &str) {
        std::fs::remove_file(self.server.dir.join(name)).unwrap();
    }

    fn on_server(&self, name: &str) -> Option<String> {
        let text = std::fs::read_to_string(self.server.dir.join(format!("{name}.ics"))).ok()?;
        Some(text.replace("\r\n ", ""))
    }

    /// The texts EDS holds under `uid`.
    fn held(&self, uid: &str) -> Vec<String> {
        let read = self.client.read_tasks(&self.source).unwrap();
        let mine = read.todos.into_iter().filter(|t| t.uid == uid);
        mine.map(|t| t.ics.replace("\r\n ", "")).collect()
    }

    /// The task as the window holds it.
    fn shown(&self, uid: &str) -> Task {
        let held = self.held(uid);
        let whole = held.iter().find(|t| !t.contains("RECURRENCE-ID"));
        parse_todo_in(whole.expect("the task is in EDS"), &New_York).unwrap()
    }

    fn send(&mut self, step: Step) -> u64 {
        self.sent += 1;
        let job = Job {
            id: self.sent,
            steps: vec![step],
        };
        self.jobs.send(job).unwrap();
        self.sent
    }

    fn delete(&mut self, uids: &[&str], removed: &Removed) -> u64 {
        let step = Step::DeleteTasks {
            source: self.source.clone(),
            tasks: uids.iter().map(|uid| self.shown(uid)).collect(),
            kept: Box::new(Extras::default()),
            caps: Caps::FULL,
            zone: New_York,
            removed: removed.clone(),
        };
        self.send(step)
    }

    fn undo(&mut self, removed: &Removed) -> u64 {
        let step = Step::RestoreTasks {
            source: self.source.clone(),
            kept: Box::new(Extras::default()),
            removed: removed.clone(),
        };
        self.send(step)
    }

    fn outcome(&mut self, id: u64) -> Outcome {
        let done = futures::executor::block_on(self.done.next()).expect("an answer");
        assert_eq!(done.id, id);
        done.outcome
    }
}

/// The content lines of the components in `text`, without what a server or EDS stamps on them.
fn said(text: &str) -> Vec<String> {
    let text = text.replace("\r\n ", "");
    let stamps = [
        "DTSTAMP",
        "CREATED",
        "LAST-MODIFIED",
        "SEQUENCE",
        "X-EVOLUTION",
        "PRODID",
        "CALSCALE",
    ];
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| !stamps.iter().any(|s| l.starts_with(s)))
        .map(str::to_string)
        .collect();
    lines.sort();
    lines
}

#[test]
fn a_deleted_task_leaves_the_server_and_undo_brings_all_of_it_back() {
    let mut at = place(&[("pack", pack())]);
    let before = at.on_server("pack").unwrap();
    let removed = Removed::default();
    let job = at.delete(&["pack"], &removed);
    assert_eq!(at.outcome(job), Outcome::Written);
    assert_eq!(at.on_server("pack"), None);
    let job = at.undo(&removed);
    assert_eq!(at.outcome(job), Outcome::Written);
    wait("task", || at.on_server("pack"));
    assert_eq!(said(&at.on_server("pack").unwrap()), said(&before));
}

#[test]
fn a_task_and_its_subtasks_go_and_come_back_together() {
    let trip = object(&[todo("trip", "SUMMARY:Trip\r\n")]);
    let bag = object(&[todo(
        "bag",
        "SUMMARY:Bag\r\nRELATED-TO;RELTYPE=PARENT:trip\r\n",
    )]);
    let mut at = place(&[("trip", trip.clone()), ("bag", bag.clone())]);
    let removed = Removed::default();
    let job = at.delete(&["trip", "bag"], &removed);
    assert_eq!(at.outcome(job), Outcome::Written);
    assert_eq!((at.on_server("trip"), at.on_server("bag")), (None, None));
    let job = at.undo(&removed);
    assert_eq!(at.outcome(job), Outcome::Written);
    wait("tasks", || at.on_server("trip").and(at.on_server("bag")));
    assert_eq!(said(&at.on_server("trip").unwrap()), said(&trip));
    assert_eq!(said(&at.on_server("bag").unwrap()), said(&bag));
}

#[test]
fn undo_of_a_repeating_task_brings_back_its_changed_dates() {
    let mut at = place(&[("water", water())]);
    let before = at.on_server("water").unwrap();
    assert_eq!(at.held("water").len(), 2, "EDS holds the changed date");
    let removed = Removed::default();
    let job = at.delete(&["water"], &removed);
    assert_eq!(at.outcome(job), Outcome::Written);
    assert_eq!(at.on_server("water"), None);
    let job = at.undo(&removed);
    assert_eq!(at.outcome(job), Outcome::Written);
    wait("both dates", || {
        at.on_server("water")
            .filter(|t| t.contains("RECURRENCE-ID"))
    });
    assert_eq!(said(&at.on_server("water").unwrap()), said(&before));
    assert_eq!(at.held("water").len(), 2);
}

#[test]
fn a_task_changed_on_the_server_meanwhile_stays_there() {
    let mut at = place(&[("pack", pack())]);
    let removed = Removed::default();
    let other = pack().replace("SUMMARY:Pack\r\nDUE", "SUMMARY:Pack both bags\r\nDUE");
    let step = Step::DeleteTasks {
        source: at.source.clone(),
        tasks: vec![at.shown("pack")],
        kept: Box::new(Extras::default()),
        caps: Caps::FULL,
        zone: New_York,
        removed: removed.clone(),
    };
    at.control("pack.ics", &other);
    let job = at.send(step);
    assert_eq!(at.outcome(job), Outcome::Changed);
    assert!(at.on_server("pack").unwrap().contains("Pack both bags"));
}

/// The first task to go is put back when a later one cannot be removed, and an Undo that was already on its way
/// does not make it a second time.
#[test]
fn a_change_to_the_parent_keeps_it_and_its_subtasks() {
    let trip = object(&[todo("trip", "SUMMARY:Trip\r\n")]);
    let bag = object(&[todo(
        "bag",
        "SUMMARY:Bag\r\nRELATED-TO;RELTYPE=PARENT:trip\r\n",
    )]);
    let mut at = place(&[("trip", trip.clone()), ("bag", bag)]);
    let removed = Removed::default();
    let tasks = vec![at.shown("trip"), at.shown("bag")];
    at.control(
        "trip.ics",
        &trip.replace("SUMMARY:Trip", "SUMMARY:Trip north"),
    );
    let delete = at.send(Step::DeleteTasks {
        source: at.source.clone(),
        tasks,
        kept: Box::new(Extras::default()),
        caps: Caps::FULL,
        zone: New_York,
        removed: removed.clone(),
    });
    let undo = at.undo(&removed);
    assert_eq!(at.outcome(delete), Outcome::Changed);
    assert_eq!(at.outcome(undo), Outcome::Written);
    wait("subtask", || at.on_server("bag"));
    assert!(at.on_server("trip").unwrap().contains("Trip north"));
    assert_eq!((at.held("trip").len(), at.held("bag").len()), (1, 1));
}

#[test]
fn a_server_that_refuses_keeps_the_task_and_the_delete_fails() {
    let mut at = place(&[("pack", pack())]);
    let removed = Removed::default();
    at.control("allow", "0");
    let job = at.delete(&["pack"], &removed);
    assert_eq!(at.outcome(job), Outcome::Failed);
    assert!(at.on_server("pack").is_some());
    at.clear("allow");
    wait("task", || (at.held("pack").len() == 1).then_some(()));
}

#[test]
fn a_server_that_is_gone_does_not_lose_the_task() {
    let mut at = place(&[("pack", pack())]);
    let removed = Removed::default();
    let tasks = vec![at.shown("pack")];
    at.server.stop();
    let job = at.send(Step::DeleteTasks {
        source: at.source.clone(),
        tasks,
        kept: Box::new(Extras::default()),
        caps: Caps::FULL,
        zone: New_York,
        removed: removed.clone(),
    });
    let outcome = at.outcome(job);
    println!(
        "delete with the server gone: {outcome:?}, held {}",
        at.held("pack").len()
    );
    if outcome == Outcome::Written {
        // EDS took the removal to send it later: Undo has to take that back.
        let job = at.undo(&removed);
        assert_eq!(at.outcome(job), Outcome::Written);
    }
    assert_eq!(at.held("pack").len(), 1);
    at.server.again();
    let _ = at.client.refresh(&at.source);
    std::thread::sleep(Duration::from_secs(5));
    assert!(at.on_server("pack").is_some());
    assert_eq!(at.held("pack").len(), 1);
}

#[test]
fn undo_pressed_while_the_delete_is_on_its_way_leaves_the_task() {
    let mut at = place(&[("pack", pack())]);
    let before = at.on_server("pack").unwrap();
    let removed = Removed::default();
    at.control("delaydelete", "3");
    let delete = at.delete(&["pack"], &removed);
    let undo = at.undo(&removed);
    assert_eq!(at.outcome(delete), Outcome::Written);
    assert_eq!(at.outcome(undo), Outcome::Written);
    wait("task", || at.on_server("pack"));
    // The server takes a while over the delete; nothing may arrive after the task is back.
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(said(&at.on_server("pack").unwrap()), said(&before));
    assert_eq!(at.held("pack").len(), 1);
}
