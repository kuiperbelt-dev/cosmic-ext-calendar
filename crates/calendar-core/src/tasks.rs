//! Tasks (reminders) as the calendar shows them: which appear on a day, and where the timed ones sit in
//! a day column. The task model and its files are `reminders_core`'s.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use chrono_tz::Tz;
use eds_calendar::{Error, RawTodo, TaskRead};
use reminders_core::model::Status;
use reminders_core::series::follow;
use reminders_core::{Caps, Due, Extras, Task, ical, is_entry, later_dates};

use crate::cache::ListCopy;
use crate::google;
use crate::model::Slot;

/// The minutes of the hour grid one timed task's row covers.
pub const ROW_MINUTES: u32 = 24;

/// A task's identity: its list and its UID.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TaskKey {
    pub source: String,
    pub uid: String,
}

#[derive(Clone, Debug)]
pub struct Stored {
    pub task: Task,
    /// The VTODO as EDS holds it.
    pub ics: String,
}

#[derive(Debug, Default)]
struct List {
    /// True for the copy of an earlier run, not yet read from EDS.
    stale: bool,
    caps: Option<Caps>,
    tasks: Vec<Stored>,
}

/// A task as one day lists it.
#[derive(Clone, Debug)]
pub struct Item<'a> {
    pub key: TaskKey,
    pub task: &'a Task,
    /// Set for a task due at a time on this very day; the others sit in the all-day row.
    pub time: Option<NaiveTime>,
    /// Open and past its due.
    pub overdue: bool,
    /// Open, and due on a day before the one that lists it.
    pub carried: bool,
    /// A date a repeating task comes to after its due: drawn ahead, and not to be checked off there.
    pub later: bool,
    /// Listed for its deadline, not its due.
    pub deadline: bool,
}

/// Whether a list is Google's. A test names lists to treat as such in `CALENDAR_DATE_ONLY`, by source UID and
/// separated by commas, as no private server stands in for Google.
pub fn is_google(source: &str, backend: &str) -> bool {
    let test = std::env::var("CALENDAR_DATE_ONLY").unwrap_or_default();
    backend == "gtasks" || test.split(',').any(|uid| uid == source)
}

/// What a list keeps, from its backend.
fn caps_of(source: &str, backend: &str, writable: bool) -> Caps {
    if is_google(source, backend) {
        let caps = Caps::DATE_ONLY;
        return if writable { caps } else { caps.read_only() };
    }
    Caps::for_backend(backend, writable)
}

/// How many of `items` one line can stand for: the carried ones, when there are several. They are taken out.
/// Nothing is folded while `keep`, the task whose card is open, is one of them.
pub fn fold_carried(items: &mut Vec<Item<'_>>, keep: Option<&TaskKey>) -> usize {
    let count = items.iter().filter(|i| i.carried).count();
    if count < 2 || items.iter().any(|i| i.carried && Some(&i.key) == keep) {
        return 0;
    }
    items.retain(|i| !i.carried);
    count
}

/// Whether two readings of a task say the same to the user. Only what every kind of list stores is compared,
/// since a list can drop a time or a tag of what was written to it.
pub fn same_task(a: &Task, b: &Task) -> bool {
    let day = |t: &Task| t.due.map(|d| d.date());
    (a.title.trim(), a.notes.trim(), a.done, day(a))
        == (b.title.trim(), b.notes.trim(), b.done, day(b))
}

/// Every task of the task lists read, and what of them the views show.
pub struct TaskBook {
    lists: HashMap<String, List>,
    /// The lists asked for that have not answered.
    waiting: HashSet<String>,
    /// The lists each write under way changes, by the write's number.
    writing: HashMap<u64, Vec<String>>,
    /// When a write to each list was last done.
    written: HashMap<String, Instant>,
    /// What Google was asked for, by list.
    google: HashMap<String, google::Extras>,
    /// The zone the tasks were read for.
    zone: Tz,
    /// Off takes every task off the views.
    pub show: bool,
    pub show_completed: bool,
}

impl Default for TaskBook {
    fn default() -> Self {
        TaskBook {
            lists: HashMap::new(),
            waiting: HashSet::new(),
            writing: HashMap::new(),
            written: HashMap::new(),
            google: HashMap::new(),
            zone: Tz::UTC,
            show: true,
            show_completed: true,
        }
    }
}

