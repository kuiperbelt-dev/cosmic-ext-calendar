//! State of creating, editing, moving and deleting events.

use crate::task_io::Step;
use calendar_core::edit::Form;
use calendar_core::model::Told;
use calendar_core::tasks::TaskKey;
use calendar_core::{Entry, EventKey};
use chrono::{Duration, NaiveDate};
use chrono_tz::Tz;
use cosmic::iced::Point;
use cosmic::widget;
use cosmic::widget::text_editor;
use eds_calendar::lost::Preview;
use eds_calendar::{Draft, Repeat, Saved, Source};

/// A date field of the editor that a date picker can fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateField {
    Start,
    End,
    /// The last day of a custom repeat.
    Until,
}

/// A date picker: the field it fills and the day the keyboard is on, whose month shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picker {
    pub field: DateField,
    pub cursor: NaiveDate,
}

/// The editor dialog. `entry` is the occurrence being edited; None for a new event.
pub struct Editor {
    pub form: Form,
    pub entry: Option<Entry>,
    pub title_id: widget::Id,
    /// The writable calendars the dropdown offers: UID and name.
    pub calendars: Vec<(String, String)>,
    /// The open date picker.
    pub picker: Option<Picker>,
    /// The date buttons (Starts, Ends and the repeat's last day), where the keyboard goes back to from
    /// their pickers.
    pub date_ids: [widget::Id; 3],
    /// The picker's month, which has the keyboard while it is open.
    pub month_id: widget::Id,
    /// The notes as the text area holds them; `form.notes` takes them once they are edited.
    pub notes: text_editor::Content,
    /// The width of the date buttons: the longest date the locale writes.
    pub date_width: f32,
    /// The guests field: addresses separated by commas.
    pub guests: String,
    /// The addresses it started with.
    pub invited: Vec<String>,
    /// The form as it was when typing into the start time began, until the end has taken the move.
    pub typing_start: Option<Box<Form>>,
    /// The fields and guests as the editor opened; None when what it opened with was typed, so closing
    /// it would lose words.
    pub opened: Option<(Form, String)>,
}

/// True when closing an editor that opened as `opened` would lose something.
pub fn differs(opened: Option<&(Form, String)>, form: &Form, guests: &str) -> bool {
    // What All day set aside to give back is not something typed.
    let typed = |f: &Form| Form {
        alerts_switched: None,
        ..f.clone()
    };
    opened.is_none_or(|(f, g)| typed(f) != typed(form) || g != guests)
}

/// What was closed without saving, for Undo to bring back.
pub enum Dismissed {
    /// The editor and the calendar names its dropdown lists.
    Editor(Box<Editor>, Vec<String>),
    Quick(Box<crate::app::QuickBox>, Vec<String>),
}

impl Editor {
    pub fn changed(&self) -> bool {
        differs(self.opened.as_ref(), &self.form, &self.guests)
    }

    /// The form with a start time still being typed taken as it stands.
    pub fn settled(&self) -> Form {
        let mut form = self.form.clone();
        if let Some(from) = &self.typing_start {
            form.start_moved(from);
        }
        form
    }

    /// Takes the start time as typed and moves the end. While it does not read, the form of before is kept
    /// for the next try.
    pub fn settle_start(&mut self) {
        if self.form.start_parts().is_some() {
            self.form = self.settled();
            self.typing_start = None;
        }
    }

    /// A letter typed into the start time.
    pub fn type_start(&mut self, text: String) {
        let from = self
            .typing_start
            .get_or_insert_with(|| Box::new(self.form.clone()));
        self.form.start_time = text;
        self.form.typing_start(from);
    }

    /// True for a new event that has no title yet. A stored one may have none.
    pub fn lacks_title(&self) -> bool {
        self.entry.is_none() && self.form.title.trim().is_empty()
    }

    /// The stored rule of the series being edited.
    pub fn own_rule(&self) -> Option<&str> {
        self.entry.as_ref()?.event.series_rule.as_deref()
    }

    /// The custom repeat's last day, chosen or following the rule.
    pub fn until(&self) -> Option<String> {
        let custom = self.form.custom.as_ref()?;
        Some(custom.last_day(self.form.start_day()?, self.form.week_start))
    }

    /// How many days the series' dates are after the shown ones.
    pub fn later(&self) -> i64 {
        self.form.series.map_or(0, |(_, later)| later)
    }

