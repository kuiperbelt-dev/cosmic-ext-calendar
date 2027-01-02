//! What the window does when events are created, edited, moved and deleted.

use calendar_core::edit::Form;
use calendar_core::model::Told;
use calendar_core::{Entry, EventKey, ViewKind};
use chrono::{NaiveDate, NaiveDateTime};
use cosmic::Application;
use cosmic::app::Task;
use cosmic::widget;
use cosmic::widget::text_editor;
use cosmic_ext_log::debug;
use eds_calendar::lost::Preview;
use eds_calendar::{Draft, Op, Request, Scope};

use super::delete::scope_of;
use super::{App, HourF32, Message};
use crate::editing::{
    Action, Change, Choice, DateField, Editor, Pending, Picker, Unanswered, changes_rule, guests_of,
};
use crate::fl;
use crate::view;

/// The title of the event `op` changes, as it was, or of the one it adds.
fn title_before(op: &Op) -> String {
    match op {
        Op::Modify { occurrence, .. }
        | Op::Remove { occurrence, .. }
        | Op::Move { occurrence, .. } => occurrence.summary.trim().to_string(),
        Op::Create { draft, .. } | Op::Invite { draft, .. } => draft.summary.trim().to_string(),
        Op::Restore { saved, .. } => {
            let first = saved.events().into_iter().next();
            first.map_or_else(String::new, |e| e.summary.trim().to_string())
        }
        _ => String::new(),
    }
}

impl App {
    /// True when the event has the selection or keyboard ring.
    pub fn ringed(&self, key: &EventKey) -> bool {
        self.model.selected.as_ref() == Some(key) || self.focus.as_ref() == Some(key)
    }

    /// True while a dialog is open: keys that act on events wait.
    pub(crate) fn blocked(&self) -> bool {
        self.editor.is_some()
            || self.quick.is_some()
            || self.pending.is_some()
            || self.import.is_some()
            || self.dialog_open
            || self.color_menu.as_ref().is_some_and(|m| m.picker.is_some())
    }

    /// The event keys act on: the open card's, else the focused one.
    pub(super) fn acting_entry(&self) -> Option<Entry> {
        let key = self.model.selected.as_ref().or(self.focus.as_ref())?;
        self.model.entries().iter().find(|e| &e.key == key).cloned()
    }

    pub(super) fn step_focus(&mut self, dir: i32) -> Task<Message> {
        if self.blocked() || self.model.view == ViewKind::Year {
            return Task::none();
        }
        let from = self.focus.clone();
        let Some(next) = self
            .model
            .step_focus(from.as_ref(), dir, &view::hidden(self))
        else {
            return Task::none();
        };
        self.model.selected = None;
        self.task_focus = None;
        self.focus = Some(next.clone());
        let Some(e) = self.model.entries().iter().find(|e| e.key == next) else {
            return Task::none();
        };
        if self.model.view == ViewKind::Month || e.as_bar {
            return Task::none();
        }
        // Scroll only when the event is outside the part of the grid in view, or so low that its card has no room.
        let top = e.start.time().hour_f32() * view::grid::HOUR_H;
        let mut height = self.scroll_h;
        if height == 0.0 {
            height = (self.window.1 - view::grid::CHROME_ABOVE_HOURS).max(0.0);
        }
        if top < self.scroll_y || top + 2.0 * view::grid::HOUR_H > self.scroll_y + height {
            let y = (top - 2.0 * view::grid::HOUR_H).max(0.0);
            return self.update(Message::Scroll(y));
        }
        Task::none()
    }

    pub(super) fn write(&mut self, op: Op) -> u64 {
        let id = self.next_write;
        self.next_write += 1;
        self.error = None;
        self.model.selected = None;
        self.unanswered.push(Unanswered {
            id,
            source: op.source().clone(),
            uid: op.uid(),
            day: op.day().cloned().map(Box::new),
            title: title_before(&op),
        });
        self.eds.send(Request::Write {
            id,
            op: Box::new(op),
        });
        id
    }

    /// Writes `first`, and `then` once `first` has been stored. If `first` fails, `then` is dropped.
    pub(super) fn write_then(&mut self, first: Op, then: Op) {
        let id = self.write(first);
        self.chain.push((id, then));
    }