impl TaskBook {
    /// Takes what Google says about the tasks of its lists, in place of what it said before.
    pub fn set_google(&mut self, kept: &google::Kept) {
        let lists = kept.lists.iter();
        self.google = lists
            .map(|(uid, l)| (uid.clone(), l.tasks.clone()))
            .collect();
    }

    fn google_of(&self, source: &str, uid: &str) -> Option<&google::Extra> {
        self.google.get(source)?.get(uid)
    }

    /// The last day a Google task can be done on, where it has one.
    pub fn deadline(&self, key: &TaskKey) -> Option<NaiveDate> {
        self.google_of(&key.source, &key.uid)?.deadline
    }

    /// The page of a Google task, or Google Tasks itself while its page is not known.
    pub fn google_page(&self, key: &TaskKey) -> &str {
        self.google_of(&key.source, &key.uid)
            .and_then(|e| e.link.as_deref())
            .unwrap_or(google::PAGE)
    }

    /// Notes that write number `job` to these lists is under way.
    pub fn writing(&mut self, job: u64, lists: Vec<String>) {
        self.writing.insert(job, lists);
    }

    /// Notes that write `job` is done, and returns the lists it was to.
    pub fn wrote(&mut self, job: u64) -> Vec<String> {
        let lists = self.writing.remove(&job).unwrap_or_default();
        let now = Instant::now();
        self.written
            .extend(lists.iter().map(|list| (list.clone(), now)));
        lists
    }

    /// Whether a read of `list` that began at `began` may lack a change the views already show.
    fn lacks_a_change(&self, list: &str, began: Instant) -> bool {
        self.writing
            .values()
            .any(|lists| lists.iter().any(|l| l == list))
            || self.written.get(list).is_some_and(|done| began < *done)
    }

    /// Takes freshly read lists. `backend` names each list's EDS backend; `extras` holds what lists
    /// cannot store. A list whose read failed keeps what it had, and so does one read before or during a write
    /// to it: the read that follows the write brings it up to date. Returns the lists taken.
    pub fn apply(
        &mut self,
        reads: Vec<(String, Result<TaskRead, Error>)>,
        zone: Tz,
        extras: &Extras,
        backend: impl Fn(&str) -> String,
    ) -> Vec<String> {
        self.zone = zone;
        let mut taken = Vec::new();
        for (source, read) in reads {
            self.waiting.remove(&source);
            let Ok(read) = read else {
                continue;
            };
            if read.began.is_some_and(|b| self.lacks_a_change(&source, b)) {
                continue;
            }
            let caps = caps_of(&source, &backend(&source), read.writable);
            let tasks = read
                .todos
                .into_iter()
                .filter_map(|raw| {
                    let mut task = ical::parse_todo_in(&raw.ics, &zone).ok()?;
                    // A changed single occurrence belongs to its series, which is the row.
                    if task.extra_props.iter().any(|p| p.name == "RECURRENCE-ID") {
                        return None;
                    }
                    task.list.clone_from(&source);
                    if task.uid.is_empty() {
                        task.uid = raw.uid;
                    }
                    extras.apply(&mut task, &caps);
                    Some(Stored { task, ics: raw.ics })
                })
                .collect();
            self.lists.insert(
                source.clone(),
                List {
                    stale: false,
                    caps: Some(caps),
                    tasks,
                },
            );
            self.follow_list(&source, extras);
            taken.push(source);
        }
        taken
    }

    /// Puts what is kept now on every task, as after another program wrote it: a time, a repeat or a flag its
    /// list cannot store is in no read of the list.
    pub fn reapply(&mut self, extras: &Extras) {
        for list in self.lists.values_mut() {
            let Some(caps) = list.caps else { continue };
            list.tasks
                .iter_mut()
                .for_each(|s| extras.reapply(&mut s.task, &caps));
        }
        self.follow(extras);
    }

    /// The tasks of `source` as its list holds them, series' entries left out, when the list stores no repeat:
    /// what `reminders_core::waiting` is told of.
    pub fn without_repeat(&self, source: &str) -> Option<Vec<Task>> {
        let list = self.lists.get(source)?;
        if list.caps?.repeat {
            return None;
        }
        let own = list.tasks.iter().filter(|s| !is_entry(&s.task.uid));
        Some(own.map(|s| s.task.clone()).collect())
    }

