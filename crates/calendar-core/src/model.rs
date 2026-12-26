//! What the views draw: the events of the calendars that are shown, placed on days.
//!
//! The model owns no GUI types. The app feeds it EDS replies, the settings and the clock, and asks it
//! for the layout of the current view.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use chrono_tz::Tz;
use eds_calendar::ical::Reply as Answer;
use eds_calendar::{CalendarRead, Error, Event, Kind, Source, Status};

use crate::colors;
use crate::pack::{self, Bar, Span, Timed};
use crate::range::{self, ViewKind};
use crate::tasks::{Item, TaskBook};

/// An event occurrence's identity: its calendar, its UID and its own start. Stable across reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EventKey {
    pub source: String,
    pub uid: String,
    pub start: NaiveDateTime,
    /// The start a moved occurrence replaces. It tells it from another one of its series at the same time.
    pub replaces: Option<NaiveDateTime>,
}

/// Whom a calendar's server tells when an event is changed or removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// The guests of an event the user organizes.
    Guests,
    /// The organizer of an invitation.
    Organizer,
}

/// What a staged delete takes off the views while it waits to be committed or undone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suppress {
    /// One occurrence of a repeating event.
    Occurrence(EventKey),
    /// Every occurrence of a UID in one calendar.
    Series { source: String, uid: String },
    /// The occurrences of a UID that start at `from` or later.
    SeriesFrom {
        source: String,
        uid: String,
        from: NaiveDateTime,
    },
}

impl Suppress {
    fn covers(&self, k: &EventKey) -> bool {
        match self {
            Suppress::Occurrence(o) => o == k,
            Suppress::Series { source, uid } => *source == k.source && *uid == k.uid,
            Suppress::SeriesFrom { source, uid, from } => {
                *source == k.source && *uid == k.uid && k.start >= *from
            }
        }
    }
}

/// An event with the days it covers in the shown zone.
#[derive(Clone, Debug)]
pub struct Entry {
    pub key: EventKey,
    pub event: Event,
    /// Local start and end; an all-day event's end is the exclusive end date at midnight.
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    /// The first and last local day it touches.
    pub first: NaiveDate,
    pub last: NaiveDate,
    /// True when it is drawn as a bar across days: all-day, or 24 hours or longer.
    pub as_bar: bool,
}

/// The entry for an event read from a calendar, with its days in `zone`.
pub fn make_entry(event: Event, zone: Tz) -> Entry {
    let (start, end) = event.local_span(zone);
    let first = start.date();
    // The end is exclusive: an event ending at midnight does not touch the next day.
    let last = if end > start {
        (end - Duration::seconds(1)).date()
    } else {
        first
    };
    let as_bar = event.all_day || end - start >= Duration::hours(24);
    Entry {
        key: EventKey {
            source: event.source.clone(),
            uid: event.uid.clone(),
            start: event.start,
            replaces: event.recurrence_id,
        },
        event,
        start,
        end,
        first,
        last,
        as_bar,
    }
}

/// A timed event placed inside one day column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Index into [`Model::entries`].
    pub entry: usize,
    /// Minutes from midnight of that day.
    pub start: u32,
    pub end: u32,
    /// Position across the column, as fractions of its width.
    pub left: f32,
    pub width: f32,
}

/// Week or Day: bars on top, timed events below.
#[derive(Clone, Debug, Default)]
pub struct GridLayout {
    pub days: Vec<NaiveDate>,
    /// Bars of the all-day row; `id` is an entry index.
    pub bars: Vec<Bar>,
    pub bar_rows: usize,
    /// One list of slots per day.
    pub columns: Vec<Vec<Slot>>,
}

#[derive(Clone, Debug)]
pub struct MonthWeek {
    pub days: [NaiveDate; 7],
    pub bars: Vec<Bar>,
    pub bar_rows: usize,
    /// Timed events by day, by start time; entry indexes.
    pub timed: [Vec<usize>; 7],
}

/// Which view the model is showing and what it should read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub kind: ViewKind,
    pub anchor: NaiveDate,
}

/// What to read: a call for `Request::Events`.
#[derive(Clone, Debug)]
pub struct ReadPlan {
    pub seq: u64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub sources: Vec<Source>,
}

mod copy;

pub struct Model {
    pub zone: Tz,
    pub week_start: Weekday,
    pub view: ViewKind,
    pub anchor: NaiveDate,
    pub today: NaiveDate,
    pub now: NaiveDateTime,
    pub selected: Option<EventKey>,
    pub tasks: TaskBook,
    suppressed: Vec<Suppress>,
    hidden: HashSet<String>,
    /// Colors kept here because EDS would not take them, by source UID.
    own_colors: BTreeMap<String, String>,
    sources: Vec<Source>,
    read_only: HashSet<String>,
    failed: HashSet<String>,
    /// Per calendar: the user's address there and whether its server sends invitations.
    scheduling: HashMap<String, (String, bool)>,
    by_source: HashMap<String, Vec<Entry>>,
    entries: Vec<Entry>,
    /// The days [from, to) the stored events cover.
    covered: Option<(NaiveDate, NaiveDate)>,
    pending: Option<(u64, NaiveDate, NaiveDate)>,
    seq: u64,
    /// The range of the latest read, and the first read whose answers are still taken.
    asked: Option<(NaiveDate, NaiveDate)>,
    floor: u64,
    /// The calendars the latest read has had no answer from.
    waiting: HashSet<String>,
    /// The calendars whose events come from the copy of an earlier run, not yet from EDS.
    stale: HashSet<String>,
}

impl Model {
    pub fn new(zone: Tz, week_start: Weekday, now: NaiveDateTime) -> Model {
        Model {
            zone,
            week_start,
            view: ViewKind::Week,
            anchor: now.date(),
            today: now.date(),
            now,
            selected: None,
            tasks: TaskBook::default(),
            suppressed: Vec::new(),
            hidden: HashSet::new(),
            own_colors: BTreeMap::new(),
            sources: Vec::new(),
            read_only: HashSet::new(),
            failed: HashSet::new(),
            scheduling: HashMap::new(),
            by_source: HashMap::new(),
            entries: Vec::new(),
            covered: None,
            pending: None,
            seq: 0,
            asked: None,
            floor: 0,
            waiting: HashSet::new(),
            stale: HashSet::new(),
        }
    }

    /// Moves the model to the computer's new time zone, `now` being the wall-clock time there. False,
    /// changing nothing, when the zone is the one already held; otherwise the caller reads again.
    pub fn set_zone(&mut self, zone: Tz, now: NaiveDateTime) -> bool {
        if zone == self.zone {
            return false;
        }
        self.zone = zone;
        self.tick(now);
        true
    }

    pub fn tick(&mut self, now: NaiveDateTime) {
        self.now = now;
        self.today = now.date();
    }

    // Sources.

    /// Replaces the source list. Task lists are kept apart; calendars EDS has disabled are dropped.
    /// Returns false, changing nothing, when the list is the one already held.
    pub fn set_sources(&mut self, list: Vec<Source>) -> bool {
        let mut list: Vec<Source> = list.into_iter().filter(|s| s.enabled).collect();
        colors::apply(&mut list, &self.own_colors);
        if list == self.sources {
            return false;
        }
        self.sources = list;
        let live: HashSet<&str> = self.sources.iter().map(|s| s.uid.as_str()).collect();
        self.by_source.retain(|uid, _| live.contains(uid.as_str()));
        self.read_only.retain(|uid| live.contains(uid.as_str()));
        self.stale.retain(|uid| live.contains(uid.as_str()));
        self.tasks.retain(&live);
        self.rebuild();
        // A calendar that appeared has no events yet.
        self.covered = None;
        self.pending = None;
        self.asked = None;
        self.waiting.clear();
        self.drop_older();
        true
    }

    pub fn set_own_colors(&mut self, own: BTreeMap<String, String>) {
        self.own_colors = own;
    }