    pub(super) fn write_modify(&mut self, entry: &Entry, scope: Scope, draft: Draft) {
        if let Some(source) = self.model.source(&entry.key.source).cloned() {
            self.write(Op::Modify {
                source,
                occurrence: Box::new(entry.event.clone()),
                scope,
                draft,
            });
        } else {
            self.error = Some(fl!("write-failed"));
        }
    }

    pub(super) fn remove_op(&self, entry: &Entry, scope: Scope) -> Option<Op> {
        let source = self.model.source(&entry.key.source)?.clone();
        Some(Op::Remove {
            source,
            occurrence: Box::new(entry.event.clone()),
            scope,
        })
    }

    /// Saves a repeating event's edit for the occurrences `choice` names, with Undo in the bar unless the
    /// guests are told: what they were sent cannot be taken back quietly.
    fn save_series(
        &mut self,
        entry: &Entry,
        choice: Choice,
        draft: Draft,
        stored: Option<&Preview>,
    ) -> Task<Message> {
        if self.told_of(entry, false, stored).is_some() {
            self.write_modify(entry, scope_of(choice), draft);
            return Task::none();
        }
        self.write_undoable(entry, choice, draft, Change::Saved, stored)
    }

    /// Whom a change of the event, or its removal, mails: what is loaded of its series counts, and `stored`,
    /// which has all of it.
    pub fn told_of(&self, entry: &Entry, removed: bool, stored: Option<&Preview>) -> Option<Told> {
        self.model.tells_series(entry, removed).or_else(|| {
            let source = &entry.key.source;
            self.model.tells_stored(source, &stored?.events, removed)
        })
    }

    /// Asks which occurrences a change reaches, and meanwhile what is stored and what each answer would
    /// remove.
    pub(super) fn ask_scope(&mut self, action: Action, entry: Entry) {
        self.previews += 1;
        if let Some(source) = self.model.source(&entry.key.source).cloned() {
            let draft = match &action {
                Action::Save(d) | Action::SaveTo(d, _) | Action::Move(d) | Action::Resize(d) => {
                    Some(Box::new(d.clone()))
                }
                Action::Delete => None,
            };
            self.eds.send(Request::Preview {
                id: self.previews,
                source,
                occurrence: Box::new(entry.event.clone()),
                draft,
            });
        }
        let mut asked = Pending::scope(action, entry);
        if let Pending::Scope { preview, .. } = &mut asked {
            *preview = self.previews;
        }
        self.pending = Some(asked);
    }

    pub(super) fn scope_chosen(&mut self, choice: Choice) -> Task<Message> {
        let (action, entry, stored) = match self.pending.take() {
            Some(Pending::Scope {
                action,
                entry,
                stored,
                ..
            }) => (action, entry, stored),
            other => {
                self.pending = other;
                return Task::none();
            }
        };
        let stored = stored.as_deref();
        match action {
            Action::Save(d) => {
                self.editor = None;
                self.save_series(&entry, choice, d, stored)
            }
            Action::SaveTo(d, to) => {
                self.editor = None;
                self.write_to_other_calendar(&entry, &to, d)
            }
            Action::Move(d) => self.write_undoable(&entry, choice, d, Change::Moved, stored),
            Action::Resize(d) => self.write_undoable(&entry, choice, d, Change::Resized, stored),
            Action::Delete => self.stage_delete(entry, choice, stored),
        }
    }

    /// Writes the drag that waited for a yes to telling the guests.
    pub(super) fn tell_guests(&mut self) -> Task<Message> {
        match self.pending.take() {
            Some(Pending::Guests {
                action: Action::Move(d),
                entry,
            }) => self.write_undoable(&entry, Choice::This, d, Change::Moved, None),
            Some(Pending::Guests {
                action: Action::Resize(d),
                entry,
            }) => self.write_undoable(&entry, Choice::This, d, Change::Resized, None),
            other => {
                self.pending = other;
                Task::none()
            }
        }
    }

    /// The calendar a new event goes to unless the editor says otherwise.
    pub(super) fn default_calendar(&self) -> Option<String> {
        self.model.default_calendar().map(|s| s.uid.clone())
    }