    /// Puts the followed series of a list on its tasks: the entries, which have no text of their own, and the
    /// copies' repeat.
    fn follow_list(&mut self, source: &str, extras: &Extras) {
        let zone = self.zone;
        let Some(list) = self.lists.get_mut(source) else {
            return;
        };
        list.tasks.retain(|s| !is_entry(&s.task.uid));
        let mut tasks: Vec<Task> = list.tasks.iter().map(|s| s.task.clone()).collect();
        extras.show(source, &mut tasks, &zone);
        let mut texts = std::mem::take(&mut list.tasks).into_iter();
        list.tasks = tasks
            .into_iter()
            .map(|task| Stored {
                ics: texts.next().map(|s| s.ics).unwrap_or_default(),
                task,
            })
            .collect();
    }

    /// `follow_list` for every list, after a change to a task or to what `extras` keeps.
    pub fn follow(&mut self, extras: &Extras) {
        let lists: Vec<String> = self.lists.keys().cloned().collect();
        for source in lists {
            self.follow_list(&source, extras);
        }
    }

    /// The tasks of each list that has been read, for `Extras::catch_up`.
    fn read_lists(&self) -> impl Iterator<Item = (&str, Vec<Task>)> {
        self.lists.iter().filter(|(_, l)| !l.stale).map(|(id, l)| {
            (
                id.as_str(),
                l.tasks.iter().map(|s| s.task.clone()).collect(),
            )
        })
    }

    /// Whether a finished copy read has moved a series on further than `extras` has it.
    pub fn behind(&self, extras: &Extras) -> bool {
        self.read_lists()
            .any(|(id, tasks)| !follow(extras, id, &tasks, &self.zone).moved.is_empty())
    }

    /// Moves the series past the finished copies read. For use inside `Extras::update`.
    pub fn catch_up(&self, extras: &mut Extras) {
        for (id, tasks) in self.read_lists() {
            extras.catch_up(id, &tasks, &self.zone);
        }
    }

