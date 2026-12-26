//! Moving between views and days, and the actions of the menus and keys.

use calendar_core::{Model, ViewKind, locale};
use cosmic::Application;
use cosmic::app::Task;
use cosmic::iced::widget::scrollable::AbsoluteOffset;

use super::{
    App, Drawer, HourF32, MenuAction, Message, OPEN_HOUR, Surroundings, log, scroll_later,
    view_model,
};
use crate::settings::Config;
use crate::view;

impl App {
    /// Puts the hour grid back where it was, after something else took its place.
    pub(super) fn restore_scroll(&self) -> Task<Message> {
        scroll_later(self.scroll_y)
    }

    pub(super) fn scroll_grid(&mut self, y: f32) -> Task<Message> {
        self.scroll_y = y;
        cosmic::iced::widget::scrollable::scroll_to(
            self.scroll_id.clone(),
            AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    }

    /// The hour grid reports its position. It starts at its top again when the layout around it changes, and
    /// is then put back where it was.
    pub(super) fn scrolled(&mut self, y: f32) -> Task<Message> {
        let now = Surroundings {
            narrow: self.narrow(),
            error: self.error.is_some(),
            unread: self.model.any_failed(),
            sign_in_bars: view::accounts::bars(self).len(),
        };
        let changed = std::mem::replace(&mut self.surroundings, now) != now;
        if changed && y == 0.0 {
            return self.scroll_grid(self.scroll_y);
        }
        self.scroll_y = y;
        Task::none()
    }

    pub(super) fn scroll_to_hours(&self) -> Task<Message> {
        if !matches!(self.model.view, ViewKind::Week | ViewKind::Day) {
            return Task::none();
        }
        let hour = if self.model.visible_days().0 <= self.model.today
            && self.model.today <= self.model.visible_days().1
        {
            // Today in view: show the morning's last hours and the next ones.
            (self.model.now.time().hour_f32() - 2.0).max(0.0)
        } else {
            OPEN_HOUR
        };
        scroll_later(hour * view::grid::HOUR_H)
    }

    pub(super) fn set_view(&mut self, kind: ViewKind) -> Task<Message> {
        if self.model.view == kind {
            return Task::none();
        }
        self.model.view = kind;
        self.model.selected = None;
        self.task_selected = None;
        self.task_menu = None;
        self.task_focus = None;
        self.view_model = view_model(kind);
        self.change_settings(|c| c.view = kind);
        self.read(false);
        self.scroll_to_hours()
    }

    /// Moves the Year view's day by `days`; the other views have no day cursor.
    pub(super) fn move_cursor(&mut self, days: i64) -> Task<Message> {
        if self.model.view == ViewKind::Year && !self.blocked() {
            let to = self.model.anchor + chrono::Duration::days(days);
            self.navigate(|m| m.go_to(to));
        }
        Task::none()
    }

    /// Shows or hides the drawer. That rebuilds the view under it, so the hour grid is put back where it was.
    pub(super) fn show_drawer(&mut self, shown: bool) -> Task<Message> {
        self.core.set_show_context(shown);
        self.restore_scroll()
    }

    pub(super) fn open_drawer(&mut self, drawer: Drawer) -> Task<Message> {
        self.drawer = drawer;
        let check = match drawer {
            Drawer::Settings => self.check_alerts(),
            _ => Task::none(),
        };
        Task::batch([self.show_drawer(true), check])
    }

    fn toggle_drawer(&mut self, drawer: Drawer) -> Task<Message> {
        if self.core.window.show_context && self.drawer == drawer {
            self.show_drawer(false)
        } else {
            self.open_drawer(drawer)
        }
    }

    pub(super) fn set_show_tasks(&mut self, on: bool) {
        self.model.tasks.show = on;
        self.task_selected = None;
        self.change_settings(|c| c.show_tasks = on);
    }

    pub(super) fn show_second_zone(&mut self, on: bool) {
        self.change_settings(|c| c.show_second_zone = on);
    }

    pub(super) fn apply_config(&mut self, c: Config) {
        let start = locale::week_start(c.week_start);
        let changed = start != self.model.week_start;
        self.model.week_start = start;
        self.model.set_hidden(c.hidden.clone());
        self.model.tasks.show = c.show_tasks;
        self.model.tasks.show_completed = c.show_completed;
        if changed {
            self.read(false);
        }
        if c.colors != self.config.colors {
            self.model.set_own_colors(c.colors.clone());
            self.eds.send(eds_calendar::Request::Sources);
        }
        self.config = c;
    }

    pub(super) fn navigate(&mut self, f: impl FnOnce(&mut Model)) {
        f(&mut self.model);
        self.model.selected = None;
        self.task_selected = None;
        self.read(false);
    }

    pub(super) fn on_menu(&mut self, a: MenuAction) -> Task<Message> {
        if self.search.is_some() {
            match a {
                MenuAction::CursorUp => return self.search_step(-1),
                MenuAction::CursorDown => return self.search_step(1),
                // These show the calendar again.
                MenuAction::Today
                | MenuAction::Previous
                | MenuAction::Next
                | MenuAction::NewEvent
                | MenuAction::Day
                | MenuAction::Week
                | MenuAction::Month
                | MenuAction::Year => self.close_search(),
                MenuAction::FocusNext
                | MenuAction::FocusPrevious
                | MenuAction::OpenFocused
                | MenuAction::EditSelected
                | MenuAction::DeleteSelected => return Task::none(),
                _ => {}
            }
        }
        match a {
            MenuAction::Find => self.open_search(),
            MenuAction::Accounts => self.update(Message::OpenAccounts),
            MenuAction::CloseWindow | MenuAction::Quit => self.quit(),
            MenuAction::Undo => self.update(Message::Undo),
            MenuAction::Today => self.update(Message::Today),
            MenuAction::Previous => self.update(Message::Go(-1)),
            MenuAction::Next => self.update(Message::Go(1)),
            MenuAction::Refresh => {
                self.read_again();
                Task::none()
            }
            MenuAction::NewEvent => self.update(Message::NewEvent),
            MenuAction::FocusNext => self.step_focus(1),
            MenuAction::FocusPrevious => self.step_focus(-1),
            MenuAction::OpenFocused => {
                if self.model.view == ViewKind::Year && !self.blocked() {
                    return self.update(Message::OpenDay(self.model.anchor));
                }
                if !self.blocked() && self.model.selected.is_none() && self.focus.is_some() {
                    log("event opened from the keyboard");
                    self.model.selected = self.focus.clone();
                }
                Task::none()
            }
            MenuAction::EditSelected => self.update(Message::EditSelected),
            MenuAction::DeleteSelected => self.update(Message::DeleteSelected),
            MenuAction::ToggleSidebar if self.narrow() => {
                self.narrow_sidebar = !self.narrow_sidebar;
                Task::none()
            }
            MenuAction::ToggleSidebar => {
                let open = !self.config.sidebar_open;
                self.change_settings(|c| c.sidebar_open = open);
                Task::none()
            }
            MenuAction::Day => self.set_view(ViewKind::Day),
            MenuAction::Week => self.set_view(ViewKind::Week),
            MenuAction::Month => self.set_view(ViewKind::Month),
            MenuAction::Year => self.set_view(ViewKind::Year),
            MenuAction::CursorLeft => self.move_cursor(-1),
            MenuAction::CursorRight => self.move_cursor(1),
            MenuAction::CursorUp => self.move_cursor(-7),
            MenuAction::CursorDown => self.move_cursor(7),
            MenuAction::ShowTasks => {
                self.set_show_tasks(!self.config.show_tasks);
                Task::none()
            }
            MenuAction::ShowCompleted => {
                let on = !self.config.show_completed;
                self.model.tasks.show_completed = on;
                self.change_settings(|c| c.show_completed = on);
                Task::none()
            }
            MenuAction::SecondZone => {
                // With no zone chosen yet there is nothing to show: ask for one.
                if self.config.second_zone.is_empty() {
                    return self.open_drawer(Drawer::Settings);
                }
                let on = !self.config.show_second_zone;
                self.show_second_zone(on);
                Task::none()
            }
            MenuAction::Settings => self.toggle_drawer(Drawer::Settings),
            MenuAction::Shortcuts => self.toggle_drawer(Drawer::Shortcuts),
            MenuAction::About => self.toggle_drawer(Drawer::About),
        }
    }
}