    /// Opens the editor on a new event like the one in hand, to set its time before it is added.
    pub(super) fn duplicate(&mut self) -> Task<Message> {
        let Some(e) = self.acting_entry().filter(|_| !self.blocked()) else {
            return Task::none();
        };
        let calendar = match self.model.is_read_only(&e.key.source) {
            true => self.default_calendar(),
            false => Some(e.key.source.clone()),
        };
        let Some(calendar) = calendar else {
            self.error = Some(fl!("no-writable-calendar"));
            return Task::none();
        };
        let form = Form::from_entry(&e, self.clock24).copy_in(calendar);
        self.open_editor(form, None)
    }

    pub(super) fn open_editor(&mut self, form: Form, entry: Option<Entry>) -> Task<Message> {
        let named = |s: &eds_calendar::Source| (s.uid.clone(), self.calendar_label(s));
        let calendars: Vec<(String, String)> = match &entry {
            Some(e) => self.model.calendars_for(e).map(named).collect(),
            None => self.model.writable_calendars().map(named).collect(),
        };
        self.calendar_names = calendars.iter().map(|(_, n)| n.clone()).collect();
        debug!("window", "editor opened");
        let title_id = widget::Id::new("calendar-editor-title");
        let invited: Vec<String> = entry.as_ref().map_or_else(Vec::new, |e| {
            let me = self.model.my_address(&e.key.source).unwrap_or_default();
            e.event
                .attendees
                .iter()
                .filter(|p| !p.email.eq_ignore_ascii_case(me))
                .map(|p| p.email.clone())
                .collect()
        });
        let notes = form.notes.clone();
        let form = Form {
            week_start: self.model.week_start,
            ..form
        };
        self.editor = Some(Editor {
            form,
            entry,
            title_id: title_id.clone(),
            calendars,
            picker: None,
            date_ids: std::array::from_fn(|_| widget::Id::unique()),
            month_id: widget::Id::unique(),
            notes: text_editor::Content::with_text(&notes),
            date_width: crate::view::editor::date_width(),
            guests: invited.join(", "),
            invited,
            typing_start: None,
            opened: None,
        });
        if let Some(ed) = &mut self.editor {
            ed.opened = Some((ed.form.clone(), ed.guests.clone()));
        }
        self.model.selected = None;
        widget::text_input::focus(title_id)
    }

    /// The first start offered for a new event: today's when today is on show, else the day on show's.
    pub(super) fn new_event_start(&self) -> NaiveDateTime {
        let m = &self.model;
        let (first, last) = m.visible_days();
        let shown = first <= m.today && m.today <= last;
        self.start_on(if shown { m.today } else { m.anchor })
    }

    /// The start offered for a new event on `day`: the next whole hour when that is today, else 9 in the
    /// morning.
    pub(super) fn start_on(&self, day: NaiveDate) -> NaiveDateTime {
        use chrono::Timelike;
        let now = self.model.now;
        let next =
            now.date().and_hms_opt(now.hour(), 0, 0).expect("an hour") + chrono::Duration::hours(1);
        if day == self.model.today && next.date() == day {
            return next;
        }
        day.and_hms_opt(9, 0, 0).expect("nine")
    }

    pub(super) fn form_edit(&mut self, f: impl FnOnce(&mut Form)) {
        if let Some(ed) = &mut self.editor {
            ed.settle_start();
            f(&mut ed.form);
        }
    }

    /// An edit of a start field: the end follows so the length stays.
    pub(super) fn form_start_edit(&mut self, f: impl FnOnce(&mut Form)) {
        if let Some(ed) = &mut self.editor {
            ed.settle_start();
            let before = ed.form.clone();
            f(&mut ed.form);
            ed.form.start_moved(&before);
        }
    }

    /// True when the editor offers the guests field: the calendar's server sends invitations, the user's
    /// address there is known, and the event is a new one or their own that does not repeat and stays in
    /// its calendar.
    pub fn can_invite(&self, ed: &Editor) -> bool {
        self.can_invite_into(ed, &ed.form.calendar)
    }