    /// Notes the lists a read was just asked for.
    pub fn asked<'a>(&mut self, lists: impl IntoIterator<Item = &'a str>) {
        self.waiting = lists.into_iter().map(str::to_string).collect();
    }

    /// True while a list has not answered.
    pub fn loading(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Takes the lists of an earlier run's copy. Their tasks show and cannot be changed until read.
    pub(crate) fn restore(
        &mut self,
        lists: Vec<ListCopy>,
        zone: Tz,
        extras: &Extras,
        backend: impl Fn(&str) -> String,
    ) {
        let uids: Vec<String> = lists.iter().map(|l| l.uid.clone()).collect();
        let reads = lists
            .into_iter()
            .map(|l| {
                let read = TaskRead {
                    todos: l.todos,
                    writable: true,
                    began: None,
                };
                (l.uid, Ok(read))
            })
            .collect();
        self.apply(reads, zone, extras, backend);
        for uid in uids {
            if let Some(list) = self.lists.get_mut(&uid) {
                list.stale = true;
            }
        }
    }

    /// Of each list, the tasks a view of the days [from, to) draws: due in them, or open and due before.
    pub(crate) fn dated(&self, from: NaiveDate, to: NaiveDate) -> Vec<ListCopy> {
        let mut out: Vec<ListCopy> = self
            .lists
            .iter()
            .map(|(uid, list)| ListCopy {
                uid: uid.clone(),
                todos: list
                    .tasks
                    .iter()
                    // No list holds an entry: it is made again from the kept series. An open copy stays
                    // whatever its date, as it stands in for the entry.
                    .filter(|s| {
                        let drawn = |day| day < to && (day >= from || !s.task.done);
                        !is_entry(&s.task.uid)
                            && (s.task.due.is_some_and(|due| {
                                (s.task.followed.is_some() && !s.task.done) || drawn(due.date())
                            }) || self
                                .google_of(uid, &s.task.uid)
                                .and_then(|e| e.deadline)
                                .is_some_and(drawn))
                    })
                    .map(|s| RawTodo {
                        uid: s.task.uid.clone(),
                        ics: s.ics.clone(),
                    })
                    .collect(),
            })
            .collect();
        out.sort_by(|a, b| a.uid.cmp(&b.uid));
        out
    }

    /// Forgets the lists that are not in `live`.
    pub fn retain(&mut self, live: &HashSet<&str>) {
        self.lists.retain(|id, _| live.contains(id.as_str()));
        self.waiting.retain(|id| live.contains(id.as_str()));
    }

    /// How many tasks the list holds, completed ones included; 0 before it has been read.
    pub fn count(&self, source: &str) -> usize {
        self.lists.get(source).map_or(0, |l| l.tasks.len())
    }

    /// What the list can keep, once it has been read. A list still shown from the copy takes no changes.
    pub fn caps(&self, source: &str) -> Option<Caps> {
        let list = self.lists.get(source)?;
        let mut caps = list.caps?;
        caps.writable &= !list.stale;
        Some(caps)
    }

    /// True when EDS says the list cannot be changed.
    pub fn server_read_only(&self, source: &str) -> bool {
        self.lists
            .get(source)
            .and_then(|l| l.caps)
            .is_some_and(|c| !c.writable)
    }

    pub fn get(&self, key: &TaskKey) -> Option<&Stored> {
        self.lists
            .get(&key.source)?
            .tasks
            .iter()
            .find(|s| s.task.uid == key.uid)
    }

    /// Puts `task` in place of the stored one, ahead of the read that will confirm it.
    pub fn replace(&mut self, task: Task, ics: String) {
        if let Some(slot) = self
            .lists
            .get_mut(&task.list)
            .and_then(|l| l.tasks.iter_mut().find(|s| s.task.uid == task.uid))
        {
            *slot = Stored { task, ics };
        }
    }

    /// The tasks whose parent is `key`, by their order.
    pub fn subtasks(&self, key: &TaskKey) -> Vec<&Task> {
        let Some(list) = self.lists.get(&key.source) else {
            return Vec::new();
        };
        let mut out: Vec<&Task> = list
            .tasks
            .iter()
            .map(|s| &s.task)
            .filter(|t| t.parent.as_deref() == Some(&key.uid))
            .collect();
        out.sort_by_key(|t| (t.order, t.title.clone()));
        out
    }

    /// Whether a task due before `today` is also listed on it: while it is open, and for the rest of the
    /// day it is checked off on, so it does not leave from under the pointer.
    fn carried(&self, task: &Task, due: NaiveDate, today: NaiveDate) -> bool {
        due < today && (!task.done || self.done_on(task, today))
    }

    fn done_on(&self, task: &Task, day: NaiveDate) -> bool {
        task.completed
            .is_some_and(|c| c.with_timezone(&self.zone).date_naive() == day)
    }

    fn visible<'a, 's, F: Fn(&str) -> bool>(
        &'a self,
        shown: &'s F,
    ) -> impl Iterator<Item = (&'a String, &'a Task)> + use<'a, 's, F> {
        self.lists
            .iter()
            .filter(move |(id, _)| self.show && shown(id))
            .flat_map(|(id, l)| l.tasks.iter().map(move |s| (id, &s.task)))
            .filter(|(_, t)| t.status != Status::Cancelled && (!t.done || self.show_completed))
    }

    /// The visible tasks with a due.
    fn due<'a, 's, F: Fn(&str) -> bool>(
        &'a self,
        shown: &'s F,
    ) -> impl Iterator<Item = (&'a String, &'a Task, NaiveDate)> + use<'a, 's, F> {
        self.visible(shown)
            .filter_map(|(id, t)| Some((id, t, t.due?.date())))
    }

    /// The visible tasks with a deadline, but for those done before `today`.
    fn with_deadline<'a, 's, F: Fn(&str) -> bool>(
        &'a self,
        today: NaiveDate,
        shown: &'s F,
    ) -> impl Iterator<Item = (&'a String, &'a Task, NaiveDate)> + use<'a, 's, F> {
        self.visible(shown)
            .filter(move |(_, t)| !t.done || self.done_on(t, today))
            .filter_map(|(id, t)| Some((id, t, self.google_of(id, &t.uid)?.deadline?)))
    }

    /// The tasks of `day`: those due on it, those with their deadline on it and, on today, the ones carried over
    /// from earlier days. Overdue ones come first, then the untimed, then by time. A day lists a task once, for
    /// its due before its deadline.
    pub fn on_day(
        &self,
        day: NaiveDate,
        now: NaiveDateTime,
        shown: impl Fn(&str) -> bool,
    ) -> Vec<Item<'_>> {
        let today = now.date();
        let mut out: Vec<(Option<NaiveDate>, Item<'_>)> = self
            .due(&shown)
            .filter_map(|(source, task, due)| {
                let carried = day == today && self.carried(task, due, today);
                let later = (due != day && !carried)
                    .then(|| self.comes_on(task, day, day))
                    .flatten();
                if due != day && !carried && later.is_none() {
                    return None;
                }
                let item = Item {
                    key: TaskKey {
                        source: source.clone(),
                        uid: task.uid.clone(),
                    },
                    task,
                    time: later.unwrap_or(task.due?).time().filter(|_| !carried),
                    overdue: later.is_none()
                        && !task.done
                        && task.due.is_some_and(|d| d.is_overdue(now)),
                    carried: carried && !task.done,
                    later: later.is_some(),
                    deadline: false,
                };
                Some((carried.then_some(due), item))
            })
            .collect();
        for (source, task, last) in self.with_deadline(today, &shown) {
            let carried = day == today && last < today;
            let key = TaskKey {
                source: source.clone(),
                uid: task.uid.clone(),
            };
            // A date its repeat comes to gives way: the deadline is the task's own.
            if last != day && !carried || out.iter().any(|(_, i)| i.key == key && !i.later) {
                continue;
            }
            out.retain(|(_, i)| i.key != key);
            let item = Item {
                key,
                task,
                time: None,
                overdue: !task.done && last < today,
                carried: carried && !task.done,
                later: false,
                deadline: true,
            };
            out.push((carried.then_some(last), item));
        }
        out.sort_by(|(a, x), (b, y)| {
            // `false` sorts first: carried tasks have a date.
            (a.is_none(), *a, x.time, &x.task.title, &x.key.uid).cmp(&(
                b.is_none(),
                *b,
                y.time,
                &y.task.title,
                &y.key.uid,
            ))
        });
        out.into_iter().map(|(_, i)| i).collect()
    }

    /// The first date after its due that an open repeating task comes to within [from, last].
    fn comes_on(&self, task: &Task, from: NaiveDate, last: NaiveDate) -> Option<Due> {
        later_dates(task, from, last.succ_opt()?, 1, &self.zone)
            .first()
            .copied()
    }

    /// The days that list a task.
    pub fn days(&self, today: NaiveDate, shown: impl Fn(&str) -> bool) -> BTreeSet<NaiveDate> {
        let mut out = BTreeSet::new();
        for (_, task, day) in self.due(&shown).chain(self.with_deadline(today, &shown)) {
            out.insert(day);
            if self.carried(task, day, today) {
                out.insert(today);
            }
        }
        out
    }

    /// The days within [first, last] that a repeating task comes to after its due.
    pub fn later_days(
        &self,
        first: NaiveDate,
        last: NaiveDate,
        shown: impl Fn(&str) -> bool,
    ) -> BTreeSet<NaiveDate> {
        let Some(end) = last.succ_opt() else {
            return BTreeSet::new();
        };
        self.due(&shown)
            .flat_map(|(_, task, _)| later_dates(task, first, end, usize::MAX, &self.zone))
            .map(|due| due.date())
            .collect()
    }
}

