//! Deleting, leaving, and the one undo bar: each change is written at once, and the bar offers to take back the
//! last one (a delete, a move, a resize, a checked-off task or a quick add). Restoring an event fails, and says
//! so, when someone else changed it since.

use cosmic_ext_log::{debug, warning};
use std::time::Duration;

use calendar_core::model::Told;
use calendar_core::tasks::same_task;
use calendar_core::{Entry, Suppress};
use cosmic::app::Task;
use eds_calendar::lost::Preview;
use eds_calendar::{Draft, Op, Saved, Scope};

use super::{App, Message};
use crate::editing::{
    Back, Change, Choice, HalfWritten, Pending, Restoring, Unanswered, Undoable, keep_answered,
    keep_half, let_go,
};
use crate::fl;

/// How long the undo bar stays.
pub const UNDO_TIME: Duration = Duration::from_secs(8);
/// How long closing the window waits for writes to be answered.
const CLOSE_WAIT: Duration = Duration::from_secs(5);

fn suppress_for(entry: &Entry, choice: Choice) -> Suppress {
    let (source, uid) = (entry.key.source.clone(), entry.key.uid.clone());
    match choice {
        Choice::This => Suppress::Occurrence(entry.key.clone()),
        Choice::All => Suppress::Series { source, uid },
        Choice::Following => Suppress::SeriesFrom {
            source,
            uid,
            from: entry.key.start,
        },
    }
}

pub(super) fn scope_of(choice: Choice) -> Scope {
    match choice {
        Choice::This => Scope::This,
        Choice::All => Scope::All,
        Choice::Following => Scope::Following,
    }
}

/// True for the error of a restore that found something else than the change left, and wrote nothing.
fn changed_since(e: &eds_calendar::Error) -> bool {
    matches!(e.0.as_str(), "changed" | "exists")
}

/// What the window says when `count` changed days of `event` are missing after a save.
pub(crate) fn days_missing_text(count: usize, event: &str) -> String {
    let untitled = fl!("untitled");
    let event = if event.is_empty() { &untitled } else { event };
    fl!("days-missing", count = count, event = event)
}

/// Reports that change `number`'s time is over.
fn undo_timer(number: u64) -> Task<Message> {
    cosmic::task::future(async move {
        tokio::time::sleep(UNDO_TIME).await;
        Message::UndoExpired(number)
    })
}

/// Ends the process. Closing the window through the toolkit can crash it while its Wayland thread is
/// still cleaning up popups and cursors, so every quit path comes here once its writes are answered.
pub(super) fn leave() -> ! {
    std::process::exit(0)
}

impl App {
    /// What the window says when the server left `fields` ([`eds_calendar::Error::not_kept_fields`]) out of write `id`.
    fn partly_kept_text(&self, id: u64, fields: &[&str]) -> String {
        let names = fields.iter().map(|field| match *field {
            "title" => fl!("kept-not-title"),
            "place" => fl!("kept-not-place"),
            "notes" => fl!("kept-not-notes"),
            "alerts" => fl!("kept-not-alerts"),
            _ => fl!("kept-not-time"),
        });
        let fields = names.collect::<Vec<_>>().join(", ");
        fl!("partly-kept", event = self.title_of(id), fields = fields)
    }

