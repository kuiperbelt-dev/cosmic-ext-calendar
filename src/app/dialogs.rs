//! What the dialogs share: the main button that Enter presses and that takes the keyboard when a question
//! opens, and what closing an editor keeps for Undo.

use std::sync::LazyLock;
use std::time::Duration;

use cosmic::app::Task;
use cosmic::iced::core::keyboard::{Key, Modifiers, key::Named};
use cosmic::widget;
use cosmic::widget::color_picker::ColorPickerUpdate;
use eds_calendar::accounts_install_command;

use super::{App, ColorMsg, Message, QuickMsg};
use crate::editing::{Back, Change, Choice, Dismissed, Pending, choices, step_choice};

/// The main button of the dialog that is up.
pub static DIALOG_PRIMARY: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("calendar-dialog-primary"));

/// A dialog that has no field: its main button takes the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Question,
    Color,
    Accounts,
}

impl App {
    pub(super) fn asked(&self) -> Option<Asked> {
        if self.pending.is_some() || self.import.is_some() {
            Some(Asked::Question)
        } else if self.color_menu.as_ref().is_some_and(|m| m.picker.is_some()) {
            Some(Asked::Color)
        } else if self.dialog_open {
            Some(Asked::Accounts)
        } else {
            None
        }
    }

    /// Puts the keyboard on the main button of a question that has just opened, once it is drawn.
    pub(super) fn focus_asked(&self, before: Option<Asked>) -> Task<Message> {
        if self.asked().is_none_or(|now| Some(now) == before) {
            return Task::none();
        }
        cosmic::task::future(async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            Message::FocusDialog
        })
    }

    /// What the main button of the dialog that is up does.
    fn primary(&self) -> Option<Message> {
        if self.import.is_some() {
            return Some(Message::Import(super::ImportMsg::Add));
        }
        if self.quick.is_some() {
            return Some(Message::Quick(QuickMsg::Add));
        }
        if let Some(p) = &self.pending {
            return Some(match p {
                Pending::Scope { choice, .. } => Message::ScopeChosen(*choice),
                Pending::Guests { .. } => Message::TellGuests,
                Pending::ConfirmDelete(_) => Message::ConfirmDelete,
                Pending::Undo { .. } => Message::UndoAndTell,
            });
        }
        if self.editor.is_some() {
            return Some(Message::SaveForm);
        }
        if self.color_menu.as_ref().is_some_and(|m| m.picker.is_some()) {
            return Some(Message::Color(ColorMsg::Picker(
                ColorPickerUpdate::AppliedColor,
            )));
        }
        self.dialog_open
            .then(|| Message::Copy(accounts_install_command().to_string()))
    }

    /// A key no widget took while a dialog is up: Enter presses the main button, the arrows move between
    /// the choices of a repeating event.
    pub(super) fn dialog_key(&mut self, key: &Key, modifiers: Modifiers) -> Option<Task<Message>> {
        let Key::Named(named) = key else {
            return None;
        };
        if !modifiers.is_empty() {
            return None;
        }
        let step = match named {
            Named::Enter => {
                let message = self.primary()?;
                return Some(cosmic::task::message(cosmic::Action::App(message)));
            }
            Named::ArrowUp => -1,
            Named::ArrowDown => 1,
            _ => return None,
        };
        let Some(Pending::Scope {
            action,
            entry,
            choice,
            ..
        }) = &mut self.pending
        else {
            return None;
        };
        *choice = step_choice(&choices(entry, action), *choice, step);
        Some(Task::none())
    }

    pub(super) fn scope_pick(&mut self, picked: Choice) {
        if let Some(Pending::Scope { choice, .. }) = &mut self.pending {
            *choice = picked;
        }
    }

    pub(super) fn copy(&mut self, text: String) -> Task<Message> {
        self.copied += 1;
        let done = cosmic::task::future(async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            Message::CopiedDone
        });
        Task::batch([cosmic::iced::clipboard::write(text), done])
    }

    /// Closes the editor, keeping what it held for Undo when that differs from what it opened with.
    pub(super) fn dismiss_editor(&mut self) -> Task<Message> {
        match self.editor.take() {
            Some(mut ed) if ed.changed() => {
                ed.picker = None;
                let names = self.calendar_names.clone();
                self.offer_reopen(Dismissed::Editor(Box::new(ed), names))
            }
            _ => Task::none(),
        }
    }

    pub(super) fn dismiss_quick(&mut self) -> Task<Message> {
        let Some(quick) = self.quick.take() else {
            return Task::none();
        };
        let kept = !quick.text.trim().is_empty()
            || quick.from_editor.as_ref().is_some_and(|e| e.changed());
        if !kept {
            return Task::none();
        }
        let names = self.calendar_names.clone();
        self.offer_reopen(Dismissed::Quick(Box::new(quick), names))
    }

    fn offer_reopen(&mut self, what: Dismissed) -> Task<Message> {
        self.dismissed = Some(what);
        self.offer_undo(Change::Discarded, Back::Reopen)
    }

    /// Brings back what was closed, as it was.
    pub(super) fn reopen(&mut self) -> Task<Message> {
        self.model.selected = None;
        match self.dismissed.take() {
            Some(Dismissed::Editor(editor, names)) => {
                self.calendar_names = names;
                let title = editor.title_id.clone();
                self.editor = Some(*editor);
                widget::text_input::focus(title)
            }
            Some(Dismissed::Quick(quick, names)) => {
                self.calendar_names = names;
                let input = quick.input.clone();
                self.quick = Some(*quick);
                widget::text_input::focus(input)
            }
            None => Task::none(),
        }
    }
}