/// The top of each timed task's row in a day column, in minutes from midnight, for tasks due at `times`
/// (in order). A row covers neither another row nor the first line of an event, which holds its title;
/// it moves down until it is clear. Tasks take no room from events.
pub fn place(times: &[NaiveTime], events: &[Slot]) -> Vec<u32> {
    use chrono::Timelike;
    let last = 24 * 60 - ROW_MINUTES;
    let mut starts: Vec<u32> = events.iter().map(|e| e.start).collect();
    starts.sort_unstable();
    let mut free = 0;
    times
        .iter()
        .map(|t| {
            let mut top = (t.hour() * 60 + t.minute()).max(free);
            for &start in &starts {
                if start < top + ROW_MINUTES && top < start + ROW_MINUTES {
                    top = start + ROW_MINUTES;
                }
            }
            let top = top.min(last);
            free = top + ROW_MINUTES;
            top
        })
        .collect()
}

#[cfg(test)]
mod deadlines;

mod delete;

#[cfg(test)]
mod tests {
    use chrono_tz::America::New_York;

    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, d).unwrap()
    }

    /// Wednesday 10 March 2027, 09:41.
    fn now() -> NaiveDateTime {
        day(10).and_hms_opt(9, 41, 0).unwrap()
    }

    fn raw(uid: &str, body: &str) -> RawTodo {
        RawTodo {
            uid: uid.into(),
            ics: format!("BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY:{uid}\r\n{body}END:VTODO\r\n"),
        }
    }

    fn book(todos: Vec<RawTodo>) -> TaskBook {
        let mut b = TaskBook::default();
        let read = TaskRead {
            todos,
            writable: true,
            began: None,
        };
        b.apply(
            vec![("list".into(), Ok(read))],
            New_York,
            &Extras::default(),
            |_| "local".into(),
        );
        b
    }

    fn sample() -> TaskBook {
        let ny = ";TZID=America/New_York";
        book(vec![
            raw("old", "DUE;VALUE=DATE:20270305\r\n"),
            raw(
                "old-done",
                "DUE;VALUE=DATE:20270305\r\nSTATUS:COMPLETED\r\n",
            ),
            raw("early", &format!("DUE{ny}:20270310T080000\r\n")),
            raw("late", &format!("DUE{ny}:20270310T170000\r\n")),
            raw("day", "DUE;VALUE=DATE:20270310\r\n"),
            raw("gone", "DUE;VALUE=DATE:20270310\r\nSTATUS:CANCELLED\r\n"),
            raw("undated", ""),
        ])
    }

    fn names(items: &[Item<'_>]) -> Vec<(String, Option<u32>, bool)> {
        use chrono::Timelike;
        items
            .iter()
            .map(|i| (i.task.title.clone(), i.time.map(|t| t.hour()), i.overdue))
            .collect()
    }

    fn all(_: &str) -> bool {
        true
    }

    #[test]
    fn a_task_stays_on_its_due_day_and_only_open_ones_are_carried() {
        let b = sample();
        let fifth: Vec<String> = b
            .on_day(day(5), now(), all)
            .iter()
            .map(|i| i.task.title.clone())
            .collect();
        assert_eq!(fifth, ["old", "old-done"]);
        assert!(b.on_day(day(11), now(), all).is_empty());
        assert_eq!(
            b.days(day(10), all).into_iter().collect::<Vec<_>>(),
            [day(5), day(10)]
        );
        let only_old = book(vec![raw("old", "DUE;VALUE=DATE:20270305\r\n")]);
        assert_eq!(only_old.days(day(10), all).len(), 2);
    }

    #[test]
    fn an_overdue_task_checked_off_today_stays_on_today() {
        let done =
            |at: &str| format!("DUE;VALUE=DATE:20270305\r\nSTATUS:COMPLETED\r\nCOMPLETED:{at}\r\n");
        // 03:00 UTC on the 10th is still the 9th in New York.
        let b = book(vec![
            raw("today", &done("20270310T140000Z")),
            raw("yesterday", &done("20270310T030000Z")),
        ]);
        let got: Vec<String> = b
            .on_day(day(10), now(), all)
            .iter()
            .map(|i| i.task.title.clone())
            .collect();
        assert_eq!(got, ["today"]);
    }

    #[test]
    fn a_time_a_list_cannot_keep_comes_from_the_extras() {
        let mut extras = Extras::default();
        let mut t = Task::new("x");
        t.uid = "g".into();
        t.due = Some(reminders_core::Due::DateTime(
            day(10).and_hms_opt(15, 0, 0).unwrap(),
        ));
        extras.strip(&t, &Caps::DATE_ONLY);
        let mut b = TaskBook::default();
        let read = TaskRead {
            todos: vec![raw("g", "DUE;VALUE=DATE:20270310\r\n")],
            writable: true,
            began: None,
        };
        b.apply(vec![("list".into(), Ok(read))], New_York, &extras, |_| {
            "gtasks".into()
        });
        let items = b.on_day(day(10), now(), all);
        assert_eq!(items[0].time, NaiveTime::from_hms_opt(15, 0, 0));
    }

    #[test]
    fn a_task_is_the_same_until_its_words_state_or_day_change() {
        let read = |body: &str| {
            let text = format!("BEGIN:VTODO\r\nUID:t\r\n{body}END:VTODO\r\n");
            ical::parse_todo_in(&text, &New_York).unwrap()
        };
        let task = read("SUMMARY:Bill\r\nDUE;TZID=America/New_York:20270310T090000\r\n");
        // A list that keeps dates only, and stamps what it stores.
        assert!(same_task(
            &task,
            &read("SUMMARY:Bill\r\nDUE;VALUE=DATE:20270310\r\nLAST-MODIFIED:20270310T140000Z\r\n")
        ));
        for other in [
            "SUMMARY:Water bill\r\nDUE;VALUE=DATE:20270310\r\n",
            "SUMMARY:Bill\r\nDUE;VALUE=DATE:20270311\r\n",
            "SUMMARY:Bill\r\nDUE;VALUE=DATE:20270310\r\nSTATUS:COMPLETED\r\n",
            "SUMMARY:Bill\r\nDUE;VALUE=DATE:20270310\r\nDESCRIPTION:Ask Ana\r\n",
        ] {
            assert!(!same_task(&task, &read(other)), "{other}");
        }
    }

    /// A Google list with the finished copy of Monday the 1st and `open` beside it, and a weekly series set on it.
    fn followed(open: Vec<RawTodo>) -> (TaskBook, Extras) {
        let mut extras = Extras::default();
        let mut seed = ical::parse_todo_in(
            &raw("seed", "DUE;VALUE=DATE:20270301\r\nSTATUS:COMPLETED\r\n").ics,
            &New_York,
        )
        .unwrap();
        seed.list = "list".into();
        seed.repeat = Some(reminders_core::Repeat::from_rrule("FREQ=WEEKLY"));
        let _ = extras.strip(&seed, &Caps::DATE_ONLY);
        let mut todos = vec![raw(
            "seed",
            "DUE;VALUE=DATE:20270301\r\nSTATUS:COMPLETED\r\n",
        )];
        todos.extend(open);
        let mut b = TaskBook::default();
        let read = TaskRead {
            todos,
            writable: true,
            began: None,
        };
        b.apply(vec![("list".into(), Ok(read))], New_York, &extras, |_| {
            "gtasks".into()
        });
        (b, extras)
    }

    /// A copy of the series' task: its title under another UID.
    fn copy(uid: &str, body: &str) -> RawTodo {
        let mut t = raw("seed", body);
        t.ics = t.ics.replace("UID:seed", &format!("UID:{uid}"));
        t.uid = uid.into();
        t
    }

    /// The open rows of a day: whether each is the entry, and whether it is drawn ahead.
    fn open_on(b: &TaskBook, d: u32) -> Vec<(bool, bool, bool)> {
        b.on_day(day(d), now(), all)
            .iter()
            .filter(|i| !i.task.done)
            .map(|i| (is_entry(&i.key.uid), i.later, i.overdue))
            .collect()
    }

    #[test]
    fn an_entry_shows_on_its_date_and_its_later_dates_are_drawn_ahead() {
        let (mut b, _) = followed(Vec::new());
        // Due on the 8th, two days before today.
        assert_eq!(open_on(&b, 8), [(true, false, true)]);
        assert_eq!(open_on(&b, 15), [(true, true, false)]);
        assert_eq!(open_on(&b, 22), [(true, true, false)]);
        assert!(open_on(&b, 16).is_empty());
        let days: Vec<NaiveDate> = b.later_days(day(1), day(29), all).into_iter().collect();
        assert_eq!(days, [day(15), day(22), day(29)]);
        assert!(b.later_days(day(1), day(29), |_| false).is_empty());
        b.show = false;
        assert!(open_on(&b, 15).is_empty());
        assert!(b.later_days(day(1), day(29), all).is_empty());
    }

    #[test]
    fn a_repeating_task_of_a_list_that_stores_repeats_draws_ahead_too() {
        let b = book(vec![raw(
            "bill",
            "DUE;TZID=America/New_York:20270312T170000\r\nRRULE:FREQ=WEEKLY\r\n",
        )]);
        let ahead = b.on_day(day(19), now(), all);
        assert_eq!(names(&ahead), [("bill", Some(17), false)].map(owned));
        assert!(ahead[0].later);
        assert!(!b.on_day(day(12), now(), all)[0].later);
        assert!(b.on_day(day(5), now(), all).is_empty());
    }

    fn owned((n, t, o): (&str, Option<u32>, bool)) -> (String, Option<u32>, bool) {
        (n.to_string(), t, o)
    }

    #[test]
    fn the_copy_on_disk_holds_no_entry_and_shows_it_again_from_the_series() {
        let (b, extras) = followed(Vec::new());
        let held = b.dated(day(1), day(29));
        assert_eq!(held[0].todos.len(), 1, "{:?}", held[0].todos);
        assert_eq!(held[0].todos[0].uid, "seed");
        let mut again = TaskBook::default();
        again.restore(held, New_York, &extras, |_| "gtasks".into());
        assert_eq!(open_on(&again, 8), [(true, false, true)]);
        // An open copy stands in for the entry, so it is kept however far off it is.
        let (b, _) = followed(vec![copy("next", "DUE;VALUE=DATE:20270601\r\n")]);
        let uids: Vec<String> = b.dated(day(1), day(29))[0]
            .todos
            .iter()
            .map(|t| t.uid.clone())
            .collect();
        assert_eq!(uids, ["seed", "next"]);
    }

    #[test]
    fn a_copy_finished_elsewhere_moves_the_series_on_once_it_is_read() {
        let (b, mut extras) = followed(vec![copy(
            "next",
            "DUE;VALUE=DATE:20270308\r\nSTATUS:COMPLETED\r\n",
        )]);
        assert_eq!(open_on(&b, 15), [(true, false, false)]);
        // The series as kept is still on the 8th.
        let mut kept = Extras::default();
        let mut seed = reminders_core::Task::new("seed");
        seed.uid = "x".into();
        seed.list = "list".into();
        seed.due = Some(Due::Date(day(8)));
        seed.repeat = Some(reminders_core::Repeat::from_rrule("FREQ=WEEKLY"));
        let _ = kept.strip(&seed, &Caps::DATE_ONLY);
        assert!(b.behind(&kept));
        b.catch_up(&mut kept);
        assert_eq!(
            kept.series("followed-series:x").map(|s| s.next),
            Some(Due::Date(day(15)))
        );
        assert!(!b.behind(&kept));
        // The one that was shown from has nothing left to keep either once caught up.
        b.catch_up(&mut extras);
        assert!(!b.behind(&extras));
    }

    #[test]
    fn a_change_is_not_taken_back_by_a_read_that_began_before_it_was_written() {
        let read = |title: &str, began: Instant| {
            let ics = format!("BEGIN:VTODO\r\nUID:t\r\nSUMMARY:{title}\r\nEND:VTODO\r\n");
            let todos = vec![RawTodo {
                uid: "t".into(),
                ics,
            }];
            let read = TaskRead {
                todos,
                writable: true,
                began: Some(began),
            };
            vec![("a".to_string(), Ok(read))]
        };
        let take = |book: &mut TaskBook, reads| {
            book.apply(reads, New_York, &Extras::default(), |_| "local".into())
        };
        let title = |book: &TaskBook| {
            let key = TaskKey {
                source: "a".into(),
                uid: "t".into(),
            };
            book.get(&key).unwrap().task.title.clone()
        };
        let mut book = TaskBook::default();
        let before = Instant::now();
        take(&mut book, read("old", before));
        assert_eq!(title(&book), "old");

        book.writing(1, vec!["a".into()]);
        // Asked while the write waits its turn.
        let during = Instant::now();
        take(&mut book, read("during", during));
        assert_eq!(title(&book), "old");
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert_eq!(book.wrote(1), ["a"]);
        for late in [before, during] {
            take(&mut book, read("late", late));
            assert_eq!(title(&book), "old");
        }
        take(&mut book, read("new", Instant::now()));
        assert_eq!(title(&book), "new");
    }
}