    /// The title of the event that write `id` changed, as the window says it.
    fn title_of(&self, id: u64) -> String {
        let mut writes = self.unanswered.iter().chain(&self.answered);
        let title = writes.find(|w| w.id == id).map(|w| w.title.clone());
        title
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| fl!("untitled"))
    }

    /// What the window says of write `id`, which failed with `e`.
    pub(super) fn failed_text(&self, id: u64, e: &eds_calendar::Error) -> String {
        let fields = e.not_kept_fields();
        if !fields.is_empty() {
            return self.partly_kept_text(id, &fields);
        }
        match e.0.as_str() {
            // They are on a changed event that is not loaded, or the calendars would not have been offered.
            "guests" => fl!("move-guests"),
            "not-kept" => fl!("not-kept"),
            "not-removed" => fl!("not-removed"),
            "changed-there" => fl!("changed-there", event = self.title_of(id)),
            // A removal that was not answered in time: the server may still carry it out.
            code if code.ends_with("; copy-left") => {
                let mut writes = self.unanswered.iter().chain(&self.answered);
                let write = writes.find(|w| w.id == id);
                let calendar = write.map_or_else(String::new, |w| w.source.name.clone());
                fl!("copy-left", calendar = calendar)
            }
            _ => fl!("write-failed"),
        }
    }

    /// Takes the event off the views, removes it, and starts the undo time.
    pub(super) fn stage_delete(
        &mut self,
        entry: Entry,
        choice: Choice,
        stored: Option<&Preview>,
    ) -> Task<Message> {
        self.model.selected = None;
        self.focus = None;
        let Some(op) = self.remove_op(&entry, scope_of(choice)) else {
            self.error = Some(fl!("write-failed"));
            return Task::none();
        };
        let Op::Remove { source, .. } = &op else {
            return Task::none();
        };
        let source = source.clone();
        let suppress = suppress_for(&entry, choice);
        self.model.suppress(suppress.clone());
        let write = self.write(op);
        debug!("window", "delete {write} written");
        self.offer_restore(&entry, source, Change::Deleted(suppress), write, stored)
    }

    /// Writes an edit and offers to take it back. `stored` is what the question found stored of a series.
    pub(super) fn write_undoable(
        &mut self,
        entry: &Entry,
        choice: Choice,
        draft: Draft,
        change: Change,
        stored: Option<&Preview>,
    ) -> Task<Message> {
        let Some(source) = self.model.source(&entry.key.source).cloned() else {
            self.error = Some(fl!("write-failed"));
            return Task::none();
        };
        let write = self.write(Op::Modify {
            source: source.clone(),
            occurrence: Box::new(entry.event.clone()),
            scope: scope_of(choice),
            draft,
        });
        self.offer_restore(entry, source, change, write, stored)
    }

    pub(super) fn offer_restore(
        &mut self,
        entry: &Entry,
        source: eds_calendar::Source,
        change: Change,
        write: u64,
        stored: Option<&Preview>,
    ) -> Task<Message> {
        let back = Back::Restore {
            source: Box::new(source),
            write,
            saved: None,
        };
        let told = self.told_of(entry, matches!(change, Change::Deleted(_)), stored);
        let task = self.offer_undo(change, back);
        if let Some(u) = &mut self.undo {
            u.event = Some((Box::new(entry.clone()), told));
        }
        task
    }

    /// Shows the undo bar for a change that was just written, in place of an older one.
    pub(super) fn offer_undo(&mut self, change: Change, back: Back) -> Task<Message> {
        // An older delete's event stays removed.
        if let Some(Change::Deleted(old)) = self.undo.take().map(|u| u.change) {
            self.settled.push(old);
        }
        self.undo_count += 1;
        let number = self.undo_count;
        // Nobody did this just now, so nobody is looking for it: it stays until it is closed.
        let stays = matches!(change, Change::DaysMissing { .. });
        self.undo = Some(Undoable {
            change,
            back,
            number,
            event: None,
        });
        if stays {
            Task::none()
        } else {
            undo_timer(number)
        }
    }

    /// Undo: takes the last change back, asking first when that mails someone.
    pub(super) fn undo_change(&mut self) -> Task<Message> {
        // A drop would replace the question, or write over what was just put back.
        if self.blocked() || self.drag.is_some() {
            return Task::none();
        }
        let Some(u) = &self.undo else {
            return Task::none();
        };
        let removed = matches!(u.change, Change::Deleted(_));
        // Putting the event back mails the people the change did, and any guests the series has got since.
        let asks = u.event.as_ref().and_then(|(entry, told)| {
            let who = told.or_else(|| self.model.tells_series(entry, removed))?;
            Some((who, crate::view::popover::title_of(entry)))
        });
        match asks {
            Some((who, title)) => {
                self.pending = Some(Pending::Undo {
                    number: u.number,
                    who,
                    title,
                    removed,
                });
            }
            None => return self.take_back(),
        }
        Task::none()
    }

    /// The yes to an undo that mails someone.
    pub(super) fn undo_and_tell(&mut self) -> Task<Message> {
        let number = self.undo.as_ref().map(|u| u.number);
        if number.is_some_and(|n| self.pending.take_if(|p| p.holds_undo(n)).is_some()) {
            return self.take_back();
        }
        Task::none()
    }

    /// Closes the question without doing anything. A change kept this way can still be undone for a while.
    pub(super) fn cancel_pending(&mut self) -> Task<Message> {
        let Some(pending) = self.pending.take() else {
            return Task::none();
        };
        match &mut self.undo {
            Some(u) if pending.holds_undo(u.number) => {
                self.undo_count += 1;
                u.number = self.undo_count;
                undo_timer(u.number)
            }
            _ => Task::none(),
        }
    }

    /// Takes the last change back. An event change that has not been answered yet is restored after the answer.
    fn take_back(&mut self) -> Task<Message> {
        let Some(u) = self.undo.take() else {
            return Task::none();
        };
        match u.back {
            Back::Nothing => {}
            Back::Restore {
                source,
                saved: Some(saved),
                ..
            } => self.restore(*source, u.change, saved),
            Back::Restore { .. } => self.undo_asked.push(u),
            Back::Reopen => {
                return self.reopen();
            }
            Back::Series { uid, kept } => {
                let saved = crate::reminders::change_extras(|x| x.restore(&uid, &kept));
                self.report_extras(saved);
                self.follow_series();
            }
            Back::Steps {
                mut steps,
                fields,
                left,
                ..
            } => {
                let zone = self.model.zone;
                let list = left.as_ref().map(|(key, _)| key.source.as_str());
                let source = list.and_then(|uid| self.model.source(uid)).cloned();
                let book = &mut self.model.tasks;
                if let Some((key, left)) = &left
                    && let Some(now) = book.get(key)
                    && !same_task(&now.task, left)
                {
                    debug!("window", "a task changed since was not undone");
                    self.error = Some(fl!("undo-task-changed"));
                    return Task::none();
                }
                let saved = match (fields, left, source) {
                    (Some((before, Some(_))), Some((_, left)), Some(source)) => {
                        crate::reminders::change_extras(|x| {
                            steps.extend(crate::task_ops::take_back(
                                book, x, &source, &left, *before, zone,
                            ));
                        })
                    }
                    (Some((task, caps)), _, _) => crate::reminders::change_extras(|x| {
                        crate::task_ops::restore_fields(book, x, *task, caps, zone);
                    }),
                    (None, _, _) => Ok(()),
                };
                if !steps.is_empty() {
                    self.send_steps(steps);
                }
                self.report_extras(saved);
                self.follow_series();
            }
        }
        debug!("window", "change undone");
        Task::none()
    }

    fn restore(&mut self, source: eds_calendar::Source, change: Change, saved: Box<Saved>) {
        // What the window says of the change does not count any more.
        self.error = None;
        let write = self.write(Op::Restore {
            source,
            saved: (*saved).clone(),
        });
        let hidden = match change {
            Change::Deleted(what) => Some(what),
            _ => None,
        };
        self.restores.push(Restoring {
            write,
            hidden,
            saved,
        });
    }

    /// Tries again to put back the event that a failed write left half written: the one the bar names.
    pub(super) fn put_back(&mut self) {
        let half = self.half_written.last().filter(|h| h.write.is_none());
        let Some(half) = half else {
            return;
        };
        let op = Op::Restore {
            source: half.source.clone(),
            saved: (*half.saved).clone(),
        };
        let write = self.write(op);
        if let Some(half) = self.half_written.last_mut() {
            half.write = Some(write);
        }
    }

    /// The answer to [`Self::put_back`]; false when write `id` was none.
    fn put_back_answered(
        &mut self,
        id: u64,
        error: Option<&eds_calendar::Error>,
        saved: Option<&Saved>,
    ) -> bool {
        let Some(at) = self.half_written.iter().position(|h| h.write == Some(id)) else {
            return false;
        };
        match error {
            None => {
                self.half_written.remove(at);
            }
            Some(e) if changed_since(e) => {
                self.half_written.remove(at);
                self.error = Some(fl!("restore-changed"));
            }
            // All of it was written, and the server will not have it that way another time either.
            Some(e) if e.0 == "incomplete" => {
                self.half_written.remove(at);
                self.error = Some(fl!("restore-not-kept"));
            }
            Some(_) => {
                // The bar says it already.
                self.error = None;
                let half = &mut self.half_written[at];
                half.write = None;
                if let Some(saved) = saved {
                    *half.saved = saved.clone();
                }
            }
        }
        true
    }

    /// Takes the bar away. A change of the user's can still be undone with the keyboard until its time is over; the
    /// missing days have no time that ends.
    pub(super) fn hide_undo(&mut self) {
        self.undo
            .take_if(|u| matches!(u.change, Change::DaysMissing { .. }));
        self.undo_hidden = self.undo.as_ref().map(|u| u.number);
    }

    pub(super) fn undo_expired(&mut self, number: u64) {
        if self.pending.as_ref().is_some_and(|p| p.holds_undo(number)) {
            return;
        }
        let Some(u) = self.undo.take_if(|u| u.number == number) else {
            return;
        };
        // A delete that is still unanswered: the next read decides what the views show.
        if let Change::Deleted(what) = u.change {
            self.settled.push(what);
        }
    }

    /// Ends the app, after the writes that are still unanswered and a choice of who alerts that is not settled.
    pub(super) fn quit(&mut self) -> Task<Message> {
        self.quitting = true;
        self.leave_if_settled();
        // Starting Evolution's notifier may take its whole wait before the choice is settled.
        let wait = match self.alerts.starting {
            true => super::alerts::START_WAIT + CLOSE_WAIT,
            false => CLOSE_WAIT,
        };
        cosmic::task::future(async move {
            tokio::time::sleep(wait).await;
            Message::QuitNow
        })
    }

    /// The answer to a write: settles changes and restores, runs the write that waited for it, and ends the app
    /// when it was the last one it waited for.
    pub(super) fn on_written(
        &mut self,
        id: u64,
        error: Option<eds_calendar::Error>,
        saved: Option<Box<Saved>>,
    ) -> Task<Message> {
        if error.as_ref().is_some_and(|e| e.0 == "days-missing") {
            let next = self.days_missing(id, saved);
            self.leave_if_settled();
            return next;
        }
        // The change stands also when the server left some of it out.
        let partly = error
            .as_ref()
            .is_some_and(|e| !e.not_kept_fields().is_empty());
        let ok = error.is_none() || partly;
        let error = error.filter(|_| !ok);
        let mut done = self.unanswered.extract_if(.., |w| w.id == id).next();
        match &done {
            Some(done) if ok => keep_answered(&mut self.answered, done.clone()),
            Some(_) => {}
            // Answered before, and not on the server after all.
            None => done = self.answered.extract_if(.., |w| w.id == id).next(),
        }
        let answered = done.clone();
        let mut lost = saved.as_ref().filter(|_| !ok).cloned();
        if self.put_back_answered(id, error.as_ref(), saved.as_deref()) {
            lost = None;
        } else if let Some(done) = done.as_ref().filter(|_| ok) {
            let_go(&mut self.half_written, done);
        }
        if let Some(i) = self.restores.iter().position(|r| r.write == id) {
            let Restoring { hidden, saved, .. } = self.restores.remove(i);
            match &error {
                Some(e) if !saved.missing.is_empty() => {
                    lost = None;
                    self.error = Some(match e.0.as_str() {
                        "incomplete" => fl!("restore-not-kept"),
                        _ if changed_since(e) => fl!("restore-changed"),
                        _ => fl!("write-failed"),
                    });
                }
                // The calendar holds something else than the change left: nothing was written.
                Some(e) if changed_since(e) => self.error = Some(fl!("undo-changed")),
                // A deleted event may be nowhere but here.
                Some(_) => lost = lost.or(Some(saved)),
                None => {}
            }
            // After a restore the old data is right again; after a failed one the event is still gone.
            match hidden {
                Some(what) if ok => self.model.unsuppress(&what),
                Some(what) => self.settled.push(what),
                None => {}
            }
        }
        if let (Some(done), Some(saved)) = (done, lost) {
            warning!("half-written", "write {id} left an event to put back");
            self.error = None;
            let half = HalfWritten {
                source: done.source,
                saved,
                write: None,
            };
            keep_half(&mut self.half_written, half);
        }
        let mut next = Task::none();
        let made = |u: &Undoable| matches!(u.back, Back::Restore { write, .. } if write == id);
        if let Some(i) = self.undo_asked.iter().position(made) {
            let u = self.undo_asked.remove(i);
            next = self.asked_change_answered(u, ok, saved);
        } else if self.undo.as_ref().is_some_and(made) {
            self.change_answered(ok, saved);
            if let Some(u) = self.undo.as_mut().filter(|_| partly) {
                // Only now is there a reason to take it back.
                self.undo_count += 1;
                u.number = self.undo_count;
                next = undo_timer(u.number);
            }
        } else if let (true, Some(done), Some(saved)) = (partly, answered, saved) {
            next = self.offer_late_undo(done, saved);
        }
        if let Some(i) = self.new_days.iter().position(|(write, _)| *write == id) {
            let (_, day) = self.new_days.remove(i);
            if ok {
                next = self.offer_undo(Change::Added(Some(day)), Back::Nothing);
            }
        }
        if let Some(i) = self.chain.iter().position(|(first, _)| *first == id) {
            let (_, then) = self.chain.remove(i);
            if ok {
                self.write(then);
            }
        }
        self.leave_if_settled();
        next
    }

    /// Offers to undo the write `done`, which the server turned out to have kept only in part after the time for its
    /// Undo was over. Not when that mails someone, or when something newer is or was just undone.
    fn offer_late_undo(&mut self, done: Unanswered, saved: Box<Saved>) -> Task<Message> {
        let uid = &done.source.uid;
        let tells = self.model.tells_stored(uid, &saved.events(), false);
        if tells.is_some() || self.undo.is_some() || !self.restores.is_empty() {
            return Task::none();
        }
        let back = Back::Restore {
            source: Box::new(done.source),
            write: done.id,
            saved: Some(saved),
        };
        self.offer_undo(Change::Saved, back)
    }

    /// The save `id` stands, and changed days of the event are missing on the server. Nobody can tell whether another
    /// device put them back to the series, so they come back only when the user says so.
    fn days_missing(&mut self, id: u64, saved: Option<Box<Saved>>) -> Task<Message> {
        // What the save left is no longer there to undo.
        let made = |u: &Undoable| matches!(u.back, Back::Restore { write, .. } if write == id);
        if self.undo.as_ref().is_some_and(made) {
            self.change_answered(true, None);
        }
        let done = self.answered.extract_if(.., |w| w.id == id).next();
        let done = done.or_else(|| self.unanswered.extract_if(.., |w| w.id == id).next());
        let (Some(done), Some(saved)) = (done, saved) else {
            return Task::none();
        };
        warning!("days-missing", "write {id}: changed days are missing");
        self.error = None;
        let days = saved.missing.iter().flat_map(|m| &m.days);
        let days: Vec<&str> = days.map(String::as_str).collect();
        let (count, event) = (days.len(), done.title);
        let mut events = saved.events();
        events.extend(eds_calendar::ical::parse_events(
            &days.concat(),
            chrono_tz::UTC,
        ));
        let tells = self
            .model
            .tells_stored(&done.source.uid, &events, false)
            .is_some();
        if tells || self.undo.is_some() {
            // Adding them would mail the guests, or the bar offers to undo something newer.
            self.error = Some(days_missing_text(count, &event));
            return Task::none();
        }
        let back = Back::Restore {
            source: Box::new(done.source),
            write: id,
            saved: Some(saved),
        };
        self.offer_undo(Change::DaysMissing { count, event }, back)
    }

    /// Ends an app that is quitting once nothing is waited for.
    pub(super) fn leave_if_settled(&self) {
        if self.quitting
            && self.unanswered.is_empty()
            && self.task_waiting.is_empty()
            && !self.alerts.starting
        {
            leave();
        }
    }

    /// The answer to a change whose undo was asked for before it came.
    fn asked_change_answered(
        &mut self,
        u: Undoable,
        ok: bool,
        answer: Option<Box<Saved>>,
    ) -> Task<Message> {
        let Back::Restore { source, write, .. } = u.back else {
            return Task::none();
        };
        match (ok, answer) {
            (true, Some(answer)) => {
                let asked = u.event.as_ref().is_some_and(|(_, told)| told.is_some());
                if !asked && self.mailed(&u.event, &u.change, &answer).is_some() {
                    // Taking it back mails someone, which nobody has said yes to.
                    let back = Back::Restore {
                        source,
                        write,
                        saved: Some(answer),
                    };
                    let shown = self.offer_undo(u.change, back);
                    if let Some(now) = &mut self.undo {
                        now.event = u.event;
                    }
                    return Task::batch([shown, self.undo_change()]);
                }
                self.restore(*source, u.change, answer);
            }
            (true, None) => {
                // Nothing to put back from.
                self.error = Some(fl!("write-failed"));
                if let Change::Deleted(what) = u.change {
                    self.settled.push(what);
                }
            }
            (false, _) => {
                if let Change::Deleted(what) = u.change {
                    self.model.unsuppress(&what);
                }
            }
        }
        Task::none()
    }

    /// Whom a change that was just written mailed, as what was stored before says.
    fn mailed(
        &self,
        event: &Option<(Box<Entry>, Option<Told>)>,
        change: &Change,
        stored: &Saved,
    ) -> Option<Told> {
        let (entry, _) = event.as_ref()?;
        let removed = matches!(change, Change::Deleted(_));
        let source = &entry.key.source;
        self.model.tells_stored(source, &stored.events(), removed)
    }

    /// The answer to the change the undo bar is showing.
    fn change_answered(&mut self, ok: bool, answer: Option<Box<Saved>>) {
        let Some(mut u) = self.undo.take() else {
            return;
        };
        let hidden = match &u.change {
            Change::Deleted(what) => Some(what.clone()),
            _ => None,
        };
        if !ok {
            // The change never happened, so there is nothing left to ask about.
            self.pending.take_if(|p| p.holds_undo(u.number));
            if let Some(what) = hidden {
                self.model.unsuppress(&what);
            }
            return;
        }
        // A deleted event stays off the views until a read has come back without it.
        self.settled.extend(hidden);
        let mailed = answer
            .as_ref()
            .and_then(|a| self.mailed(&u.event, &u.change, a));
        if let Some((_, told)) = &mut u.event {
            *told = told.or(mailed);
        }
        // A save the guests were told about is not taken back quietly, and without what was stored before there
        // is nothing to offer.
        let answer = answer.filter(|_| mailed.is_none() || !matches!(u.change, Change::Saved));
        if let (Back::Restore { saved, .. }, Some(answer)) = (&mut u.back, answer) {
            *saved = Some(answer);
            self.undo = Some(u);
        } else {
            self.pending.take_if(|p| p.holds_undo(u.number));
        }
    }

    /// Lets go of the deletes a finished read has caught up with.
    pub(super) fn release_settled(&mut self) {
        for what in std::mem::take(&mut self.settled) {
            self.model.unsuppress(&what);
        }
    }
}
