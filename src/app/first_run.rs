//! Whether this computer's own calendars already hold events: then the first-run screen has nothing to
//! offer that the user needs first.

use cosmic_ext_log::debug;
use std::time::Duration;

use cosmic::app::Task;
use cosmic::widget::toaster::Toast;
use eds_calendar::{Client, Source};

use super::{App, Message};
use crate::fl;

/// How long one question to EDS may take.
const LIMIT: Duration = Duration::from_secs(20);

impl App {
    /// Asks the local calendars, off the window's thread, unless they are known to hold events or the
    /// first-run screen cannot show anyway.
    pub(super) fn ask_local_events(&self) -> Task<Message> {
        if self.local_events == Some(true)
            || self.config.local_only
            || self.model.has_online_calendar()
        {
            return Task::none();
        }
        let local: Vec<Source> = self
            .model
            .calendars()
            .filter(|s| s.backend == "local")
            .cloned()
            .collect();
        cosmic::task::future(async move {
            let found = tokio::task::spawn_blocking(move || {
                Client::connect(None, LIMIT)
                    .is_ok_and(|c| local.iter().any(|s| c.has_events(s).unwrap_or(false)))
            })
            .await
            .unwrap_or(false);
            Message::LocalEvents(found)
        })
    }

    /// "Use this computer only", and what takes it back.
    pub(super) fn use_this_computer(&mut self) -> Task<Message> {
        self.set_local_only(true);
        let toast = Toast::new(fl!("first-run-local-chosen"))
            .action(fl!("undo"), Message::UndoLocalOnly)
            .duration(cosmic::widget::toaster::Duration::Long);
        let shown = self.toasts.push(toast).map(cosmic::Action::App);
        Task::batch([shown, self.scroll_to_hours()])
    }

    fn set_local_only(&mut self, on: bool) {
        self.change_settings(|c| c.local_only = on);
    }

    pub(super) fn undo_local_only(&mut self) -> Task<Message> {
        self.set_local_only(false);
        self.ask_local_events()
    }

    pub(super) fn local_events_answered(&mut self, found: bool) -> Task<Message> {
        debug!("window", "local events: {found}");
        let was_there = self.local_events == Some(true);
        self.local_events = Some(found);
        // The hour grid comes on screen only now, so it is placed now.
        if !was_there && found && self.to_show.is_none() {
            return self.scroll_to_hours();
        }
        Task::none()
    }
}
