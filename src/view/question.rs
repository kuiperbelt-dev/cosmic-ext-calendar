//! The questions asked before something is written: which occurrences of a repeating event, and whether
//! to go on when a change mails someone.

use calendar_core::model::Told;
use cosmic::widget::{self, button, column, container, icon};
use cosmic::{Element, theme};

use crate::app::{App, DIALOG_PRIMARY, Message, event_when};
use crate::editing::{Action, Choice, Pending, choices};
use crate::fl;
use crate::view::popover::title_of;

/// Whom the calendar's server tells about the change of an event, or its removal.
pub fn told_note(told: Option<Told>, removed: bool) -> Option<String> {
    Some(match (told?, removed) {
        (Told::Guests, _) => fl!("told-guests"),
        (Told::Organizer, true) => fl!("told-organizer-removed"),
        // An organizer is never named for a change.
        (Told::Organizer, false) => return None,
    })
}

fn lines<const N: usize>(parts: [Option<String>; N]) -> String {
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// When the change puts the event; None for a removal.
fn new_time(app: &App, action: &Action) -> Option<String> {
    match action {
        Action::Move(d) | Action::Resize(d) => Some(event_when(d, app.clock24)),
        Action::Save(_) | Action::SaveTo(..) | Action::Delete => None,
    }
}

fn cancel<'a>(label: String) -> Element<'a, Message> {
    button::standard(label)
        .on_press(Message::CancelPending)
        .into()
}

fn yes<'a>(label: String, destructive: bool, press: Message) -> Element<'a, Message> {
    let b = if destructive {
        button::destructive(label)
    } else {
        button::suggested(label)
    };
    b.id(DIALOG_PRIMARY.clone()).on_press(press).into()
}

pub fn dialog<'a>(app: &App, p: &'a Pending) -> Element<'a, Message> {
    match p {
        Pending::Guests { action, entry } => {
            let title = match action {
                Action::Resize(_) => fl!("guests-resize-title"),
                _ => fl!("guests-move-title"),
            };
            widget::dialog()
                .title(title)
                .body(lines([Some(title_of(entry)), new_time(app, action)]))
                .primary_action(yes(fl!("guests-save"), false, Message::TellGuests))
                .secondary_action(cancel(fl!("cancel")))
                .into()
        }
        Pending::Undo {
            who,
            title,
            removed,
            ..
        } => {
            // Putting a removed event back invites the guests anew, and answers the organizer again.
            let note = match (who, removed) {
                (Told::Guests, false) => fl!("undo-note-guests"),
                (Told::Guests, true) => fl!("undo-note-invite"),
                (Told::Organizer, _) => fl!("undo-note-organizer"),
            };
            let label = match who {
                Told::Guests => fl!("undo-tell-guests"),
                Told::Organizer => fl!("undo-tell-organizer"),
            };
            widget::dialog()
                .title(fl!("undo-title"))
                .body(lines([Some(title.clone()), Some(note)]))
                .primary_action(yes(label, false, Message::UndoAndTell))
                .secondary_action(cancel(fl!("undo-keep")))
                .into()
        }
        Pending::ConfirmDelete(entry) => widget::dialog()
            .title(fl!("delete-title"))
            .body(lines([
                Some(title_of(entry)),
                told_note(app.told_of(entry, true, None), true),
            ]))
            .primary_action(yes(fl!("delete"), true, Message::ConfirmDelete))
            .secondary_action(cancel(fl!("cancel")))
            .into(),
        Pending::Scope {
            action,
            entry,
            choice,
            stored,
            ..
        } => {
            let removes = matches!(action, Action::Delete);
            let mut rows = column::with_capacity(3).spacing(theme::spacing().space_xs);
            for c in choices(entry, action) {
                let label = match c {
                    Choice::This => fl!("scope-this"),
                    Choice::Following => fl!("scope-following"),
                    Choice::All => fl!("scope-all"),
                };
                rows = rows.push(widget::radio(
                    widget::text::body(label),
                    c,
                    Some(*choice),
                    Message::ScopePick,
                ));
            }
            let name = title_of(entry);
            let title = match action {
                Action::Delete => fl!("scope-delete-title", name = name),
                Action::Move(_) => fl!("scope-move-title", name = name),
                Action::Resize(_) => fl!("scope-resize-title", name = name),
                Action::Save(_) | Action::SaveTo(..) => fl!("scope-save-title", name = name),
            };
            let mut d = widget::dialog().title(title);
            // What the chosen answer takes away besides.
            let lost = stored.as_ref().and_then(|found| match choice {
                Choice::This => None,
                Choice::Following => Some(&found.following),
                Choice::All => Some(&found.all),
            });
            let changed = lost
                .filter(|l| l.changed > 0)
                .map(|l| fl!("scope-removes", count = l.changed));
            let last = lost
                .and_then(|l| l.last)
                .map(|day| fl!("scope-last", date = crate::view::repeat::dated(day)));
            let told = told_note(app.told_of(entry, removes, stored.as_deref()), removes);
            // Red only where mail goes out, which Undo cannot take back.
            let red = removes && told.is_some();
            let press = Message::ScopeChosen(*choice);
            let answer = match (removes, red) {
                (true, false) => button::standard(fl!("delete"))
                    .leading_icon(icon::from_name("edit-delete-symbolic").size(16))
                    .id(DIALOG_PRIMARY.clone())
                    .on_press(press)
                    .into(),
                (true, true) => yes(fl!("delete"), true, press),
                (false, _) => yes(fl!("save"), false, press),
            };
            let notes = lines([new_time(app, action), changed, last, told]);
            if !notes.is_empty() {
                d = d.body(notes);
            }
            d.control(container(rows).width(cosmic::iced::Length::Fill))
                .primary_action(answer)
                .secondary_action(cancel(fl!("cancel")))
                .into()
        }
    }
}
