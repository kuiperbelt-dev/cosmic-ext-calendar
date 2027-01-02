//! The question about a calendar file: what it holds, and the calendar it goes to.

use calendar_core::model::make_entry;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, column, container, row, scrollable, text};
use cosmic::{Element, theme};

use super::editor::dropdown_padding;
use super::popover::{title_of, when};
use crate::app::{App, DIALOG_PRIMARY, Import, ImportMsg, Message};
use crate::fl;

const LABEL_W: f32 = 96.0;
const LIST_H: f32 = 264.0;
/// The notes a single event shows: this many lines, of about this many characters.
const NOTE_LINES: usize = 3;
const NOTE_CHARS: usize = 160;

fn labeled<'a>(label: String, field: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Center)
        .push(text::body(label).width(Length::Fixed(LABEL_W)))
        .push(field)
        .into()
}

fn words<'a>(label: String, value: String) -> Element<'a, Message> {
    labeled(label, text::body(value).width(Length::Fill))
}

fn short_notes(notes: &str) -> String {
    let lines = notes.lines().filter(|l| !l.trim().is_empty());
    let shown: String = lines.take(NOTE_LINES).collect::<Vec<_>>().join("\n");
    match shown.char_indices().nth(NOTE_CHARS) {
        Some((at, _)) => format!("{}…", &shown[..at]),
        None if shown.len() < notes.trim().len() => format!("{shown}…"),
        None => shown,
    }
}

/// The one event of a file, spelled out.
fn one<'a>(app: &App, import: &Import) -> Element<'a, Message> {
    let entry = make_entry(import.found.items[0].event.clone(), app.model.zone);
    let mut col = column::with_capacity(6)
        .spacing(theme::spacing().space_xxs)
        .push(text::heading(title_of(&entry)))
        .push(words(fl!("import-when"), when(&entry, app.clock24)));
    let place = entry.event.location.trim();
    if !place.is_empty() {
        col = col.push(words(fl!("import-where"), place.to_string()));
    }
    if entry.event.repeats {
        let rule = super::repeat::of(&entry.event, entry.start.date());
        col = col.push(words(
            fl!("import-repeats"),
            rule.unwrap_or_else(|| fl!("repeats")),
        ));
    }
    let notes = short_notes(&entry.event.description);
    if !notes.is_empty() {
        col = col.push(words(fl!("import-notes"), notes));
    }
    col.into()
}

/// The events of a file with a box each.
fn list<'a>(app: &App, import: &Import) -> Element<'a, Message> {
    let sp = theme::spacing();
    let mut col = column::with_capacity(import.found.items.len())
        .spacing(sp.space_xxs)
        .padding([0, sp.space_s, 0, 0]);
    for (i, item) in import.found.items.iter().enumerate() {
        let entry = make_entry(item.event.clone(), app.model.zone);
        let here = import.here[i];
        let mut said = when(&entry, app.clock24);
        if here {
            said = format!("{said} · {}", fl!("import-here"));
        }
        let mut line = widget::checkbox(import.on[i] && !here);
        if !here {
            line = line.on_toggle(move |on| Message::Import(ImportMsg::Check(i, on)));
        }
        col = col.push(
            row::with_capacity(2)
                .spacing(sp.space_xs)
                .align_y(Alignment::Center)
                .push(line)
                .push(
                    column::with_capacity(2)
                        .push(text::body(title_of(&entry)))
                        .push(text::caption(said))
                        .width(Length::Fill),
                ),
        );
    }
    container(scrollable(col))
        .max_height(LIST_H)
        .width(Length::Fill)
        .into()
}

pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    let import = app.import.as_deref()?;
    if import.calendars.is_empty() {
        return None;
    }
    let sp = theme::spacing();
    let found = &import.found;
    let single = found.items.len() == 1;
    let dropdown = widget::dropdown(&import.names, Some(import.calendar), |i| {
        Message::Import(ImportMsg::Calendar(i))
    })
    .padding(dropdown_padding());
    let mut col = column::with_capacity(6)
        .spacing(sp.space_xs)
        .push(if single {
            one(app, import)
        } else {
            list(app, import)
        })
        .push(labeled(
            fl!("import-calendar"),
            super::keys::escape_closes_list(dropdown, Message::ListClosed),
        ));
    let notes = [
        (single && import.here[0]).then(|| fl!("import-here")),
        found.invitation.then(|| fl!("import-invitation")),
        found
            .items
            .iter()
            .any(|i| i.unknown_zone)
            .then(|| fl!("import-zone")),
        (found.tasks > 0).then(|| fl!("import-tasks-left", count = found.tasks)),
        (found.unreadable > 0).then(|| fl!("import-unread-left", count = found.unreadable)),
    ];
    for note in notes.into_iter().flatten() {
        col = col.push(text::caption(note));
    }
    let count = import.picked().count();
    let title = if single {
        fl!("import-add-one")
    } else {
        fl!("import-add-many", count = count)
    };
    let ready = !import.checking && count > 0;
    Some(
        widget::dialog()
            .title(title)
            .control(col)
            .primary_action(
                button::suggested(fl!("add"))
                    .id(DIALOG_PRIMARY.clone())
                    .on_press_maybe(ready.then_some(Message::Import(ImportMsg::Add))),
            )
            .secondary_action(
                button::standard(fl!("cancel")).on_press(Message::Import(ImportMsg::Cancel)),
            )
            .into(),
    )
}
