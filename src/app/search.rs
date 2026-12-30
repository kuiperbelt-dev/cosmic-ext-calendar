//! What the window does while searching.

use cosmic_ext_log::debug;
use std::collections::HashSet;

use calendar_core::{Entry, EventKey, ViewKind};
use chrono::{NaiveDate, Timelike};
use cosmic::app::Task;
use cosmic::widget;

use super::{App, Message};
use crate::search::{Answer, Job};
use crate::view;

/// Where a search result was opened from: the search, and the view and day under it.
pub(super) struct CameFrom {
    search: Search,
    view: ViewKind,
    day: NaiveDate,
}

/// The search in progress.
pub struct Search {
    pub text: String,
    /// The number of the newest query; answers to older ones are dropped.
    seq: u64,
    /// The newest answer; None until the first one arrives.
    pub answer: Option<Answer>,
    pub selected: usize,
    pub input: widget::Id,
}

impl App {
    pub(super) fn open_search(&mut self) -> Task<Message> {
        if self.blocked() {
            return Task::none();
        }
        let input = widget::Id::new("calendar-search");
        if self.search.is_none() {
            self.model.selected = None;
            self.drawer = None;
            self.search = Some(Search {
                text: String::new(),
                seq: 0,
                answer: None,
                selected: 0,
                input: input.clone(),
            });
            self.load_search();
            debug!("window", "search opened");
        }
        widget::text_input::focus(input)
    }

    pub(super) fn close_search(&mut self) {
        if self.search.take().is_some() {
            let _ = self.search_jobs.send(Job::Close);
        }
    }

    /// Reads the calendars for searching, and runs the query again on what comes back.
    pub(super) fn load_search(&mut self) {
        if self.search.is_none() {
            return;
        }
        let _ = self.search_jobs.send(Job::Load {
            sources: self.model.calendars().cloned().collect(),
            zone: self.model.zone,
            today: self.model.today,
        });
        self.run_query();
    }

    pub(super) fn run_query(&mut self) {
        let Some(s) = &mut self.search else { return };
        s.seq += 1;
        let _ = self.search_jobs.send(Job::Query {
            seq: s.seq,
            text: s.text.clone(),
            today: self.model.today,
            hidden: self.config.hidden.iter().cloned().collect::<HashSet<_>>(),
        });
    }

    pub(super) fn search_text(&mut self, text: String) {
        if let Some(s) = &mut self.search {
            s.text = text;
            s.selected = 0;
            self.run_query();
        }
    }

    pub(super) fn search_answer(&mut self, answer: Answer) {
        if let Some(s) = &mut self.search
            && s.seq == answer.seq
        {
            s.selected = s.selected.min(answer.found.len().saturating_sub(1));
            s.answer = Some(answer);
        }
    }

    pub(super) fn search_step(&mut self, dir: i32) -> Task<Message> {
        let Some(s) = &mut self.search else {
            return Task::none();
        };
        let count = s.answer.as_ref().map_or(0, |a| a.found.len());
        s.selected = s
            .selected
            .saturating_add_signed(dir as isize)
            .min(count.saturating_sub(1));
        view::search::scroll_to(s.selected, count)
    }

    /// Leaves search for the match at `i`: its day, with its card open.
    pub(super) fn search_open(&mut self, i: usize) -> Task<Message> {
        let Some(entry) = self
            .search
            .as_ref()
            .and_then(|s| s.answer.as_ref())
            .and_then(|a| a.found.get(i))
            .cloned()
        else {
            return Task::none();
        };
        let (view, day) = (self.model.view, self.model.anchor);
        let search = self.search.take();
        let _ = self.search_jobs.send(Job::Close);
        let task = self.show_entry(&entry);
        self.came_from = search.map(|search| CameFrom { search, view, day });
        task
    }

    /// Goes back to the results a match was opened from, over the view they were over.
    pub(super) fn back_to_results(&mut self) -> Task<Message> {
        let Some(from) = self.came_from.take() else {
            return Task::none();
        };
        self.model.view = from.view;
        self.view_model = super::view_model(from.view);
        self.config.view = from.view;
        self.navigate(|m| m.go_to(from.day));
        self.focus = None;
        let input = from.search.input.clone();
        self.search = Some(from.search);
        self.load_search();
        widget::text_input::focus(input)
    }

    /// The view on `entry`'s day, with its card open.
    fn show_entry(&mut self, entry: &Entry) -> Task<Message> {
        // Month can fold an event into "N more" and Year draws none, so those give way to Day.
        let kind = match self.model.view {
            ViewKind::Week => ViewKind::Week,
            _ => ViewKind::Day,
        };
        self.model.view = kind;
        self.view_model = super::view_model(kind);
        self.config.view = kind;
        self.navigate(|m| m.go_to(entry.first));
        self.focus = Some(entry.key.clone());
        self.model.selected = Some(entry.key.clone());
        let hours = if entry.as_bar {
            super::OPEN_HOUR
        } else {
            (entry.start.time().hour() as f32 - 2.0).max(0.0)
        };
        let y = hours * view::grid::HOUR_H;
        super::scroll_later(y)
    }

    /// Reads the invitations again.
    pub(super) fn load_invitations(&mut self) {
        let _ = self.search_jobs.send(Job::Invitations {
            sources: self.model.calendars().cloned().collect(),
            zone: self.model.zone,
            today: self.model.today,
        });
    }

    pub(super) fn show_invitations(&mut self) -> Task<Message> {
        self.close_search();
        self.model.selected = None;
        self.narrow_sidebar = false;
        self.open_drawer(super::Drawer::Invitations)
    }

    pub(super) fn open_invitation(&mut self, key: &EventKey) -> Task<Message> {
        let Some(entry) = self.invitations.iter().find(|e| &e.key == key).cloned() else {
            return Task::none();
        };
        self.drawer = None;
        self.show_entry(&entry)
    }
}