    /// The day the series starts on in its own zone, as stored and as the form has it. `shown` is the
    /// zone the form's dates are in, which a new event is written in.
    pub fn rule_days(&self, shown: Tz) -> Option<(NaiveDate, NaiveDate, Tz)> {
        let form = self.form.start_day();
        match &self.entry {
            Some(e) => {
                let was = e.event.start.date();
                let moved = form.map_or(Duration::zero(), |day| day - e.start.date());
                Some((was, was + moved, e.event.tz))
            }
            None => form.map(|day| (day, day, shown)),
        }
    }
}

fn typed_addresses(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ';'])
        .map(str::trim)
        .filter(|a| !a.is_empty())
}

/// The first thing typed into the guests field that is not an address.
pub fn bad_address(text: &str) -> Option<&str> {
    typed_addresses(text).find(|a| !eds_calendar::invite::is_address(a))
}

/// The addresses typed into the guests field; None when one of them is not an address.
pub fn guests_of(text: &str) -> Option<Vec<String>> {
    bad_address(text)
        .is_none()
        .then(|| typed_addresses(text).map(str::to_string).collect())
}

/// Which occurrences of a repeating event a change reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Only the occurrence that was chosen.
    This,
    /// The occurrence and every later one.
    Following,
    /// The whole series.
    All,
}

/// What waits for the answer to "this event, this and following, or all events".
#[derive(Clone, Debug)]
pub enum Action {
    Save(Draft),
    /// Save and move to the calendar with this source UID.
    SaveTo(Draft, String),
    Move(Draft),
    Resize(Draft),
    Delete,
}

/// True when saving `action` would give the series of `e` another repeat rule.
pub fn changes_rule(e: &Entry, action: &Action) -> bool {
    let (Action::Save(draft) | Action::SaveTo(draft, _)) = action else {
        return false;
    };
    draft.repeat != Repeat::Unchanged
        && draft.repeat != Repeat::from_rrule(e.event.series_rule.as_deref())
}

/// The occurrences a repeating event's question offers, in the order listed. One occurrence has no
/// rule of its own to change, and a series moves to another calendar whole.
pub fn choices(e: &Entry, action: &Action) -> Vec<Choice> {
    let mut all = vec![Choice::This, Choice::Following, Choice::All];
    all.retain(|c| match c {
        Choice::This => !changes_rule(e, action) && !matches!(action, Action::SaveTo(..)),
        Choice::Following => can_follow(e) && !matches!(action, Action::SaveTo(..)),
        Choice::All => true,
    });
    all
}

/// The choice `step` rows from `chosen`, staying within the list.
pub fn step_choice(offered: &[Choice], chosen: Choice, step: i32) -> Choice {
    let at = offered.iter().position(|c| *c == chosen).unwrap_or(0);
    let last = offered.len().saturating_sub(1);
    let next = at.saturating_add_signed(step as isize).min(last);
    offered.get(next).copied().unwrap_or(chosen)
}

/// A question shown in a dialog before anything is written.
#[derive(Clone, Debug)]
pub enum Pending {
    /// An event that repeats: which occurrences does the change reach?
    Scope {
        action: Action,
        entry: Entry,
        /// The radio row that is chosen.
        choice: Choice,
        /// The number the stored series was asked for under.
        preview: u64,
        /// The answer: what is stored, and what each choice would remove.
        stored: Option<Box<Preview>>,
    },
    /// A drag of an event that does not repeat, whose guests are told about it.
    Guests { action: Action, entry: Entry },
    /// An event that does not repeat, whose removal mails someone: really delete it?
    ConfirmDelete(Entry),
    /// Taking back change `number` mails `who`: really undo it?
    Undo {
        number: u64,
        who: Told,
        title: String,
        /// The change removed the event.
        removed: bool,
    },
}

impl Pending {
    /// The question of a repeating event, with the first of its choices chosen.
    pub fn scope(action: Action, entry: Entry) -> Pending {
        let choice = choices(&entry, &action)[0];
        Pending::Scope {
            action,
            entry,
            choice,
            preview: 0,
            stored: None,
        }
    }

    /// True while the question is about change `number`, whose undo bar must not run out.
    pub fn holds_undo(&self, number: u64) -> bool {
        matches!(self, Pending::Undo { number: asked, .. } if *asked == number)
    }
}