    /// Shows a source in `color` at once, ahead of the read that confirms it.
    pub fn set_color(&mut self, uid: &str, color: &str) {
        if let Some(s) = self.sources.iter_mut().find(|s| s.uid == uid) {
            s.color = Some(color.to_string());
        }
    }

    /// The calendars a new event can be added to: shown or not, but not read-only.
    pub fn writable_calendars(&self) -> impl Iterator<Item = &Source> {
        self.calendars().filter(|s| !self.server_read_only(&s.uid))
    }

    /// The user's addresses in a calendar: the one the calendar reports, then its account's name when that
    /// is an address. An event can name either.
    fn my_addresses(&self, uid: &str) -> impl Iterator<Item = &str> {
        let reported = self.scheduling.get(uid).map(|(a, _)| a.as_str());
        let account = self.source(uid).map(|s| s.account.as_str());
        reported
            .filter(|a| !a.is_empty())
            .into_iter()
            .chain(account.filter(|a| a.contains('@')))
    }

    /// The address the user invites others from.
    pub fn my_address(&self, uid: &str) -> Option<&str> {
        self.my_addresses(uid).next()
    }

    fn is_mine(&self, source: &str, address: &str) -> bool {
        self.my_addresses(source)
            .any(|me| me.eq_ignore_ascii_case(address))
    }

    /// True when the calendar's server tells guests and organizers about changes.
    pub fn sends_invitations(&self, uid: &str) -> bool {
        self.scheduling.get(uid).is_some_and(|(_, sends)| *sends)
    }

    /// Whom the server of the event's calendar tells when the event is changed or removed; None when it
    /// sends nothing or nobody else is on the event.
    pub fn told(&self, e: &Entry) -> Option<Told> {
        let others = e
            .event
            .attendees
            .iter()
            .any(|p| !self.is_mine(&e.key.source, &p.email));
        if !self.sends_invitations(&e.key.source) {
            None
        } else if self.is_invitation(e) {
            Some(Told::Organizer)
        } else {
            others.then_some(Told::Guests)
        }
    }

    /// Whom a change of the event, or its removal, mails. An organizer hears of a removal only: the user's
    /// own notes on an invitation stay with them.
    pub fn tells(&self, e: &Entry, removed: bool) -> Option<Told> {
        self.told(e).filter(|who| removed || *who == Told::Guests)
    }

    /// Whom a change mails that may reach any occurrence of the event's series: like [`Self::tells`], also when only
    /// other occurrences have guests.
    pub fn tells_series(&self, e: &Entry, removed: bool) -> Option<Told> {
        self.tells(e, removed).or_else(|| {
            self.entries
                .iter()
                .filter(|o| o.key.source == e.key.source && o.key.uid == e.key.uid)
                .find_map(|o| self.tells(o, removed))
        })
    }

    /// Whom a change of a stored series in the calendar `source` mails: `events` are the series and its changed
    /// occurrences, on show or not.
    pub fn tells_stored(&self, source: &str, events: &[Event], removed: bool) -> Option<Told> {
        events.iter().find_map(|event| {
            let mut entry = make_entry(event.clone(), self.zone);
            entry.key.source = source.to_string();
            self.tells(&entry, removed)
        })
    }

    /// The calendars the event can be in, its own included. Leaving or joining a
    /// calendar whose server sends invitations would cancel, decline or repeat them, so an event with guests
    /// stays in such a calendar and out of the others like it.
    pub fn calendars_for(&self, e: &Entry) -> impl Iterator<Item = &Source> {
        let own = e.key.source.clone();
        let guests = !e.event.attendees.is_empty();
        self.writable_calendars().filter(move |s| {
            s.uid == own
                || !guests
                || (!self.sends_invitations(&own) && !self.sends_invitations(&s.uid))
        })
    }

    /// The address an invitation asks the user at, and their answer so far; None when the event does not
    /// ask them.
    pub fn my_invitation(&self, e: &Entry) -> Option<(&str, Answer)> {
        if !self.is_invitation(e) {
            return None;
        }
        self.my_addresses(&e.key.source).find_map(|me| {
            e.event
                .attendees
                .iter()
                .find(|p| p.email.eq_ignore_ascii_case(me))
                .map(|p| (me, p.reply))
        })
    }

    pub fn my_answer(&self, e: &Entry) -> Option<Answer> {
        self.my_invitation(e).map(|(_, answer)| answer)
    }

    /// True for an invitation that still waits for the user's answer and is not over.
    pub fn unanswered(&self, e: &Entry) -> bool {
        self.my_answer(e) == Some(Answer::NeedsAction) && !self.is_past(e)
    }

