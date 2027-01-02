//! The writes the EDS worker has no request for: tasks, and events whose UID the caller sets so they can
//! be taken back. Its own thread and connection; jobs run in the order sent.

use cosmic_ext_log::{debug, error};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use chrono_tz::Tz;
use eds_calendar::Saved;
use eds_calendar::ical::parse_events;
use eds_calendar::todo::uid_of;
use eds_calendar::{Client, Error, Event, Scope, Source, TASK_CHANGED, TASK_GONE, local_zone};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use reminders_core::change::is_still;
use reminders_core::{Caps, Change, Extras, Task};

const CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// One task a delete removed: what the list held of it at the moment it went.
#[derive(Debug, Clone)]
pub struct Gone {
    uid: String,
    text: String,
    /// The single dates of a repeating one that were changed by themselves.
    dates: Vec<String>,
}

/// The tasks a delete removed, parents first. The delete fills it and the write that puts them back reads it.
pub type Removed = Arc<Mutex<Vec<Gone>>>;

/// One change. An event is named by its whole VEVENT text, a task by its VTODO text or what was changed of it.
#[derive(Debug, Clone)]
pub enum Step {
    CreateEvent {
        source: Source,
        component: String,
    },
    /// Fails with `changed` when the stored event says something else than `component`.
    RemoveEvent {
        source: Source,
        component: String,
    },
    CreateTask {
        source: Source,
        ics: String,
    },
    /// Adds the events of a file, each by its UID with its parts, and names in `added` those that are there then.
    /// One already stored under its UID is left as it is.
    Import {
        source: Source,
        events: Vec<(String, Vec<String>)>,
        added: Arc<Mutex<Vec<String>>>,
    },
    /// Removes what `Import` added.
    Unimport {
        source: Source,
        added: Arc<Mutex<Vec<String>>>,
    },
    /// Removes a task and the tasks under it, parents first in `tasks`, and forgets what is kept here for them.
    /// Fails with `changed`, leaving all of them, when one says something else than the window showed.
    DeleteTasks {
        source: Source,
        tasks: Vec<Task>,
        /// What was kept here before, and what the list can hold.
        kept: Box<Extras>,
        caps: Caps,
        zone: Tz,
        removed: Removed,
    },
    /// Puts back what `DeleteTasks` removed.
    RestoreTasks {
        source: Source,
        kept: Box<Extras>,
        removed: Removed,
    },
    ModifyTask {
        source: Source,
        change: Box<Change>,
        zone: Tz,
    },
    /// Fails with `changed` when the list holds something else than `task`, which was created here.
    RemoveTask {
        source: Source,
        task: Box<Task>,
        zone: Tz,
    },
}

impl Step {
    /// The calendar or task list it writes to.
    pub fn list(&self) -> &str {
        match self {
            Step::CreateEvent { source, .. }
            | Step::RemoveEvent { source, .. }
            | Step::CreateTask { source, .. }
            | Step::Import { source, .. }
            | Step::Unimport { source, .. }
            | Step::DeleteTasks { source, .. }
            | Step::RestoreTasks { source, .. }
            | Step::ModifyTask { source, .. }
            | Step::RemoveTask { source, .. } => &source.uid,
        }
    }

    fn what(&self) -> What {
        match self {
            Step::RemoveEvent { .. } | Step::Unimport { .. } => What::UndoEvent,
            Step::RemoveTask { .. } | Step::RestoreTasks { .. } => What::UndoTask,
            Step::DeleteTasks { .. } => What::DeleteTask,
            Step::ModifyTask { change, .. } if change.is_undo() => What::UndoTask,
            Step::ModifyTask { .. }
            | Step::CreateEvent { .. }
            | Step::CreateTask { .. }
            | Step::Import { .. } => What::Edit,
        }
    }
}

/// What a job is to the person.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum What {
    #[default]
    Edit,
    DeleteTask,
    UndoTask,
    UndoEvent,
}

pub struct Job {
    pub id: u64,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Written,
    /// Someone else has changed the task or event since, and nothing was written.
    Changed,
    /// The task is not in its list any more.
    Gone,
    Failed,
}

#[derive(Debug, Clone)]
pub struct Done {
    pub id: u64,
    pub outcome: Outcome,
    pub what: What,
}

/// The UIDs that servers gave the tasks created here in place of the ones they were sent.
type Given = HashMap<String, String>;