    /// True when the guests field is offered for one of the calendars the event could go to.
    pub fn may_invite(&self, ed: &Editor) -> bool {
        ed.calendars
            .iter()
            .any(|(uid, _)| self.can_invite_into(ed, uid))
    }

    fn can_invite_into(&self, ed: &Editor, calendar: &str) -> bool {
        self.model.sends_invitations(calendar)
            && self.model.my_address(calendar).is_some()
            && ed.entry.as_ref().is_none_or(|e| {
                *calendar == e.key.source && !e.event.repeats && !self.model.is_invitation(e)
            })
    }

    pub(super) fn save_form(&mut self) -> Task<Message> {
        let Some(mut ed) = self.editor.take() else {
            return Task::none();
        };
        ed.settle_start();
        let draft = ed.form.draft(self.zone()).ok();
        let Some(draft) = draft.filter(|_| !ed.lacks_title()) else {
            self.editor = Some(ed);
            return Task::none();
        };
        self.say_unheard(!ed.form.alerts.is_empty());
        // The guests to set, when the field is offered and holds other ones than it started with.
        let guests = if self.can_invite(&ed) {
            let Some(guests) = guests_of(&ed.guests) else {
                self.editor = Some(ed);
                return Task::none();
            };
            (guests != ed.invited).then_some(guests)
        } else {
            None
        };
        let me = self
            .model
            .my_address(&ed.form.calendar)
            .unwrap_or_default()
            .to_string();
        match ed.entry {
            None => {
                if let Some(source) = self.model.source(&ed.form.calendar).cloned() {
                    self.used_calendar(&source.uid);
                    let day = self.off_view(draft.start.date());
                    let write = self.write(match guests {
                        Some(guests) => Op::Invite {
                            source,
                            draft,
                            me,
                            guests,
                        },
                        None => Op::Create { source, draft },
                    });
                    self.new_days.extend(day.map(|day| (write, day)));
                } else {
                    self.error = Some(fl!("write-failed"));
                }
            }
            Some(ref entry) if ed.form.calendar != entry.key.source => {
                let action = Action::SaveTo(draft, ed.form.calendar.clone());
                // Another rule can take changed events away, which is said first.
                if entry.event.repeats && changes_rule(entry, &action) {
                    self.ask_scope(action, entry.clone());
                    self.editor = Some(ed);
                } else if let Action::SaveTo(draft, to) = action {
                    return self.write_to_other_calendar(entry, &to, draft);
                }
            }
            Some(ref entry) if entry.event.repeats => {
                self.ask_scope(Action::Save(draft), entry.clone());
                // Cancel goes back to what was typed.
                self.editor = Some(ed);
            }
            Some(entry) => match (guests, self.model.source(&entry.key.source).cloned()) {
                (Some(guests), Some(source)) => {
                    let edit = Op::Modify {
                        source: source.clone(),
                        occurrence: Box::new(entry.event.clone()),
                        scope: Scope::This,
                        draft,
                    };
                    let uid = entry.event.uid.clone();
                    self.write_then(
                        edit,
                        Op::Guests {
                            source,
                            uid,
                            me,
                            guests,
                        },
                    );
                }
                _ => self.write_modify(&entry, Scope::This, draft),
            },
        }
        Task::none()
    }

    /// Writes the user's answer to an invitation; the calendar's server sends it on.
    pub(super) fn answer(&mut self, key: &EventKey, answer: eds_calendar::Answer) {
        // The address the invitation names, which need not be the calendar's own.
        let me = self
            .model
            .entries()
            .iter()
            .find(|e| &e.key == key)
            .and_then(|e| self.model.my_invitation(e))
            .map(|(me, _)| me.to_string());
        let (Some(source), Some(me)) = (self.model.source(&key.source).cloned(), me) else {
            self.error = Some(fl!("write-failed"));
            return;
        };
        debug!("window", "invitation answered");
        self.write(Op::Answer {
            source,
            uid: key.uid.clone(),
            me,
            answer,
        });
    }