    /// The invitations among `entries` that wait for an answer in shown calendars, soonest first. A series
    /// is listed once, by its next occurrence.
    pub fn pending_invitations<'a>(&self, entries: &'a [Entry]) -> Vec<&'a Entry> {
        let mut waiting: Vec<&Entry> = entries
            .iter()
            .filter(|e| self.drawn(e) && self.unanswered(e))
            .collect();
        waiting.sort_by(|a, b| (a.start, &a.key.uid).cmp(&(b.start, &b.key.uid)));
        let mut seen = std::collections::HashSet::new();
        waiting.retain(|e| seen.insert((e.key.source.as_str(), e.key.uid.as_str())));
        waiting
    }

    /// True for an invitation the user did not organize: it has an organizer and guests, and the organizer
    /// is none of the user's own addresses (with no known address nothing is locked). Its times belong to the
    /// organizer.
    pub fn is_invitation(&self, e: &Entry) -> bool {
        let Some(organizer) = &e.event.organizer else {
            return false;
        };
        !organizer.email.is_empty()
            && !e.event.attendees.is_empty()
            && self.my_address(&e.key.source).is_some()
            && !self.is_mine(&e.key.source, &organizer.email)
    }

    /// The calendar a new event goes to unless the editor says otherwise: the first writable one that is
    /// shown, so the event does not vanish as soon as it is saved; else the first writable one.
    pub fn default_calendar(&self) -> Option<&Source> {
        self.writable_calendars()
            .find(|s| self.is_shown(&s.uid))
            .or_else(|| self.writable_calendars().next())
    }

    /// The event after (`dir` > 0) or before (`dir` < 0) `from` among the ones the view draws, in
    /// time order and without wrapping. With nothing focused yet, the first or the last one. `hidden` holds the
    /// ones, by their place in [`Self::entries`], that found no room.
    pub fn step_focus(
        &self,
        from: Option<&EventKey>,
        dir: i32,
        hidden: &HashSet<usize>,
    ) -> Option<EventKey> {
        let (first, last) = self.visible_days();
        let list: Vec<&Entry> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                self.drawn(e) && e.first <= last && e.last >= first && !hidden.contains(i)
            })
            .map(|(_, e)| e)
            .collect();
        let at = from.and_then(|k| list.iter().position(|e| &e.key == k));
        let next = match (at, dir > 0) {
            (None, true) => 0,
            (None, false) => list.len().checked_sub(1)?,
            (Some(i), true) => (i + 1).min(list.len().checked_sub(1)?),
            (Some(i), false) => i.saturating_sub(1),
        };
        list.get(next).map(|e| e.key.clone())
    }

    pub fn calendars(&self) -> impl Iterator<Item = &Source> {
        self.sources.iter().filter(|s| s.kind == Kind::Calendar)
    }

    pub fn task_lists(&self) -> impl Iterator<Item = &Source> {
        self.sources.iter().filter(|s| s.kind == Kind::TaskList)
    }

    pub fn source(&self, uid: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.uid == uid)
    }

    /// Every calendar and task list.
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub fn has_sources(&self) -> bool {
        !self.sources.is_empty()
    }

    /// True when a calendar comes from an online account or a subscription.
    pub fn has_online_calendar(&self) -> bool {
        self.calendars()
            .any(|s| !s.account.is_empty() || s.subscribed())
    }

    pub fn set_hidden(&mut self, hidden: impl IntoIterator<Item = String>) {
        self.hidden = hidden.into_iter().collect();
    }

    pub fn is_shown(&self, uid: &str) -> bool {
        !self.hidden.contains(uid)
    }

    /// Shows or hides a calendar; returns the hidden list to save.
    pub fn toggle(&mut self, uid: &str) -> Vec<String> {
        if !self.hidden.remove(uid) {
            self.hidden.insert(uid.to_string());
        }
        let mut v: Vec<String> = self.hidden.iter().cloned().collect();
        v.sort();
        v
    }

    /// True when the calendar's events cannot be changed: EDS says so, or they are still the copy of an
    /// earlier run.
    pub fn is_read_only(&self, uid: &str) -> bool {
        self.server_read_only(uid) || self.stale.contains(uid)
    }

    /// True when EDS says the calendar cannot be changed.
    pub fn server_read_only(&self, uid: &str) -> bool {
        self.read_only.contains(uid)
    }

    /// True when the last read of the calendar failed.
    pub fn failed(&self, uid: &str) -> bool {
        self.failed.contains(uid)
    }

    /// True when a calendar that is shown could not be read the last time.
    pub fn any_failed(&self) -> bool {
        self.failed.iter().any(|uid| self.is_shown(uid))
    }

    // Reading.

    /// The days of the current view, first to last.
    pub fn visible_days(&self) -> (NaiveDate, NaiveDate) {
        range::visible(self.anchor, self.view, self.week_start)
    }

    fn wanted(&self) -> (NaiveDate, NaiveDate) {
        let (a, b) = self.visible_days();
        range::read_window(a, b)
    }

    /// The read the current view needs, or None when the stored events already cover it or a read
    /// for it is on its way. `force` asks again regardless.
    pub fn plan_read(&mut self, force: bool) -> Option<ReadPlan> {
        let (a, b) = self.visible_days();
        let end = b + Duration::days(1);
        let covered = self
            .covered
            .is_some_and(|(from, to)| from <= a && end <= to);
        let (from, to) = self.wanted();
        let on_its_way = self.pending.is_some_and(|(_, pf, pt)| pf <= a && end <= pt);
        if !force && (covered || on_its_way) {
            return None;
        }
        if !self.sources.iter().any(|s| s.kind == Kind::Calendar) {
            return None;
        }
        self.seq += 1;
        self.pending = Some((self.seq, from, to));
        if self.asked != Some((from, to)) {
            self.asked = Some((from, to));
            self.floor = self.seq;
        }
        self.waiting = self.calendars().map(|s| s.uid.clone()).collect();
        Some(ReadPlan {
            seq: self.seq,
            from,
            to,
            sources: self.calendars().cloned().collect(),
        })
    }

    /// True when what has been read includes `day`.
    pub fn covers(&self, day: NaiveDate) -> bool {
        self.covered
            .is_some_and(|(from, to)| from <= day && day < to)
    }

    /// True while a calendar has not answered the latest read.
    pub fn loading(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Makes the answers to every read sent so far worthless, as after a write they may not have.
    pub fn drop_older(&mut self) {
        self.floor = self.seq + 1;
    }

    /// Stores a reply, which may answer for some of the calendars asked. Replies for a range that has been
    /// left are dropped; an earlier read of the same range is taken until the newer one answers. A calendar
    /// whose read failed keeps the events it had.
    pub fn apply(
        &mut self,
        seq: u64,
        from: NaiveDate,
        to: NaiveDate,
        calendars: Vec<(String, Result<CalendarRead, Error>)>,
    ) -> bool {
        if seq < self.floor || seq > self.seq {
            return false;
        }
        // Until all have answered, what is stored of a new range covers none of it whole.
        if self.covered != Some((from, to)) {
            self.covered = None;
        }
        for (uid, result) in calendars {
            self.waiting.remove(&uid);
            match result {
                Ok(read) => {
                    self.failed.remove(&uid);
                    self.stale.remove(&uid);
                    if read.writable {
                        self.read_only.remove(&uid);
                    } else {
                        self.read_only.insert(uid.clone());
                    }
                    self.scheduling
                        .insert(uid.clone(), (read.address, read.sends_invitations));
                    let zone = self.zone;
                    let entries = read
                        .events
                        .into_iter()
                        .map(|e| make_entry(e, zone))
                        .collect();
                    self.by_source.insert(uid, entries);
                }
                Err(_) => {
                    self.failed.insert(uid);
                }
            }
        }
        if self.waiting.is_empty() {
            self.covered = Some((from, to));
            self.pending = None;
        }
        self.rebuild();
        true
    }

    fn rebuild(&mut self) {
        let mut all: Vec<Entry> = self.by_source.values().flatten().cloned().collect();
        all.sort_by(|a, b| {
            (a.start, a.end, &a.key.source, &a.key.uid).cmp(&(
                b.start,
                b.end,
                &b.key.source,
                &b.key.uid,
            ))
        });
        all.retain(|e| !self.suppressed.iter().any(|s| s.covers(&e.key)));
        self.entries = all;
    }

    /// Takes events off the views until [`Model::unsuppress`]; reads that arrive meanwhile leave them off.
    pub fn suppress(&mut self, what: Suppress) {
        self.suppressed.push(what);
        self.rebuild();
    }

    /// Puts back what `what` took off, when the stored copies are still there.
    pub fn unsuppress(&mut self, what: &Suppress) {
        self.suppressed.retain(|s| s != what);
        self.rebuild();
    }

    // Reading what is stored.

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// True for an entry a view draws: its calendar is shown and it is not canceled.
    pub fn drawn(&self, e: &Entry) -> bool {
        self.is_shown(&e.key.source) && e.event.status != Status::Canceled
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        let key = self.selected.as_ref()?;
        self.entries.iter().find(|e| &e.key == key)
    }

    /// True when the entry is over: its end is before now (an all-day event, when its last day is before today).
    pub fn is_past(&self, e: &Entry) -> bool {
        if e.event.all_day {
            e.last < self.today
        } else {
            e.end <= self.now
        }
    }

    // Layout.

    /// The layout of Week (seven columns) or Day (one column).
    pub fn grid(&self) -> GridLayout {
        let (first, last) = self.visible_days();
        let days: Vec<NaiveDate> = first.iter_days().take_while(|d| *d <= last).collect();
        let cols = days.len();
        let mut spans = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if self.drawn(e) && e.as_bar && e.last >= first && e.first <= last {
                spans.push(Span {
                    id: i,
                    first: (e.first - first).num_days(),
                    last: (e.last - first).num_days(),
                });
            }
        }
        let bars = pack::pack_bars(&spans, cols);
        let bar_rows = bars.iter().map(|b| b.row + 1).max().unwrap_or(0);
        let columns = days.iter().map(|day| self.day_slots(*day)).collect();
        GridLayout {
            days,
            bars,
            bar_rows,
            columns,
        }
    }

    fn day_slots(&self, day: NaiveDate) -> Vec<Slot> {
        let midnight = day.and_time(NaiveTime::MIN);
        let next = midnight + Duration::days(1);
        let mut timed = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            // The end is exclusive: an event that stops at this day's midnight is not on it.
            let ends_before = e.end < midnight || (e.end == midnight && e.start < midnight);
            if !self.drawn(e) || e.as_bar || ends_before || e.start >= next {
                continue;
            }
            let s = e.start.max(midnight);
            let t = e.end.min(next);
            timed.push(Timed {
                id: i,
                start: minutes(s - midnight),
                end: minutes(t - midnight),
            });
        }
        let placed = pack::cascade(&timed);
        let mut slots: Vec<Slot> = placed
            .iter()
            .map(|p| {
                let t = timed
                    .iter()
                    .find(|t| t.id == p.id)
                    .expect("placed from timed");
                Slot {
                    entry: p.id,
                    start: t.start,
                    end: t.end,
                    left: p.left,
                    width: p.width,
                }
            })
            .collect();
        slots.sort_by_key(|s| (s.start, s.entry));
        slots
    }

    /// The tasks `day` lists, of the task lists that are shown.
    pub fn tasks_on(&self, day: NaiveDate) -> Vec<Item<'_>> {
        self.tasks.on_day(day, self.now, |s| self.is_shown(s))
    }

    /// The days of the current view that have an event or a task drawn on them.
    pub fn busy_days(&self) -> HashSet<NaiveDate> {
        let (first, last) = self.visible_days();
        let tasks = self.tasks.days(self.today, |s| self.is_shown(s));
        let later = self.tasks.later_days(first, last, |s| self.is_shown(s));
        self.entries
            .iter()
            .filter(|e| self.drawn(e) && e.last >= first && e.first <= last)
            .flat_map(|e| {
                e.first
                    .max(first)
                    .iter_days()
                    .take_while(|d| *d <= e.last.min(last))
            })
            .chain(tasks.range(first..=last).copied())
            .chain(later)
            .collect()
    }

    /// The weeks of the month grid around the anchor.
    pub fn month(&self) -> Vec<MonthWeek> {
        range::month_weeks(self.anchor, self.week_start)
            .into_iter()
            .map(|days| {
                let first = days[0];
                let mut spans = Vec::new();
                let mut timed: [Vec<usize>; 7] = Default::default();
                for (i, e) in self.entries.iter().enumerate() {
                    if !self.drawn(e) || e.last < first || e.first > days[6] {
                        continue;
                    }
                    if e.as_bar {
                        spans.push(Span {
                            id: i,
                            first: (e.first - first).num_days(),
                            last: (e.last - first).num_days(),
                        });
                    } else if e.first >= first {
                        let col = (e.first - first).num_days() as usize;
                        timed[col].push(i);
                    }
                }
                let bars = pack::pack_bars(&spans, 7);
                let bar_rows = bars.iter().map(|b| b.row + 1).max().unwrap_or(0);
                MonthWeek {
                    days,
                    bars,
                    bar_rows,
                    timed,
                }
            })
            .collect()
    }

    /// The month of the anchor, for the heading; in Week view the month of the week's fourth day.
    pub fn heading_month(&self) -> (i32, u32) {
        let d = match self.view {
            ViewKind::Day | ViewKind::Month | ViewKind::Year => self.anchor,
            ViewKind::Week => self.visible_days().0 + Duration::days(3),
        };
        (d.year(), d.month())
    }

    // Navigation.

    pub fn go_today(&mut self) {
        self.anchor = self.today;
    }

    pub fn go(&mut self, dir: i32) {
        self.anchor = range::step(self.anchor, self.view, dir);
    }

    pub fn go_to(&mut self, day: NaiveDate) {
        self.anchor = day;
    }
}