/// Starts the worker; it ends when the job sender is dropped.
pub fn start() -> (mpsc::Sender<Job>, UnboundedReceiver<Done>) {
    let (jobs, rx) = mpsc::channel::<Job>();
    let (tx, done) = unbounded();
    let spawned = std::thread::Builder::new()
        .name("task-io".into())
        .spawn(move || run(rx, tx));
    if spawned.is_err() {
        error!("worker-failed", "the worker did not start");
    }
    (jobs, done)
}

fn run(rx: mpsc::Receiver<Job>, tx: UnboundedSender<Done>) {
    let mut client: Option<Client> = None;
    let mut given = Given::new();
    while let Ok(job) = rx.recv() {
        if client.is_none() {
            client = Client::connect(None, CALL_TIMEOUT).ok();
        }
        let result = match &client {
            Some(c) => job.steps.iter().try_for_each(|s| apply(c, s, &mut given)),
            None => Err(Error("no-bus".into())),
        };
        match &result {
            Ok(()) => debug!("written", "write {} ok", job.id),
            Err(e) => error!(
                "write-failed",
                "A task change was not saved (write {}): {e}", job.id
            ),
        }
        let done = Done {
            id: job.id,
            outcome: match &result {
                Ok(()) => Outcome::Written,
                Err(e) if e.0 == TASK_CHANGED => Outcome::Changed,
                Err(e) if e.0 == TASK_GONE => Outcome::Gone,
                Err(_) => Outcome::Failed,
            },
            what: job.steps.first().map(Step::what).unwrap_or_default(),
        };
        if tx.unbounded_send(done).is_err() {
            return;
        }
    }
}

/// Adds every event it can; fails when one of them is not there afterward.
fn import(
    client: &Client,
    source: &Source,
    events: &[(String, Vec<String>)],
    added: &Mutex<Vec<String>>,
) -> Result<(), Error> {
    let holds = |uid: &str| {
        let held = client.snapshot_event(source, uid);
        held.map(|s| !s.components.is_empty())
    };
    let mut result = Ok(());
    for (uid, parts) in events {
        let write = || {
            if holds(uid)? {
                return Err(Error("exists".into()));
            }
            let saved = Saved {
                components: parts.clone(),
                ..Default::default()
            };
            let written = client.restore_event(source, &saved);
            // Kept in part, it is there and Undo has to take it.
            if written.is_err() && holds(uid)? {
                added
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(uid.clone());
            }
            written.map(|()| {
                added
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(uid.clone())
            })
        };
        result = write().and(result);
    }
    result
}

fn unimport(client: &Client, source: &Source, added: &Mutex<Vec<String>>) -> Result<(), Error> {
    let added = added.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut result = Ok(());
    for uid in added {
        let remove = || {
            let stored = client.snapshot_event(source, &uid)?.components;
            let stored = parse_events(&stored.join("\r\n"), local_zone())
                .into_iter()
                .next();
            // Already gone.
            let Some(mut event) = stored else {
                return Ok(());
            };
            event.source.clone_from(&source.uid);
            client.remove_event(source, &event, Scope::All)
        };
        result = remove().and(result);
    }
    result
}

/// Whether two readings of an event say the same to the user.
fn same_event(a: &Event, b: &Event) -> bool {
    let words = |e: &Event| [&e.summary, &e.location, &e.description].map(|t| t.trim().to_string());
    words(a) == words(b)
        && (a.all_day, a.start_utc(), a.duration) == (b.all_day, b.start_utc(), b.duration)
        && a.rrule == b.rrule
        && a.exdates == b.exdates
        && a.attendees == b.attendees
}

/// A removed task's text as it is to be stored again: without the version its server gave the one that is gone,
/// and with a parent that came back under another UID named by that one.
fn restore_text(stored: &str, given: &Given) -> String {
    let unfolded = stored.replace("\r\n ", "").replace("\r\n\t", "");
    let mut out = String::new();
    for line in unfolded.split_terminator("\r\n") {
        if line.starts_with("X-EVOLUTION-CALDAV-ETAG") {
            continue;
        }
        match line.split_once(':') {
            Some((name, uid)) if name.split(';').next() == Some("RELATED-TO") => {
                let uid = given.get(uid).map_or(uid, String::as_str);
                out.push_str(&format!("{name}:{uid}"));
            }
            _ => out.push_str(line),
        }
        out.push_str("\r\n");
    }
    out
}