    /// Moves the event to another calendar with the edit, as it is stored otherwise: its UID, people and alerts
    /// stay. A series moves whole, the edit reaches every occurrence, and Undo is offered.
    fn write_to_other_calendar(&mut self, entry: &Entry, to: &str, draft: Draft) -> Task<Message> {
        let (Some(target), Some(from)) = (
            self.model.source(to).cloned(),
            self.model.source(&entry.key.source).cloned(),
        ) else {
            self.error = Some(fl!("write-failed"));
            return Task::none();
        };
        let sends = |uid: &str| self.model.sends_invitations(uid);
        let without_guests = sends(to) || sends(&from.uid);
        let write = self.write(Op::Move {
            from: from.clone(),
            to: target,
            occurrence: Box::new(entry.event.clone()),
            draft,
            without_guests,
        });
        if !entry.event.repeats {
            return Task::none();
        }
        self.offer_restore(entry, from, Change::Saved, write, None)
    }

    pub(super) fn notes_action(&mut self, action: text_editor::Action) {
        if let Some(ed) = &mut self.editor {
            let edits = action.is_edit();
            ed.notes.perform(action);
            // Notes that were only looked through stay as they were stored.
            if edits {
                ed.form.notes = ed.notes.text();
            }
        }
    }

    /// Opens the date picker of a field, on the day the field names, or closes it when it is open there.
    pub(super) fn pick_date(&mut self, field: DateField) -> Task<Message> {
        let Some(ed) = &mut self.editor else {
            return Task::none();
        };
        if ed.picker.is_some_and(|p| p.field == field) {
            return self.close_picker();
        }
        let text = match field {
            DateField::Start => Some(ed.form.start_date.clone()),
            DateField::End => Some(ed.form.end_date.clone()),
            DateField::Until => ed.until(),
        };
        let cursor = text
            .and_then(|t| calendar_core::format::parse_date(&t))
            .unwrap_or(self.model.today);
        ed.picker = Some(Picker { field, cursor });
        widget::button::focus(ed.month_id.clone())
    }

    /// Closes the date picker and gives the keyboard back to its field.
    pub(super) fn close_picker(&mut self) -> Task<Message> {
        let Some(ed) = &mut self.editor else {
            return Task::none();
        };
        match ed.picker.take() {
            Some(p) => widget::button::focus(ed.date_ids[p.field as usize].clone()),
            None => Task::none(),
        }
    }

    pub(super) fn picker_step(&mut self, months: i32) {
        if let Some(p) = self.editor.as_mut().and_then(|e| e.picker.as_mut()) {
            p.cursor = mini_month::months_later(p.cursor, months);
        }
    }

    pub(super) fn picker_key(&mut self, action: mini_month::Action) -> Task<Message> {
        let today = self.model.today;
        let Some(p) = self.editor.as_mut().and_then(|e| e.picker.as_mut()) else {
            return Task::none();
        };
        if action == mini_month::Action::Choose {
            let day = p.cursor;
            return self.picker_select(day);
        }
        p.cursor = action.moved(p.cursor, today);
        Task::none()
    }

    pub(super) fn picker_select(&mut self, day: NaiveDate) -> Task<Message> {
        let Some(field) = self.editor.as_ref().and_then(|e| e.picker).map(|p| p.field) else {
            return Task::none();
        };
        let text = day.to_string();
        match field {
            DateField::Start => self.form_start_edit(|f| f.start_date = text),
            DateField::End => self.form_edit(|f| f.end_date = text),
            DateField::Until => self.form_edit(|f| {
                if let Some(c) = &mut f.custom {
                    c.until = Some(text);
                }
            }),
        }
        self.close_picker()
    }

    /// Deletes at once, with Undo in the bar. Asks first which occurrences of a repeating event, and
    /// whether to go on when the removal mails someone.
    pub(super) fn ask_delete(&mut self) -> Task<Message> {
        let Some(entry) = self.acting_entry() else {
            return Task::none();
        };
        if self.model.is_read_only(&entry.key.source) || self.blocked() {
            return Task::none();
        }
        if entry.event.repeats {
            self.ask_scope(Action::Delete, entry);
        } else if self.model.tells_series(&entry, true).is_some() {
            self.pending = Some(Pending::ConfirmDelete(entry));
        } else {
            return self.stage_delete(entry, Choice::This, None);
        }
        Task::none()
    }
}
