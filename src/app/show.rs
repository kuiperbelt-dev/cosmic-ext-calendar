//! Showing what a notification or the panel applet names: `--show-event` and `--show-day`, at start or from a
//! second launch.

use calendar_core::ViewKind;
use calendar_core::show::Show;
use chrono::{NaiveDate, Timelike};
use cosmic::Application;
use cosmic::app::Task;
use cosmic_ext_log::debug;

use super::{App, Message};
use crate::fl;
use crate::view;

impl App {
    /// Goes to the day of the event, and opens its card once that day has been read.
    pub(super) fn show_event(&mut self, show: Show) -> Task<Message> {
        debug!("window", "asked to show an event");
        self.close_search();
        self.drawer = None;
        // Month can fold an event into "N more" and Year draws none, so those give way to Day.
        let kind = match self.model.view {
            ViewKind::Week => ViewKind::Week,
            _ => ViewKind::Day,
        };
        self.model.view = kind;
        self.view_model = super::view_model(kind);
        self.config.view = kind;
        let day = show.day(self.model.zone);
        self.navigate(|m| m.go_to(day));
        self.to_show = Some(show);
        self.try_show()
    }

    /// Opens `day` in Day view, as `--show-day` asks.
    pub(super) fn show_day(&mut self, day: NaiveDate) -> Task<Message> {
        debug!("window", "asked to show a day");
        self.close_search();
        self.drawer = None;
        self.update(Message::OpenDay(day))
    }

    /// Opens the awaited event's card if its day is in what has been read.
    pub(super) fn try_show(&mut self) -> Task<Message> {
        let Some(show) = &self.to_show else {
            return Task::none();
        };
        if !self.loaded || self.unavailable {
            return Task::none();
        }
        let day = show.day(self.model.zone);
        if self.model.source(&show.source).is_some() && !self.model.covers(day) {
            return Task::none();
        }
        let show = self.to_show.take().expect("checked above");
        // A calendar switched off in the sidebar is switched on to show what alerted.
        if self.model.source(&show.source).is_some() && !self.model.is_shown(&show.source) {
            self.toggle_calendar(show.source.clone());
        }
        let Some(key) = show.find(self.model.entries(), self.model.zone) else {
            self.error = Some(fl!("event-gone"));
            return Task::none();
        };
        let Some(entry) = self.model.entries().iter().find(|e| e.key == key) else {
            return Task::none();
        };
        let hours = if entry.as_bar {
            super::OPEN_HOUR
        } else {
            (entry.start.time().hour() as f32 - 2.0).max(0.0)
        };
        self.focus = Some(key.clone());
        self.model.selected = Some(key);
        debug!("window", "event shown");
        super::scroll_later(hours * view::grid::HOUR_H)
    }
}