/// A changed date of a removed task as it is to be stored again, under the UID the task has now.
fn restore_date(stored: &str, uid: &str) -> String {
    let text = restore_text(stored, &Given::new());
    let lines = text.split_terminator("\r\n").map(|line| match line {
        line if line.starts_with("UID:") => format!("UID:{uid}\r\n"),
        line => format!("{line}\r\n"),
    });
    lines.collect()
}

fn lock(removed: &Removed) -> std::sync::MutexGuard<'_, Vec<Gone>> {
    removed.lock().unwrap_or_else(|e| e.into_inner())
}

/// The tasks go under one another first, so that a server never holds a subtask of a task that is gone.
#[allow(clippy::too_many_arguments)]
fn delete_tasks(
    client: &Client,
    source: &Source,
    tasks: &[Task],
    kept: &Extras,
    caps: &Caps,
    zone: &Tz,
    removed: &Removed,
    given: &mut Given,
) -> Result<(), Error> {
    lock(removed).clear();
    for task in tasks.iter().rev() {
        let uid = given.get(&task.uid).unwrap_or(&task.uid).clone();
        let mut held = None;
        let mut dates = Ok(Vec::new());
        let result = client.remove_task_if(source, &uid, &mut |now| {
            let still = is_still(task, now, kept, caps, zone);
            if still {
                dates = client.task_dates(source, &uid);
                held = Some(now.to_string());
            }
            // Without its changed dates it could not be put back whole.
            still && dates.is_ok()
        });
        let result = dates.as_ref().map_err(Clone::clone).map(drop).and(result);
        if let Err(e) = result {
            match restore_tasks(client, source, kept, removed, given) {
                // They are back; an Undo already on its way has nothing to add.
                Ok(()) => lock(removed).clear(),
                Err(_) => error!(
                    "restore-failed",
                    "tasks removed before the one that stayed could not be put back"
                ),
            }
            return Err(e);
        }
        if let Some(text) = held {
            let gone = Gone {
                uid: task.uid.clone(),
                text,
                dates: dates.unwrap_or_default(),
            };
            lock(removed).insert(0, gone);
        }
    }
    let forgot = crate::reminders::change_extras(|x| tasks.iter().for_each(|t| x.forget(&t.uid)));
    if forgot.is_err() {
        error!("save-failed", "the local task fields could not be saved");
    }
    Ok(())
}

fn restore_tasks(
    client: &Client,
    source: &Source,
    kept: &Extras,
    removed: &Removed,
    given: &mut Given,
) -> Result<(), Error> {
    let removed = lock(removed).clone();
    // What is kept goes back first, so that a program told of the new task finds it.
    let saved = crate::reminders::change_extras(|x| {
        removed.iter().for_each(|gone| x.restore(&gone.uid, kept))
    });
    if saved.is_err() {
        error!(
            "restore-failed",
            "the local task fields could not be put back"
        );
    }
    for Gone {
        uid: old,
        text: stored,
        dates,
    } in &removed
    {
        let text = restore_text(stored, given);
        let sent = uid_of(&text).unwrap_or_else(|| old.clone());
        let new = client.create_task(source, &text)?;
        if new != sent {
            if crate::reminders::change_extras(|x| x.rename(old, &new)).is_err() {
                error!(
                    "save-failed",
                    "the local task fields could not be moved to the new task"
                );
            }
            given.insert(old.clone(), new.clone());
        }
        let dates: Vec<String> = dates.iter().map(|d| restore_date(d, &new)).collect();
        client.restore_task_dates(source, &dates)?;
    }
    Ok(())
}

/// Puts back what was kept on this computer for a task whose write failed.
fn put_kept_back(change: &Change) {
    let saved = crate::reminders::change_extras(|x| change.restore_kept(x));
    if saved.is_err() {
        error!(
            "restore-failed",
            "the local task fields could not be put back"
        );
    }
}