/// Where a bar sits in the grid it is dragged across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayGrid {
    /// Width of one day, and height of one week row (Month only).
    pub cell_w: f32,
    pub row_h: Option<f32>,
    /// The bar's first and last day as indexes into the days shown, and how many days are shown.
    pub first: i64,
    pub last: i64,
    pub total: i64,
}

/// What a press on an event can become.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragKind {
    /// A timed event inside one day: moves by days and by minutes.
    Time { column: usize, columns: usize },
    /// An all-day or multi-day event: moves by whole days.
    Days(DayGrid),
    /// The bottom edge of a timed event: moves its end.
    Resize,
    /// An event that cannot be moved here: it can only be dragged out of the window.
    Out,
}

/// A press on an event that may turn into a move.
#[derive(Clone, Debug)]
pub struct Drag {
    pub key: EventKey,
    /// Where the pointer was at its first move after the press; None until it moves.
    pub origin: Option<Point>,
    pub at: Point,
    /// True once the pointer has moved past the threshold.
    pub active: bool,
    pub kind: DragKind,
}

/// A press on an empty quarter hour that may turn into a drag across several.
#[derive(Clone, Debug)]
pub struct Creating {
    pub day: NaiveDate,
    pub quarter: u32,
    pub origin: Option<Point>,
    pub at: Point,
    pub active: bool,
}

/// What was done that Undo can take back.
#[derive(Clone, Debug)]
pub enum Change {
    /// Holds what the views leave out until a read has caught up.
    Deleted(calendar_core::Suppress),
    /// A series saved from the editor.
    Saved,
    /// Dragged to another time or day.
    Moved,
    /// Dragged by its bottom edge.
    Resized,
    /// A task checked off.
    Done,
    /// A task deleted.
    TaskDeleted,
    /// Something new. Holds the day it is on when that is not in view, to say and to go to.
    Added(Option<NaiveDate>),
    /// This many events added from a file.
    Imported(usize),
    /// An editor or quick add closed with words in it.
    Discarded,
    /// Saved, and then these changed days were missing on the server. Taking that back adds them.
    DaysMissing {
        count: usize,
        /// The event's title; empty when it has none.
        event: String,
    },
}

/// An event that a failed change or undo left half written, with what puts it back.
#[derive(Clone, Debug)]
pub struct HalfWritten {
    pub(crate) source: Source,
    pub(crate) saved: Box<Saved>,
    /// The write that puts it back, while it is not answered.
    pub(crate) write: Option<u64>,
}

impl HalfWritten {
    /// The event's title as it was stored; empty when it had none.
    pub fn title(&self) -> String {
        let events = self.saved.events();
        let series = events.iter().find(|e| e.recurrence_id.is_none());
        series.map_or_else(String::new, |e| e.summary.trim().to_string())
    }
}

/// How many answered writes are kept for an answer that takes "done" back.
const ANSWERED: usize = 32;

/// Keeps `done`, a write that was answered with "done", among the last ones.
pub(crate) fn keep_answered(all: &mut Vec<Unanswered>, done: Unanswered) {
    all.push(done);
    let over = all.len().saturating_sub(ANSWERED);
    all.drain(..over);
}

/// A write that was sent and not yet answered, or not long ago.
#[derive(Clone, Debug)]
pub(crate) struct Unanswered {
    pub id: u64,
    pub source: Source,
    /// The event it changes; None for a new one.
    pub uid: Option<String>,
    /// The occurrence it changes, when that is not the whole event.
    pub day: Option<Box<eds_calendar::Event>>,
    /// The event's title before the write; empty when it has none or the write is of something else.
    pub title: String,
}

/// After the write `done` was stored: an event it changed has nothing left in it of the write that failed half way,
/// so what was kept is let go. A change of an occurrence which only the failed one made leaves it.
pub(crate) fn let_go(all: &mut Vec<HalfWritten>, done: &Unanswered) {
    all.retain(|h| {
        h.source.uid != done.source.uid
            || done.uid.is_none()
            || h.saved.uid() != done.uid
            || h.saved.is_half_way(done.day.as_deref())
    });
}

/// Adds `half`, in place of what was kept of the same event.
pub(crate) fn keep_half(all: &mut Vec<HalfWritten>, half: HalfWritten) {
    all.retain(|h| h.source.uid != half.source.uid || h.saved.uid() != half.saved.uid());
    all.push(half);
}

