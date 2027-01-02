//! Presses and drags on the grids: moving an event, and creating one by pressing an empty slot.

use calendar_core::edit::{self, Form};
use calendar_core::{Entry, EventKey, ViewKind};
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use cosmic::iced::Point;
use cosmic_ext_log::debug;

use super::{App, Message};
use crate::editing::{Action, Change, Choice, Creating, DayGrid, Drag, DragKind, Pending};
use crate::view;
use cosmic::app::Task;

/// Height of one quarter hour in the Week and Day grids.
pub const QUARTER_H: f32 = view::grid::HOUR_H / 4.0;

impl App {
    /// The width of one day column of the Week or Day grid.
    pub(crate) fn column_width(&self, columns: usize) -> f32 {
        let sidebar = if self.sidebar_shown() {
            view::chrome::SIDEBAR_W
        } else {
            0.0
        };
        // The grid's right padding and the scroll bar.
        let right = f32::from(cosmic::theme::spacing().space_xs) + 12.0;
        ((self.content_w() - sidebar - view::grid::gutter_w(self) - right) / columns.max(1) as f32)
            .max(1.0)
    }

    /// The width of a Month cell and the height of a Month week.
    pub fn month_cell(&self) -> (f32, f32) {
        let sidebar = if self.sidebar_shown() {
            view::chrome::SIDEBAR_W
        } else {
            0.0
        };
        let right = f32::from(cosmic::theme::spacing().space_xs);
        (
            ((self.content_w() - sidebar - right) / 7.0).max(1.0),
            self.month_week_h.get().max(1.0),
        )
    }

    /// The shift a move has made so far: days, and minutes for a timed event in one column.
    pub(super) fn drag_shift(&self) -> Option<(i64, i64)> {
        let d = self.drag.as_ref().filter(|d| d.active)?;
        let o = d.origin?;
        let (dx, dy) = (d.at.x - o.x, d.at.y - o.y);
        match d.kind {
            DragKind::Time { column, columns } => {
                let (days, minutes) =
                    edit::drag_shift(dx, dy, self.column_width(columns), view::grid::HOUR_H);
                Some((edit::clamp_days(days, column, columns), minutes))
            }
            DragKind::Days(g) => {
                let mut days = (dx / g.cell_w).round() as i64;
                if let Some(h) = g.row_h {
                    days += 7 * (dy / h).round() as i64;
                }
                Some((edit::clamp_span(days, g.first, g.last, g.total), 0))
            }
            DragKind::Resize => Some(edit::drag_shift(0.0, dy, 0.0, view::grid::HOUR_H)),
            DragKind::Out => None,
        }
    }

    /// Where the dragged event would land: its new start and end.
    pub fn drag_preview(&self) -> Option<(EventKey, NaiveDateTime, NaiveDateTime)> {
        let (days, minutes) = self.drag_shift()?;
        let key = self.drag.as_ref()?.key.clone();
        let e = self.model.entries().iter().find(|e| e.key == key)?;
        let (s, t) = match self.drag.as_ref()?.kind {
            DragKind::Time { .. } => edit::shifted(e.start, e.end, days, minutes),
            DragKind::Days(_) => edit::shifted_days(e.start, e.end, days),
            DragKind::Resize => (e.start, edit::resized(e.start, e.end, minutes)),
            DragKind::Out => return None,
        };
        Some((key, s, t))
    }

    /// The days a dragged bar or month event would cover, for the views to tint.
    pub fn drag_days(&self) -> Option<(NaiveDate, NaiveDate)> {
        let d = self.drag.as_ref()?;
        if !matches!(d.kind, DragKind::Days(_)) {
            return None;
        }
        let (days, _) = self.drag_shift()?;
        let e = self.model.entries().iter().find(|e| e.key == d.key)?;
        Some((
            e.first + Duration::days(days),
            e.last + Duration::days(days),
        ))
    }