fn minutes(d: Duration) -> u32 {
    d.num_minutes().clamp(0, 24 * 60) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::New_York;
    use eds_calendar::ical::parse_events;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn at(day: NaiveDate, h: u32, m: u32) -> NaiveDateTime {
        day.and_hms_opt(h, m, 0).unwrap()
    }

    fn event(source: &str, body: &str) -> Event {
        let text = format!("BEGIN:VEVENT\r\n{body}END:VEVENT\r\n");
        let mut e = parse_events(&text, New_York).remove(0);
        e.source = source.into();
        e
    }

    fn source(uid: &str) -> Source {
        Source {
            uid: uid.into(),
            kind: Kind::Calendar,
            name: uid.into(),
            color: None,
            enabled: true,
            account: String::new(),
            account_uid: String::new(),
            provider: String::new(),
            status: String::new(),
            needs_sign_in: false,
            backend: "local".into(),
            order: 0,
        }
    }

    /// A model on Wednesday 10 March 2027, 09:41 New York, Sunday-first.
    fn model(events: Vec<(&str, Vec<Event>)>) -> Model {
        let mut m = Model::new(New_York, Weekday::Sun, at(d(2027, 3, 10), 9, 41));
        m.set_sources(events.iter().map(|(u, _)| source(u)).collect());
        let plan = m.plan_read(false).expect("a first read is planned");
        let cals = events
            .into_iter()
            .map(|(u, evs)| {
                (
                    u.to_string(),
                    Ok(CalendarRead {
                        events: evs,
                        writable: true,
                        ..CalendarRead::default()
                    }),
                )
            })
            .collect();
        assert!(m.apply(plan.seq, plan.from, plan.to, cals));
        m
    }

    const NY: &str = ";TZID=America/New_York";

    fn timed(uid: &str, title: &str, day: &str, from: &str, to: &str) -> String {
        format!(
            "UID:{uid}\r\nSUMMARY:{title}\r\nDTSTART{NY}:{day}T{from}00\r\nDTEND{NY}:{day}T{to}00\r\n"
        )
    }

    #[test]
    fn a_suppressed_occurrence_or_series_leaves_the_views_until_put_back() {
        let a = event("a", &timed("e1", "One", "20270310", "0900", "1000"));
        let b = event("a", &timed("e2", "Two", "20270310", "1100", "1200"));
        let c = event(
            "b",
            &timed("e1", "Same uid, other calendar", "20270310", "1300", "1400"),
        );
        let mut m = model(vec![("a", vec![a, b]), ("b", vec![c])]);
        let key = m.entries()[0].key.clone();
        assert_eq!(m.entries().len(), 3);
        m.suppress(Suppress::Occurrence(key.clone()));
        let titles = |m: &Model| -> Vec<String> {
            m.entries()
                .iter()
                .map(|e| e.event.summary.clone())
                .collect()
        };
        assert_eq!(titles(&m), ["Two", "Same uid, other calendar"]);
        m.unsuppress(&Suppress::Occurrence(key));
        assert_eq!(m.entries().len(), 3);
        m.suppress(Suppress::Series {
            source: "a".into(),
            uid: "e1".into(),
        });
        assert_eq!(titles(&m), ["Two", "Same uid, other calendar"]);
        // A read that lands while the delete waits does not bring it back.
        let plan = m.plan_read(true).unwrap();
        let again = event("a", &timed("e1", "One", "20270310", "0900", "1000"));
        let two = event("a", &timed("e2", "Two", "20270310", "1100", "1200"));
        let cal = vec![(
            "a".to_string(),
            Ok(CalendarRead {
                events: vec![again, two],
                writable: true,
                ..CalendarRead::default()
            }),
        )];
        assert!(m.apply(plan.seq, plan.from, plan.to, cal));
        assert_eq!(titles(&m), ["Two", "Same uid, other calendar"]);
        // From a start on: an earlier occurrence stays.
        m.unsuppress(&Suppress::Series {
            source: "a".into(),
            uid: "e1".into(),
        });
        m.suppress(Suppress::SeriesFrom {
            source: "a".into(),
            uid: "e2".into(),
            from: at(d(2027, 3, 10), 11, 1),
        });
        assert_eq!(m.entries().len(), 3);
        m.unsuppress(&Suppress::SeriesFrom {
            source: "a".into(),
            uid: "e2".into(),
            from: at(d(2027, 3, 10), 11, 1),
        });
        m.suppress(Suppress::SeriesFrom {
            source: "a".into(),
            uid: "e2".into(),
            from: at(d(2027, 3, 10), 11, 0),
        });
        assert_eq!(m.entries().len(), 2);
    }

    #[test]
    fn the_same_source_list_changes_nothing_and_a_new_one_asks_for_a_read() {
        let mut m = model(vec![("a", vec![])]);
        assert!(m.plan_read(false).is_none());
        assert!(!m.set_sources(vec![source("a")]));
        assert!(m.plan_read(false).is_none());
        assert!(m.set_sources(vec![source("a"), source("b")]));
        assert!(m.plan_read(false).is_some());
    }

    #[test]
    fn focus_steps_through_the_visible_events_in_time_order_without_wrapping() {
        let a = event("a", &timed("e1", "One", "20270310", "0900", "1000"));
        let b = event("a", &timed("e2", "Two", "20270311", "0900", "1000"));
        let far = event("a", &timed("e3", "Far", "20270420", "0900", "1000"));
        let m = model(vec![("a", vec![b, far, a])]);
        let key = |uid: &str| {
            m.entries()
                .iter()
                .find(|e| e.key.uid == uid)
                .unwrap()
                .key
                .clone()
        };
        let all = HashSet::new();
        assert_eq!(m.step_focus(None, 1, &all), Some(key("e1")));
        assert_eq!(m.step_focus(None, -1, &all), Some(key("e2")));
        assert_eq!(m.step_focus(Some(&key("e1")), 1, &all), Some(key("e2")));
        assert_eq!(m.step_focus(Some(&key("e2")), 1, &all), Some(key("e2")));
        assert_eq!(m.step_focus(Some(&key("e2")), -1, &all), Some(key("e1")));
        assert_eq!(m.step_focus(Some(&key("e1")), -1, &all), Some(key("e1")));
        // One that found no room is passed over.
        let e1 = m.entries().iter().position(|e| e.key == key("e1")).unwrap();
        assert_eq!(m.step_focus(None, 1, &HashSet::from([e1])), Some(key("e2")));
    }

    #[test]
    fn read_only_calendars_cannot_take_new_events() {
        let mut m = model(vec![("a", vec![]), ("b", vec![])]);
        let plan = m.plan_read(true).unwrap();
        let read = |w| {
            Ok(CalendarRead {
                events: vec![],
                writable: w,
                ..CalendarRead::default()
            })
        };
        m.apply(
            plan.seq,
            plan.from,
            plan.to,
            vec![("a".into(), read(true)), ("b".into(), read(false))],
        );
        let names: Vec<&str> = m.writable_calendars().map(|s| s.uid.as_str()).collect();
        assert_eq!(names, ["a"]);
    }

    #[test]
    fn an_event_lands_on_its_local_day_in_the_shown_zone() {
        // 23:30 in Los Angeles on the 9th is 02:30 on the 10th in New York.
        let e = event(
            "a",
            "UID:x\r\nDTSTART;TZID=America/Los_Angeles:20270309T233000\r\nDTEND;TZID=America/Los_Angeles:20270310T003000\r\n",
        );
        let m = model(vec![("a", vec![e])]);
        let en = &m.entries()[0];
        assert_eq!(en.start, at(d(2027, 3, 10), 2, 30));
        assert_eq!((en.first, en.last), (d(2027, 3, 10), d(2027, 3, 10)));
        assert!(!en.as_bar);
    }

    #[test]
    fn an_event_that_ends_at_midnight_does_not_touch_the_next_day_but_one_past_it_does() {
        let a = event(
            "a",
            "UID:a\r\nDTSTART;TZID=America/New_York:20270310T230000\r\nDTEND;TZID=America/New_York:20270311T000000\r\n",
        );
        let b = event(
            "a",
            "UID:b\r\nDTSTART;TZID=America/New_York:20270310T230000\r\nDTEND;TZID=America/New_York:20270311T000100\r\n",
        );
        let m = model(vec![("a", vec![a, b])]);
        let by = |uid: &str| m.entries().iter().find(|e| e.key.uid == uid).unwrap().last;
        assert_eq!(by("a"), d(2027, 3, 10));
        assert_eq!(by("b"), d(2027, 3, 11));
    }

    #[test]
    fn all_day_and_day_long_events_are_bars_and_shorter_ones_are_not() {
        let allday = event(
            "a",
            "UID:a\r\nDTSTART;VALUE=DATE:20270308\r\nDTEND;VALUE=DATE:20270311\r\n",
        );
        let long = event(
            "a",
            "UID:b\r\nDTSTART;TZID=America/New_York:20270308T120000\r\nDTEND;TZID=America/New_York:20270309T120000\r\n",
        );
        let short = event(
            "a",
            "UID:c\r\nDTSTART;TZID=America/New_York:20270308T120000\r\nDTEND;TZID=America/New_York:20270309T115900\r\n",
        );
        let m = model(vec![("a", vec![allday, long, short])]);
        let bar = |uid: &str| {
            m.entries()
                .iter()
                .find(|e| e.key.uid == uid)
                .unwrap()
                .as_bar
        };
        assert!(bar("a") && bar("b") && !bar("c"));
        let all = m.entries().iter().find(|e| e.key.uid == "a").unwrap();
        // The end date is exclusive: March 8, 9 and 10.
        assert_eq!((all.first, all.last), (d(2027, 3, 8), d(2027, 3, 10)));
    }

    #[test]
    fn the_week_grid_has_bars_on_top_and_slots_by_day() {
        let brk = event(
            "a",
            "UID:brk\r\nDTSTART;VALUE=DATE:20270308\r\nDTEND;VALUE=DATE:20270311\r\n",
        );
        let one = event("a", &timed("one", "One", "20270310", "1000", "1100"));
        let two = event("a", &timed("two", "Two", "20270310", "1030", "1130"));
        let m = model(vec![("a", vec![brk, one, two])]);
        let g = m.grid();
        assert_eq!(g.days.len(), 7);
        assert_eq!(g.days[0], d(2027, 3, 7));
        assert_eq!(g.bar_rows, 1);
        // Mon 8 is column 1; three days.
        assert_eq!((g.bars[0].col, g.bars[0].span), (1, 3));
        // Wednesday is column 3.
        let col = &g.columns[3];
        assert_eq!(col.len(), 2);
        assert_eq!((col[0].start, col[0].end), (600, 660));
        assert_eq!(col[0].left, 0.0);
        assert!(col[1].left > 0.3 && col[1].left < 0.4);
        assert!(g.columns[2].is_empty());
    }

    #[test]
    fn an_overnight_event_shows_on_both_days_clipped_to_midnight() {
        let e = event(
            "a",
            &timed("n", "Night", "20270310", "2200", "2200").replace(
                "DTEND;TZID=America/New_York:20270310T220000",
                "DTEND;TZID=America/New_York:20270311T020000",
            ),
        );
        let m = model(vec![("a", vec![e])]);
        let g = m.grid();
        assert_eq!((g.columns[3][0].start, g.columns[3][0].end), (1320, 1440));
        assert_eq!((g.columns[4][0].start, g.columns[4][0].end), (0, 120));
    }

    #[test]
    fn a_new_zone_moves_today_with_it_and_the_same_zone_changes_nothing() {
        let mut m = Model::new(
            chrono_tz::America::New_York,
            chrono::Weekday::Mon,
            at(d(2027, 3, 10), 23, 30),
        );
        assert!(!m.set_zone(chrono_tz::America::New_York, at(d(2027, 3, 10), 23, 31)));
        assert_eq!(m.now, at(d(2027, 3, 10), 23, 30));
        assert!(m.set_zone(chrono_tz::Asia::Tokyo, at(d(2027, 3, 11), 13, 31)));
        assert_eq!(m.zone, chrono_tz::Asia::Tokyo);
        assert_eq!(
            (m.today, m.now),
            (d(2027, 3, 11), at(d(2027, 3, 11), 13, 31))
        );
    }

    #[test]
    fn a_new_event_goes_to_a_shown_calendar_when_there_is_one() {
        let mut m = model(vec![("a", vec![]), ("b", vec![])]);
        assert_eq!(m.default_calendar().unwrap().uid, "a");
        m.set_hidden(["a".to_string()]);
        assert_eq!(m.default_calendar().unwrap().uid, "b");
        m.set_hidden(["a".to_string(), "b".to_string()]);
        assert_eq!(m.default_calendar().unwrap().uid, "a");
    }

    #[test]
    fn an_invitation_is_an_event_someone_else_organizes_in_an_account_known_by_its_address() {
        let guests = "ATTENDEE:mailto:river@example.test\r\nATTENDEE:mailto:pat@example.test\r\n";
        let theirs = event(
            "a",
            &format!(
                "{}ORGANIZER:mailto:pat@example.test\r\n{guests}",
                timed("t", "Theirs", "20270310", "1000", "1100")
            ),
        );
        let mine = event(
            "a",
            &format!(
                "{}ORGANIZER:mailto:River@example.test\r\n{guests}",
                timed("m", "Mine", "20270310", "1100", "1200")
            ),
        );
        let alone = event("a", &timed("s", "Solo", "20270310", "1200", "1300"));
        let mut m = model(vec![("a", vec![theirs, mine, alone])]);
        let mut src = source("a");
        src.account = "river@example.test".into();
        m.set_sources(vec![src.clone()]);
        let is = |m: &Model, uid: &str| {
            let e = m.entries().iter().find(|e| e.key.uid == uid).unwrap();
            m.is_invitation(e)
        };
        assert_eq!(
            (is(&m, "t"), is(&m, "m"), is(&m, "s")),
            (true, false, false)
        );
        // An account with a plain name, or none, gives no address to compare: nothing is locked.
        src.account = "Work".into();
        m.set_sources(vec![src]);
        assert!(!is(&m, "t"));
    }

    #[test]
    fn the_calendars_own_address_says_whose_answer_is_awaited() {
        let invite = |uid: &str, day: &str, mine: &str| {
            event(
                "a",
                &format!(
                    "{}ORGANIZER:mailto:pat@example.test\r\nATTENDEE;PARTSTAT={mine}:mailto:Me@example.test\r\n",
                    timed(uid, uid, day, "1000", "1100")
                ),
            )
        };
        let mut m = model(vec![("a", vec![])]);
        let plan = m.plan_read(true).unwrap();
        let read = CalendarRead {
            events: vec![
                invite("asked", "20270311", "NEEDS-ACTION"),
                invite("answered", "20270311", "TENTATIVE"),
                invite("over", "20270309", "NEEDS-ACTION"),
            ],
            writable: true,
            address: "me@example.test".into(),
            sends_invitations: true,
        };
        assert!(m.apply(plan.seq, plan.from, plan.to, vec![("a".into(), Ok(read))]));
        let entry = |m: &Model, uid: &str| {
            m.entries()
                .iter()
                .find(|e| e.key.uid == uid)
                .unwrap()
                .clone()
        };
        // The source names no account: the address is the calendar's.
        assert_eq!(m.my_address("a"), Some("me@example.test"));
        assert!(m.sends_invitations("a"));
        assert_eq!(m.my_answer(&entry(&m, "asked")), Some(Answer::NeedsAction));
        assert_eq!(m.my_answer(&entry(&m, "answered")), Some(Answer::Tentative));
        let unanswered: Vec<bool> = ["asked", "answered", "over"]
            .iter()
            .map(|u| m.unanswered(&entry(&m, u)))
            .collect();
        assert_eq!(unanswered, [true, false, false]);
    }

    /// A model with the calendars `a` and `b`, of an account the user signs in to as
    /// `river@example.test` and whose calendar reports `me@example.test`. `a` sends invitations.
    fn sending_model(events: Vec<Event>) -> Model {
        let mut m = model(vec![("a", vec![]), ("b", vec![])]);
        let mut a = source("a");
        a.account = "river@example.test".into();
        m.set_sources(vec![a, source("b")]);
        let plan = m.plan_read(true).unwrap();
        let read = |events, sends| {
            Ok(CalendarRead {
                events,
                writable: true,
                address: "me@example.test".into(),
                sends_invitations: sends,
            })
        };
        let all = vec![
            ("a".to_string(), read(events, true)),
            ("b".to_string(), read(vec![], false)),
        ];
        assert!(m.apply(plan.seq, plan.from, plan.to, all));
        m
    }

    fn with_people(uid: &str, organizer: &str, guests: &[&str]) -> Event {
        let mut text = timed(uid, uid, "20270311", "1000", "1100");
        if !organizer.is_empty() {
            text += &format!("ORGANIZER:mailto:{organizer}\r\n");
        }
        for g in guests {
            text += &format!("ATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:{g}\r\n");
        }
        event("a", &text)
    }

    #[test]
    fn either_address_of_the_user_is_theirs() {
        let m = sending_model(vec![
            with_people("other", "pat@example.test", &["River@example.test"]),
            with_people(
                "both",
                "pat@example.test",
                &["river@example.test", "me@example.test"],
            ),
            with_people("mine", "river@example.test", &["bo@example.test"]),
            with_people("list", "pat@example.test", &["team@example.test"]),
        ]);
        let entry = |uid: &str| m.entries().iter().find(|e| e.key.uid == uid).unwrap();
        // Asked at the account's name, not at the address the calendar reports.
        assert_eq!(
            m.my_invitation(entry("other")),
            Some(("river@example.test", Answer::NeedsAction))
        );
        assert_eq!(m.my_invitation(entry("both")).unwrap().0, "me@example.test");
        assert!(!m.is_invitation(entry("mine")));
        // Asked through a mailing list: it is an invitation, with no line to answer on.
        assert!(m.is_invitation(entry("list")));
        assert_eq!(m.my_answer(entry("list")), None);
    }

    #[test]
    fn a_calendar_that_sends_tells_guests_or_the_organizer() {
        let mut m = sending_model(vec![
            with_people(
                "mine",
                "me@example.test",
                &["me@example.test", "bo@example.test"],
            ),
            with_people("theirs", "pat@example.test", &["me@example.test"]),
            with_people(
                "alone",
                "me@example.test",
                &["me@example.test", "river@example.test"],
            ),
            with_people("plain", "", &[]),
        ]);
        let told =
            |m: &Model, uid: &str| m.told(m.entries().iter().find(|e| e.key.uid == uid).unwrap());
        assert_eq!(told(&m, "mine"), Some(Told::Guests));
        assert_eq!(told(&m, "theirs"), Some(Told::Organizer));
        assert_eq!(told(&m, "alone"), None);
        assert_eq!(told(&m, "plain"), None);
        // What a change and a removal each send: the organizer hears of a removal only.
        let tells = |m: &Model, uid: &str, removed: bool| {
            let e = m
                .entries()
                .iter()
                .find(|e| e.key.uid == uid)
                .unwrap()
                .clone();
            m.tells(&e, removed)
        };
        assert_eq!(tells(&m, "mine", false), Some(Told::Guests));
        assert_eq!(tells(&m, "mine", true), Some(Told::Guests));
        assert_eq!(tells(&m, "theirs", false), None);
        assert_eq!(tells(&m, "theirs", true), Some(Told::Organizer));
        assert_eq!(tells(&m, "alone", false), None);
        assert_eq!(tells(&m, "alone", true), None);
        // An occurrence without guests of its own is still part of a series that has some.
        let mut alone = m
            .entries()
            .iter()
            .find(|e| e.key.uid == "alone")
            .unwrap()
            .clone();
        assert_eq!(m.tells_series(&alone, true), None);
        alone.key.uid = "mine".into();
        assert_eq!(m.tells(&alone, false), None);
        assert_eq!(m.tells_series(&alone, false), Some(Told::Guests));
        alone.key.uid = "theirs".into();
        assert_eq!(m.tells_series(&alone, false), None);
        assert_eq!(m.tells_series(&alone, true), Some(Told::Organizer));
        alone.key.source = "b".into();
        assert_eq!(m.tells_series(&alone, true), None);
        // The same for a series as stored, whose changed occurrences need not be loaded.
        let stored = |uids: [&str; 2]| -> Vec<Event> {
            uids.iter()
                .map(|uid| m.entries().iter().find(|e| e.key.uid == *uid).unwrap())
                .map(|e| e.event.clone())
                .collect()
        };
        let guests = stored(["alone", "mine"]);
        assert_eq!(m.tells_stored("a", &guests, false), Some(Told::Guests));
        assert_eq!(m.tells_stored("b", &guests, false), None);
        let invited = stored(["plain", "theirs"]);
        assert_eq!(m.tells_stored("a", &invited, false), None);
        assert_eq!(m.tells_stored("a", &invited, true), Some(Told::Organizer));
        assert_eq!(m.tells_stored("a", &stored(["plain", "alone"]), true), None);
        // An event with guests cannot leave a calendar that sends.
        let to = |m: &Model, uid: &str| -> Vec<String> {
            let e = m.entries().iter().find(|e| e.key.uid == uid).unwrap();
            m.calendars_for(e).map(|s| s.uid.clone()).collect()
        };
        assert_eq!(to(&m, "mine"), ["a"]);
        assert_eq!(to(&m, "plain"), ["a", "b"]);
        // A calendar that sends nothing tells nobody.
        m.scheduling.get_mut("a").unwrap().1 = false;
        assert_eq!(told(&m, "mine"), None);
        assert_eq!(to(&m, "mine"), ["a", "b"]);
    }

    #[test]
    fn an_occurrence_moved_onto_another_one_is_still_told_apart() {
        let slot = "UID:s\r\nSUMMARY:S\r\nDTSTART;TZID=America/New_York:20270311T090000\r\n";
        let regular = event("a", slot);
        let moved = event(
            "a",
            &format!("{slot}RECURRENCE-ID;TZID=America/New_York:20270310T090000\r\n"),
        );
        let mut m = model(vec![("a", vec![regular, moved])]);
        let keys: Vec<EventKey> = m.entries().iter().map(|e| e.key.clone()).collect();
        assert_ne!(keys[0], keys[1]);
        m.suppress(Suppress::Occurrence(keys[0].clone()));
        assert_eq!(m.entries().len(), 1);
    }

    #[test]
    fn waiting_invitations_are_listed_soonest_first_with_a_series_once() {
        let invite = |uid: &str, day: &str, mine: &str| {
            event(
                "a",
                &format!(
                    "{}ORGANIZER:mailto:pat@example.test\r\nATTENDEE;PARTSTAT={mine}:mailto:river@example.test\r\n",
                    timed(uid, uid, day, "1000", "1100")
                ),
            )
        };
        let mut m = model(vec![("a", vec![])]);
        let mut src = source("a");
        src.account = "river@example.test".into();
        m.set_sources(vec![src]);
        let found: Vec<Entry> = [
            invite("later", "20270320", "NEEDS-ACTION"),
            invite("weekly", "20270318", "NEEDS-ACTION"),
            invite("weekly", "20270311", "NEEDS-ACTION"),
            invite("answered", "20270312", "ACCEPTED"),
            invite("over", "20270309", "NEEDS-ACTION"),
        ]
        .into_iter()
        .map(|e| make_entry(e, New_York))
        .collect();
        let listed: Vec<(&str, NaiveDate)> = m
            .pending_invitations(&found)
            .iter()
            .map(|e| (e.key.uid.as_str(), e.first))
            .collect();
        assert_eq!(
            listed,
            [("weekly", d(2027, 3, 11)), ("later", d(2027, 3, 20))]
        );
        m.set_hidden(["a".to_string()]);
        assert!(m.pending_invitations(&found).is_empty());
    }

    #[test]
    fn an_event_ending_at_midnight_has_no_slot_on_the_next_day() {
        let e = event(
            "a",
            &timed("late", "Late", "20270309", "2300", "2300").replace(
                "DTEND;TZID=America/New_York:20270309T230000",
                "DTEND;TZID=America/New_York:20270310T000000",
            ),
        );
        let m = model(vec![("a", vec![e])]);
        let g = m.grid();
        assert_eq!((g.columns[2][0].start, g.columns[2][0].end), (1380, 1440));
        assert!(g.columns[3].is_empty());
    }

    #[test]
    fn a_zero_length_event_at_midnight_stays_on_that_day() {
        let e = event("a", &timed("z", "Zero", "20270310", "0000", "0000"));
        let m = model(vec![("a", vec![e])]);
        let g = m.grid();
        assert_eq!(g.columns[3].len(), 1);
        assert!(g.columns[2].is_empty());
    }

    #[test]
    fn hidden_calendars_and_canceled_events_are_not_drawn() {
        let on = event("a", &timed("on", "On", "20270310", "1000", "1100"));
        let off = event("b", &timed("off", "Off", "20270310", "1000", "1100"));
        let gone = event(
            "a",
            &format!(
                "{}STATUS:CANCELLED\r\n",
                timed("gone", "Gone", "20270310", "1200", "1300")
            ),
        );
        let mut m = model(vec![("a", vec![on, gone]), ("b", vec![off])]);
        // Both calendars show; the canceled event does not.
        assert_eq!(m.grid().columns[3].len(), 2);
        m.set_hidden(["a".to_string()]);
        let col = m.grid().columns[3].clone();
        assert_eq!(col.len(), 1);
        assert_eq!(m.entries()[col[0].entry].key.uid, "off");
    }

    #[test]
    fn toggling_a_calendar_hides_it_and_returns_the_list_to_save() {
        let mut m = model(vec![("a", vec![]), ("b", vec![])]);
        assert_eq!(m.toggle("b"), ["b"]);
        assert!(!m.is_shown("b") && m.is_shown("a"));
        assert_eq!(m.toggle("a"), ["a", "b"]);
        assert_eq!(m.toggle("b"), ["a"]);
        assert!(m.is_shown("b"));
    }

    #[test]
    fn the_month_puts_bars_and_timed_events_in_their_weeks() {
        let brk = event(
            "a",
            "UID:brk\r\nDTSTART;VALUE=DATE:20270309\r\nDTEND;VALUE=DATE:20270316\r\n",
        );
        let one = event("a", &timed("one", "One", "20270310", "1000", "1100"));
        let m = model(vec![("a", vec![brk, one])]);
        let weeks = m.month();
        // Sunday-first: the grid starts on Feb 28 and has five rows.
        assert_eq!(weeks.len(), 5);
        assert_eq!(weeks[0].days[0], d(2027, 2, 28));
        // The break runs Tue 9 to Mon 15: Tuesday of the second week, then the third week's Sunday and Monday.
        assert_eq!(
            (
                weeks[1].bars[0].col,
                weeks[1].bars[0].span,
                weeks[1].bars[0].cut_end
            ),
            (2, 5, true)
        );
        assert_eq!(
            (
                weeks[2].bars[0].col,
                weeks[2].bars[0].span,
                weeks[2].bars[0].cut_start
            ),
            (0, 2, true)
        );
        assert_eq!(weeks[1].timed[3].len(), 1);
        assert!(weeks[1].timed[2].is_empty());
    }

    #[test]
    fn past_events_are_over_when_they_end() {
        let early = event("a", &timed("early", "Early", "20270310", "0800", "0900"));
        let now = event("a", &timed("now", "Now", "20270310", "0900", "1000"));
        let allday = event(
            "a",
            "UID:ad\r\nDTSTART;VALUE=DATE:20270309\r\nDTEND;VALUE=DATE:20270310\r\n",
        );
        let today = event(
            "a",
            "UID:td\r\nDTSTART;VALUE=DATE:20270310\r\nDTEND;VALUE=DATE:20270311\r\n",
        );
        let m = model(vec![("a", vec![early, now, allday, today])]);
        let past = |uid: &str| m.is_past(m.entries().iter().find(|e| e.key.uid == uid).unwrap());
        assert!(past("early"));
        assert!(!past("now"));
        assert!(past("ad"));
        assert!(!past("td"));
    }

    #[test]
    fn a_read_is_planned_only_when_the_view_leaves_what_is_stored() {
        let mut m = model(vec![("a", vec![])]);
        // Stored: Feb 28 to Mar 21 (exclusive) around the week of Mar 7 to 13.
        assert!(m.plan_read(false).is_none());
        m.go(1);
        assert!(
            m.plan_read(false).is_none(),
            "the next week is inside the margin"
        );
        m.go(1);
        let plan = m.plan_read(false).expect("two weeks on leaves it");
        assert_eq!(plan.from, d(2027, 3, 14));
        assert_eq!(plan.to, d(2027, 4, 4));
        // The same need again while the read is on its way asks for nothing.
        assert!(m.plan_read(false).is_none());
        assert!(m.plan_read(true).is_some());
    }

    #[test]
    fn month_view_needs_its_whole_grid() {
        let mut m = model(vec![("a", vec![])]);
        m.view = ViewKind::Month;
        // The month grid runs Feb 28 to Apr 3; the week-sized read ended on Mar 20.
        let plan = m
            .plan_read(false)
            .expect("the grid is wider than what is stored");
        assert_eq!(plan.from, d(2027, 2, 21));
        assert_eq!(plan.to, d(2027, 4, 11));
    }

    #[test]
    fn a_reply_to_an_older_request_is_dropped_and_a_failed_calendar_keeps_its_events() {
        let one = event("a", &timed("one", "One", "20270310", "1000", "1100"));
        let mut m = model(vec![("a", vec![one])]);
        assert_eq!(m.entries().len(), 1);
        let old = m.plan_read(true).unwrap();
        let newer = m.plan_read(true).unwrap();
        // The same range: the older answer is as good as there is.
        assert!(m.apply(old.seq, old.from, old.to, vec![]));
        // After a write it may lack what was written.
        m.drop_older();
        let newer2 = m.plan_read(true).unwrap();
        assert!(!m.apply(newer.seq, newer.from, newer.to, vec![]));
        let newer = newer2;
        // A range that was left is gone.
        m.go(3);
        let away = m.plan_read(false).unwrap();
        assert!(!m.apply(newer.seq, newer.from, newer.to, vec![]));
        let newer = away;
        let err = Error("timeout".into());
        assert!(m.apply(
            newer.seq,
            newer.from,
            newer.to,
            vec![("a".into(), Err(err))]
        ));
        assert_eq!(m.entries().len(), 1);
        assert!(m.failed("a"));
    }

    #[test]
    fn a_new_range_is_read_only_once_every_calendar_has_answered() {
        let mut m = model(vec![("a", vec![]), ("b", vec![])]);
        let in_june = d(2027, 6, 15);
        m.go_to(in_june);
        let plan = m.plan_read(false).unwrap();
        let answer = |uid: &str| vec![(uid.to_string(), Ok(CalendarRead::default()))];
        assert!(m.apply(plan.seq, plan.from, plan.to, answer("b")));
        assert!(m.loading() && !m.covers(in_june));
        assert!(m.plan_read(false).is_none(), "asked again while on its way");
        // Back to March, part of which is half replaced: it is read again, not taken as stored.
        m.go_to(d(2027, 3, 10));
        assert!(m.plan_read(false).is_some());
        let plan = m.plan_read(true).unwrap();
        m.apply(plan.seq, plan.from, plan.to, answer("a"));
        m.apply(plan.seq, plan.from, plan.to, answer("b"));
        assert!(!m.loading() && m.covers(d(2027, 3, 10)));
    }

    #[test]
    fn a_read_only_calendar_is_remembered() {
        let mut m = model(vec![("a", vec![])]);
        let plan = m.plan_read(true).unwrap();
        m.apply(
            plan.seq,
            plan.from,
            plan.to,
            vec![(
                "a".into(),
                Ok(CalendarRead {
                    events: vec![],
                    writable: false,
                    ..CalendarRead::default()
                }),
            )],
        );
        assert!(m.is_read_only("a"));
    }

    #[test]
    fn disabled_calendars_are_dropped_and_task_lists_kept_apart() {
        let mut m = model(vec![("a", vec![])]);
        let mut off = source("off");
        off.enabled = false;
        let mut tasks = source("t");
        tasks.kind = Kind::TaskList;
        m.set_sources(vec![source("a"), off, tasks]);
        assert_eq!(
            m.calendars().map(|s| s.uid.as_str()).collect::<Vec<_>>(),
            ["a"]
        );
        assert_eq!(
            m.task_lists().map(|s| s.uid.as_str()).collect::<Vec<_>>(),
            ["t"]
        );
    }

    #[test]
    fn the_heading_month_of_a_week_is_the_month_of_its_fourth_day() {
        let mut m = model(vec![("a", vec![])]);
        // Week of Sun Feb 28 to Sat Mar 6: Wednesday Mar 3 is the fourth day.
        m.go_to(d(2027, 3, 1));
        assert_eq!(m.heading_month(), (2027, 3));
        // Week of Sun Mar 28 to Sat Apr 3: the fourth day is Wed Mar 31.
        m.go_to(d(2027, 4, 2));
        assert_eq!(m.heading_month(), (2027, 3));
        m.go_to(d(2027, 4, 4));
        assert_eq!(m.heading_month(), (2027, 4));
    }

    #[test]
    fn today_follows_the_clock_and_the_anchor_does_not() {
        let mut m = model(vec![("a", vec![])]);
        m.go(1);
        let anchor = m.anchor;
        m.tick(at(d(2027, 3, 11), 0, 1));
        assert_eq!(m.today, d(2027, 3, 11));
        assert_eq!(m.anchor, anchor);
        m.go_today();
        assert_eq!(m.anchor, d(2027, 3, 11));
    }

    #[test]
    fn the_busy_days_of_a_year_are_those_a_shown_event_touches() {
        let mut m = model(vec![
            (
                "a",
                vec![
                    event(
                        "a",
                        "UID:trip\r\nDTSTART;VALUE=DATE:20270330\r\nDTEND;VALUE=DATE:20270402\r\n",
                    ),
                    event(
                        "a",
                        &format!(
                            "UID:late\r\nDTSTART{NY}:20270510T220000\r\nDTEND{NY}:20270511T000000\r\n"
                        ),
                    ),
                    event(
                        "a",
                        "UID:off\r\nSTATUS:CANCELLED\r\nDTSTART;VALUE=DATE:20270601\r\nDTEND;VALUE=DATE:20270602\r\n",
                    ),
                    event(
                        "a",
                        "UID:over\r\nDTSTART;VALUE=DATE:20261230\r\nDTEND;VALUE=DATE:20270103\r\n",
                    ),
                ],
            ),
            (
                "b",
                vec![event(
                    "b",
                    "UID:x\r\nDTSTART;VALUE=DATE:20270701\r\nDTEND;VALUE=DATE:20270702\r\n",
                )],
            ),
        ]);
        m.view = ViewKind::Year;
        m.set_hidden(["b".to_string()]);
        let mut days: Vec<NaiveDate> = m.busy_days().into_iter().collect();
        days.sort();
        // The year's own days only: the event from last year counts from 1 January.
        assert_eq!(
            days,
            [
                d(2027, 1, 1),
                d(2027, 1, 2),
                d(2027, 3, 30),
                d(2027, 3, 31),
                d(2027, 4, 1),
                d(2027, 5, 10),
            ]
        );
    }

    #[test]
    fn a_computer_with_only_local_calendars_has_nothing_online() {
        let mut m = model(vec![("a", vec![])]);
        assert!(!m.has_online_calendar());
        let mut sub = source("web");
        sub.backend = "http".into();
        m.set_sources(vec![source("a"), sub]);
        assert!(m.has_online_calendar());
        let mut acct = source("work");
        acct.account = "river@example.test".into();
        m.set_sources(vec![source("a"), acct]);
        assert!(m.has_online_calendar());
    }
}