/// An undo that was sent and not yet answered.
#[derive(Clone, Debug)]
pub(crate) struct Restoring {
    pub write: u64,
    /// What the views can show again once it is written.
    pub hidden: Option<calendar_core::Suppress>,
    pub saved: Box<Saved>,
}

/// A change that has been written, with its undo bar showing.
#[derive(Clone, Debug)]
pub struct Undoable {
    pub change: Change,
    pub(crate) back: Back,
    /// Counts the changes of the session; the timer of an older one finds a different number.
    pub number: u64,
    /// The event as it was before the change, and whom the change mailed.
    pub(crate) event: Option<(Box<Entry>, Option<Told>)>,
}

/// How a change is taken back.
#[derive(Clone, Debug)]
pub(crate) enum Back {
    /// Nothing is taken back: the bar only says where something went.
    Nothing,
    /// The window kept what was closed.
    Reopen,
    /// An event changed by the EDS worker: the answer to the write says what to restore.
    Restore {
        source: Box<Source>,
        /// The write that makes the change.
        write: u64,
        /// What was stored before, once the write has been answered.
        saved: Option<Box<Saved>>,
    },
    /// The entry of a followed series, deleted: no list holds it, so what was kept of the series is all there is
    /// to put back.
    Series {
        uid: String,
        kept: Box<reminders_core::Extras>,
    },
    /// Writes of the task worker, known from the start; they run after the ones they take back.
    Steps {
        /// The job that makes the change.
        job: u64,
        steps: Vec<Step>,
        /// The task as the change left it; one that differs since is left alone.
        left: Option<(TaskKey, Box<reminders_core::Task>)>,
        /// The kept fields as they were, to save again; a task with no `caps` is forgotten.
        fields: Option<(Box<reminders_core::Task>, Option<reminders_core::Caps>)>,
    },
}