    pub(super) fn press(&mut self, key: EventKey) {
        let Some(e) = self.model.entries().iter().find(|e| e.key == key) else {
            return;
        };
        let (vis_first, vis_last) = self.model.visible_days();
        let inside = e.first >= vis_first && e.last <= vis_last;
        let total = (vis_last - vis_first).num_days() + 1;
        let first = (e.first - vis_first).num_days();
        let last = (e.last - vis_first).num_days();
        let kind = if self.model.view == ViewKind::Month {
            let (cell_w, row_h) = self.month_cell();
            Some(DragKind::Days(DayGrid {
                cell_w,
                row_h: Some(row_h),
                first,
                last,
                total,
            }))
        } else if e.as_bar || e.event.all_day || e.first != e.last {
            Some(DragKind::Days(DayGrid {
                cell_w: self.column_width(total as usize),
                row_h: None,
                first,
                last,
                total,
            }))
        } else {
            Some(DragKind::Time {
                column: first.max(0) as usize,
                columns: total as usize,
            })
        };
        let movable = inside && self.times_can_change(e);
        // With a dialog or the editor up a press only selects.
        let out = (!self.blocked()).then_some(DragKind::Out);
        match kind.filter(|_| movable).or(out) {
            Some(kind) => {
                self.given = None;
                self.drag = Some(Drag {
                    key,
                    origin: None,
                    at: Point::ORIGIN,
                    active: false,
                    kind,
                });
            }
            None => {
                debug!("window", "event selected");
                self.focus = Some(key.clone());
                self.model.selected = Some(key);
            }
        }
    }

    /// True when the event's times may be changed here and now.
    pub fn times_can_change(&self, e: &Entry) -> bool {
        !self.model.is_read_only(&e.key.source) && !self.model.is_invitation(e) && !self.blocked()
    }

    /// A press on the bottom edge of an event of the Week or Day grid.
    pub(super) fn press_resize(&mut self, key: EventKey) {
        let Some(e) = self.model.entries().iter().find(|e| e.key == key) else {
            return;
        };
        if !self.times_can_change(e) {
            return;
        }
        self.model.selected = None;
        self.drag = Some(Drag {
            key,
            origin: None,
            at: Point::ORIGIN,
            active: false,
            kind: DragKind::Resize,
        });
    }

    /// Whether a place of the pointer is beyond the window's edge.
    fn outside(&self, at: Point) -> bool {
        let (w, h) = self.window;
        at.x < 0.0 || at.y < 0.0 || at.x >= w || at.y >= h
    }

    pub(super) fn release(&mut self) -> Task<Message> {
        let Some(d) = self.drag.as_ref() else {
            return Task::none();
        };
        let key = d.key.clone();
        let kind = d.kind;
        let shift = self.drag_shift();
        let active = d.active;
        let out = kind != DragKind::Resize && active && self.outside(d.at);
        self.drag = None;
        if out {
            // On its way to another app and let go before its file was ready.
            return Task::none();
        }
        let Some(entry) = self.model.entries().iter().find(|e| e.key == key).cloned() else {
            return Task::none();
        };
        if !active || kind == DragKind::Out {
            debug!("window", "event selected");
            self.focus = Some(key.clone());
            self.model.selected = Some(key);
            return Task::none();
        }
        let Some((days, minutes)) = shift.filter(|s| *s != (0, 0)) else {
            return Task::none();
        };
        match kind {
            DragKind::Resize => debug!("window", "event resized by {minutes} minutes"),
            _ => debug!("window", "event moved by {days} days {minutes} minutes"),
        }
        let Ok(mut draft) = Form::from_entry(&entry, self.clock24).draft(self.zone()) else {
            return Task::none();
        };
        (draft.start, draft.end) = match kind {
            DragKind::Time { .. } => edit::shifted(entry.start, entry.end, days, minutes),
            DragKind::Days(_) => edit::shifted_days(draft.start, draft.end, days),
            DragKind::Resize => (draft.start, edit::resized(entry.start, entry.end, minutes)),
            DragKind::Out => return Task::none(),
        };
        // A pull past either bound changes nothing.
        if (draft.start, draft.end) == (entry.start, entry.end) {
            return Task::none();
        }
        let (action, change) = match kind {
            DragKind::Resize => (Action::Resize(draft.clone()), Change::Resized),
            _ => (Action::Move(draft.clone()), Change::Moved),
        };
        if entry.event.repeats {
            self.ask_scope(action, entry);
            Task::none()
        } else if self.model.told(&entry).is_some() {
            self.pending = Some(Pending::Guests { action, entry });
            Task::none()
        } else {
            self.write_undoable(&entry, Choice::This, draft, change, None)
        }
    }