fn apply(client: &Client, step: &Step, given: &mut Given) -> Result<(), Error> {
    match step {
        Step::CreateEvent { source, component } => client.create_event_text(source, component),
        Step::Import {
            source,
            events,
            added,
        } => import(client, source, events, added),
        Step::Unimport { source, added } => unimport(client, source, added),
        Step::RemoveEvent { source, component } => {
            let mut event = parse_events(component, local_zone())
                .into_iter()
                .next()
                .ok_or_else(|| Error("no-component".into()))?;
            event.source.clone_from(&source.uid);
            let stored = client.snapshot_event(source, &event.uid)?.components;
            let stored = parse_events(&stored.join("\r\n"), local_zone());
            if !(stored.len() == 1 && same_event(&stored[0], &event)) {
                return Err(Error("changed".into()));
            }
            client.remove_event(source, &event, Scope::All)
        }
        Step::CreateTask { source, ics } => {
            let uid = client.create_task(source, ics)?;
            if let Some(sent) = uid_of(ics).filter(|sent| *sent != uid) {
                given.insert(sent, uid);
            }
            Ok(())
        }
        Step::DeleteTasks {
            source,
            tasks,
            kept,
            caps,
            zone,
            removed,
        } => delete_tasks(client, source, tasks, kept, caps, zone, removed, given),
        Step::RestoreTasks {
            source,
            kept,
            removed,
        } => restore_tasks(client, source, kept, removed, given),
        Step::ModifyTask {
            source,
            change,
            zone,
        } => client
            .change_task(source, change.uid(), &mut |now| {
                let merged = change.onto(now, zone);
                merged
                    .map(|m| m.ics)
                    .map_err(|_| Error(TASK_CHANGED.into()))
            })
            .inspect_err(|_| put_kept_back(change)),
        Step::RemoveTask { source, task, zone } => {
            let uid = given.get(&task.uid).unwrap_or(&task.uid);
            client.remove_task_if(source, uid, &mut |now| {
                is_still(task, now, &Extras::default(), &Caps::FULL, zone)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::New_York;

    #[test]
    fn a_task_put_back_says_all_it_said_and_names_its_parents_new_uid() {
        let stored = "BEGIN:VTODO\r\nUID:pack\r\nSUMMARY:Pack\r\nX-EVOLUTION-CALDAV-ETAG:\"7\"\r\n\
            RELATED-TO;RELTYPE=PARENT:trip-as-it-was-sent-to\r\n -the-server\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\n\
            TRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VTODO\r\n";
        let mut given = Given::new();
        given.insert("trip-as-it-was-sent-to-the-server".into(), "g-12".into());
        assert_eq!(
            restore_text(stored, &given),
            "BEGIN:VTODO\r\nUID:pack\r\nSUMMARY:Pack\r\nRELATED-TO;RELTYPE=PARENT:g-12\r\nBEGIN:VALARM\r\n\
             ACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VTODO\r\n"
        );
    }

    #[test]
    fn a_changed_date_goes_back_under_the_uid_its_task_has_now() {
        let stored = "BEGIN:VTODO\r\nUID:water\r\nRECURRENCE-ID;VALUE=DATE:20270315\r\n\
            X-EVOLUTION-CALDAV-ETAG:\"7\"\r\nSUMMARY:Water\r\nEND:VTODO\r\n";
        assert_eq!(
            restore_date(stored, "g-12"),
            "BEGIN:VTODO\r\nUID:g-12\r\nRECURRENCE-ID;VALUE=DATE:20270315\r\nSUMMARY:Water\r\n\
             END:VTODO\r\n"
        );
    }

    #[test]
    fn an_event_is_the_same_until_its_words_times_or_rule_change() {
        let text = "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Lunch\r\nDTSTART;TZID=America/New_York:20270312T120000\r\n\
            DTEND;TZID=America/New_York:20270312T130000\r\nEND:VEVENT\r\n";
        let read = |t: &str| parse_events(t, New_York).remove(0);
        let written = read(text);
        // EDS stamps what it stores, and a server can write the times in UTC.
        let stored = text
            .replace("UID:a", "UID:a\r\nCREATED:20270310T144100Z\r\nSEQUENCE:1")
            .replace(
                ";TZID=America/New_York:20270312T120000",
                ":20270312T170000Z",
            )
            .replace(
                ";TZID=America/New_York:20270312T130000",
                ":20270312T180000Z",
            );
        assert!(same_event(&read(&stored), &written));
        for (was, now) in [
            ("Lunch", "Dinner"),
            ("T130000", "T133000"),
            ("UID:a", "UID:a\r\nLOCATION:Cafe"),
            ("UID:a", "UID:a\r\nRRULE:FREQ=DAILY"),
        ] {
            assert!(
                !same_event(&read(&text.replace(was, now)), &written),
                "{now}"
            );
        }
    }
}