/// True when "this and following" can be offered for the occurrence: it belongs to a series with a rule of its
/// own that does not count occurrences.
pub fn can_follow(e: &Entry) -> bool {
    e.event
        .series_rule
        .as_deref()
        // A counted series cannot be cut, nor one with two rules.
        .is_some_and(|r| !eds_calendar::split::has_count(r) && !r.contains('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_change_of_the_event_ends_its_offer_and_no_other() {
        let source = |uid: &str| Source {
            uid: uid.into(),
            kind: eds_calendar::Kind::Calendar,
            name: String::new(),
            color: None,
            enabled: true,
            account: String::new(),
            account_uid: String::new(),
            provider: String::new(),
            status: String::new(),
            needs_sign_in: false,
            backend: "caldav".into(),
            order: 0,
        };
        let half = |calendar: &str, uid: &str| HalfWritten {
            source: source(calendar),
            saved: Box::new(Saved {
                components: vec![format!(
                    "BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY: Gym \r\nDTSTART:20270310T090000Z\r\nEND:VEVENT\r\n"
                )],
                ..Default::default()
            }),
            write: None,
        };
        let done = |calendar: &str, uid: Option<&str>| Unanswered {
            id: 1,
            source: source(calendar),
            uid: uid.map(str::to_string),
            day: None,
            title: String::new(),
        };
        let left = |done: Unanswered| {
            let mut all = vec![
                half("team", "gym"),
                half("team", "talk"),
                half("work", "gym"),
            ];
            let_go(&mut all, &done);
            let named = |h: &HalfWritten| format!("{} {}", h.source.uid, h.saved.uid().unwrap());
            all.iter().map(named).collect::<Vec<_>>()
        };
        let mut answered = Vec::new();
        (0..40).for_each(|id| {
            keep_answered(
                &mut answered,
                Unanswered {
                    id,
                    ..done("team", None)
                },
            )
        });
        let ids: Vec<u64> = answered.iter().map(|w| w.id).collect();
        assert_eq!((ids.len(), ids[0], ids[31]), (32, 8, 39));
        assert_eq!(left(done("team", Some("gym"))), ["team talk", "work gym"]);
        assert_eq!(left(done("team", None)).len(), 3);
        // An occurrence at 10:00, where the failed write put one.
        let mut half_gym = half("team", "gym");
        half_gym.saved.unfinished = Some(eds_calendar::Unfinished {
            made: vec!["20270310T100000Z".into()],
            ..Default::default()
        });
        let day = |hour: u32| {
            let text = format!(
                "BEGIN:VEVENT\r\nUID:gym\r\nRECURRENCE-ID:20270310T{hour:02}0000Z\r\n\
DTSTART:20270310T{hour:02}0000Z\r\nEND:VEVENT\r\n"
            );
            let event = eds_calendar::ical::parse_events(&text, chrono_tz::UTC).remove(0);
            Unanswered {
                day: Some(Box::new(event)),
                ..done("team", Some("gym"))
            }
        };
        let mut all = vec![half_gym];
        let_go(&mut all, &day(10));
        assert_eq!(all.len(), 1);
        // Another failure of the same event takes its place.
        let again = HalfWritten {
            write: Some(5),
            ..half("team", "gym")
        };
        all[0].saved.modified = None;
        let first = all[0].clone();
        keep_half(&mut all, again);
        assert_eq!((all.len(), all[0].write), (1, Some(5)));
        all[0] = first;
        let_go(&mut all, &day(9));
        assert_eq!(all.len(), 0);
        assert_eq!(left(done("home", Some("gym"))).len(), 3);
        assert_eq!(half("team", "gym").title(), "Gym");
    }

    #[test]
    fn one_occurrence_is_not_offered_a_new_rule() {
        use Choice::*;
        let entry = |rule: &str| {
            let text = format!(
                "BEGIN:VEVENT\r\nUID:a\r\nDTSTART:20270310T090000Z\r\nRRULE:{rule}\r\nEND:VEVENT\r\n"
            );
            let mut event = eds_calendar::ical::parse_events(&text, chrono_tz::UTC).remove(0);
            event.series_rule = event.rrule.take();
            calendar_core::make_entry(event, chrono_tz::UTC)
        };
        let save = |e: &Entry, change: fn(&mut Form)| {
            let mut form = Form::from_entry(e, true);
            change(&mut form);
            Action::Save(form.draft(chrono_tz::UTC).unwrap())
        };
        let weekly = entry("FREQ=WEEKLY");
        let renamed = save(&weekly, |f| f.title = "New".into());
        assert_eq!(choices(&weekly, &renamed), [This, Following, All]);
        let daily = save(&weekly, |f| f.repeat = Repeat::Daily);
        assert_eq!(choices(&weekly, &daily), [Following, All]);
        let never = save(&weekly, |f| f.repeat = Repeat::Never);
        assert_eq!(choices(&weekly, &never), [Following, All]);
        assert_eq!(choices(&weekly, &Action::Delete), [This, Following, All]);
        // A counted series is not split.
        let counted = entry("FREQ=WEEKLY;COUNT=4");
        // Picking a plain row puts the custom fields away.
        let daily = save(&counted, |f| {
            f.repeat = Repeat::Daily;
            f.custom = None;
        });
        assert_eq!(choices(&counted, &daily), [All]);
        // To another calendar the series goes whole.
        let Action::Save(draft) = daily else {
            unreachable!()
        };
        let there = Action::SaveTo(draft, "other".into());
        assert!(changes_rule(&weekly, &there));
        assert_eq!(choices(&weekly, &there), [All]);
    }

    #[test]
    fn closing_loses_something_once_a_field_or_the_guests_differ() {
        let start = chrono::NaiveDate::from_ymd_opt(2027, 3, 10)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let form = Form::new_at(start, "a".into(), true);
        let opened = (form.clone(), String::new());
        assert!(!differs(Some(&opened), &form, ""));
        assert!(differs(Some(&opened), &form, "bo@example.test"));
        let mut typed = form.clone();
        typed.title = "Lunch".into();
        assert!(differs(Some(&opened), &typed, ""));
        assert!(differs(None, &form, ""));
    }

    #[test]
    fn the_guests_field_is_a_list_of_addresses() {
        assert_eq!(guests_of(""), Some(vec![]));
        assert_eq!(
            guests_of("bo@example.test, cy@example.test; "),
            Some(vec!["bo@example.test".into(), "cy@example.test".into()])
        );
        assert_eq!(guests_of("bo@example.test, Cy"), None);
        assert_eq!(bad_address("bo@example.test, Cy; dee"), Some("Cy"));
    }
}