    // Creating by pressing an empty slot.

    pub(super) fn press_slot(&mut self, day: NaiveDate, quarter: u32) {
        if self.blocked() || self.drag.is_some() {
            return;
        }
        self.model.selected = None;
        self.creating = Some(Creating {
            day,
            quarter,
            origin: None,
            at: Point::ORIGIN,
            active: false,
        });
    }

    /// The quarters a press on an empty slot has selected so far: the first, and the one after the last.
    pub fn creating_span(&self) -> Option<(NaiveDate, u32, u32)> {
        let c = self.creating.as_ref()?;
        let dy = match c.origin {
            Some(o) if c.active => c.at.y - o.y,
            _ => 0.0,
        };
        let (a, b) = if c.active {
            edit::quarter_span(c.quarter, dy, QUARTER_H)
        } else {
            let end = (c.quarter + 4).min(edit::QUARTERS);
            (c.quarter, end)
        };
        Some((c.day, a, b))
    }

    pub(super) fn release_creating(&mut self) -> Task<Message> {
        let Some((day, a, b)) = self.creating_span() else {
            return Task::none();
        };
        self.creating = None;
        let Some(cal) = self.default_calendar() else {
            // Before the sources are listed there is nothing to say: the sign shows they are coming.
            if self.loaded {
                self.error = Some(crate::fl!("no-writable-calendar"));
            }
            return Task::none();
        };
        let at = |q: u32| day.and_time(NaiveTime::MIN) + Duration::minutes(15 * i64::from(q));
        debug!("window", "event created from a slot, {} quarters", b - a);
        let mut form = Form::new_span(at(a), at(b), cal, self.clock24);
        form.offer_alert(self.new_alert());
        self.open_editor(form, None)
    }

    /// A press on the empty part of a Month day opens the editor on a new event there.
    pub(super) fn new_on_day(&mut self, day: NaiveDate) -> Task<Message> {
        // With a card or menu open the press only closes it.
        let open = self.model.selected.is_some()
            || self.task_selected.is_some()
            || self.task_menu.is_some();
        if self.blocked() || self.drag.is_some() || open {
            return Task::none();
        }
        let Some(cal) = self.default_calendar() else {
            // Before the sources are listed there is nothing to say: the sign shows they are coming.
            if self.loaded {
                self.error = Some(crate::fl!("no-writable-calendar"));
            }
            return Task::none();
        };
        let mut form = Form::new_at(self.start_on(day), cal, self.clock24);
        form.offer_alert(self.new_alert());
        debug!("window", "event started on a day of the month");
        self.open_editor(form, None)
    }

    /// A press on an empty day of the all-day row opens the editor on an all-day event.
    pub(super) fn press_all_day(&mut self, day: NaiveDate) -> Task<Message> {
        if self.blocked() {
            return Task::none();
        }
        let Some(cal) = self.default_calendar() else {
            // Before the sources are listed there is nothing to say: the sign shows they are coming.
            if self.loaded {
                self.error = Some(crate::fl!("no-writable-calendar"));
            }
            return Task::none();
        };
        let mut form = Form::new_at(day.and_hms_opt(9, 0, 0).expect("nine"), cal, self.clock24);
        form.set_all_day(true);
        form.end_date = form.start_date.clone();
        form.offer_alert(self.new_alert());
        debug!("window", "all-day event started from the all-day row");
        self.open_editor(form, None)
    }
}
