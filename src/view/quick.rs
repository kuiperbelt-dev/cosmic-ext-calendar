//! The quick add dialog: the line, the Event / Task switch, and what was recognized.

use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, column, container, row, text};
use cosmic::{Element, theme};

use super::options::before_words;
use crate::app::{App, Message, QuickKind, QuickMsg, Saves, alert_choices};
use crate::fl;

const LABEL_W: f32 = 84.0;
/// The most parts a line is read into: title, when, location or priority, repeat, calendar or list.
const ROWS: usize = 5;
/// The height of one part's line, and of the two lines a note may take.
const ROW_H: f32 = 21.0;
const NOTE_H: f32 = 34.0;

/// The Event / Task switch of quick add and of a new event's editor.
pub fn kind_switch<'a>(current: QuickKind, event: Message, task: Message) -> Element<'a, Message> {
    let choice = |label: String, kind: QuickKind, press: Message| {
        let b = if current == kind {
            button::suggested(label)
        } else {
            button::standard(label)
        };
        b.on_press(press)
    };
    row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .push(choice(fl!("quick-event"), QuickKind::Event, event))
        .push(choice(fl!("quick-task"), QuickKind::Task, task))
        .into()
}

/// "Alert" and the time before the start, to change.
fn alert_line(app: &App) -> Element<'_, Message> {
    let alert = app.quick_alert();
    let choices = alert_choices();
    let at = choices.iter().position(|c| *c == alert);
    let names = choices
        .iter()
        .map(|c| match c {
            None => fl!("alert-none"),
            Some(before) => before_words(*before, false, app.clock24),
        })
        .collect::<Vec<_>>();
    let list = widget::dropdown(names, at, |i| Message::Quick(QuickMsg::Alert(i)))
        .padding(super::editor::dropdown_padding());
    row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Center)
        .push(text::caption(fl!("editor-alert")).width(Length::Fixed(LABEL_W)))
        .push(super::keys::escape_closes_list(list, Message::ListClosed))
        .into()
}

pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    let quick = app.quick.as_ref()?;
    let reading = app.reading()?;
    let sp = theme::spacing();
    let mut col = column::with_capacity(4)
        .spacing(sp.space_xs)
        .push(kind_switch(
            reading.kind,
            Message::Quick(QuickMsg::Kind(QuickKind::Event)),
            Message::Quick(QuickMsg::Kind(QuickKind::Task)),
        ))
        // Enter adds; with Ctrl it goes on to the details.
        .push(super::keys::ctrl_enter(
            widget::text_input(
                match reading.kind {
                    QuickKind::Event => fl!("quick-event-hint"),
                    QuickKind::Task => fl!("quick-task-hint"),
                },
                &quick.text,
            )
            .id(quick.input.clone())
            .on_input(|t| Message::Quick(QuickMsg::Text(t)))
            .on_submit(|_| Message::Quick(QuickMsg::Add)),
            Message::Quick(QuickMsg::Details),
        ));
    // Every row has its room from the start, so typing never resizes the dialog.
    let typed = !quick.text.trim().is_empty();
    let mut rows = column::with_capacity(ROWS).spacing(sp.space_xxxs);
    let mut parts = reading.rows.iter().filter(|_| typed);
    for _ in 0..ROWS {
        let line: Element<'_, Message> = match parts.next() {
            Some((label, value)) => row::with_capacity(2)
                .spacing(sp.space_s)
                .align_y(Alignment::Center)
                .push(text::caption(label.clone()).width(Length::Fixed(LABEL_W)))
                .push(super::style::one_line(text::body(value.clone())).width(Length::Fill))
                .into(),
            None => widget::space::horizontal().into(),
        };
        rows = rows.push(container(line).height(Length::Fixed(ROW_H)));
    }
    let note = reading.note.clone().filter(|_| typed).unwrap_or_default();
    col = col.push(rows);
    // A task has its own alert from its words, so this line is the event's alone.
    if reading.kind == QuickKind::Event {
        let timed = !matches!(&reading.saves, Some(Saves::Event { draft, .. }) if draft.all_day);
        col = col.push(account_bar::slots::reserve(alert_line(app), timed));
    }
    col = col.push(container(text::caption(note)).height(Length::Fixed(NOTE_H)));
    let ready = reading.saves.is_some();
    // Come from the editor, this dialog takes the editor's size, so the Event / Task switch stays put.
    let body: Element<'_, Message> = match &quick.from_editor {
        Some(ed) => cosmic::iced::widget::stack![
            account_bar::slots::reserve(super::editor::fields(app, ed), false),
            container(col).width(Length::Fill),
        ]
        .into(),
        None => container(col).width(Length::Fill).into(),
    };
    let mut dialog = widget::dialog()
        .title(match reading.kind {
            QuickKind::Event => fl!("editor-new-title"),
            QuickKind::Task => fl!("quick-new-task"),
        })
        .control(body)
        .primary_action(
            button::suggested(fl!("add"))
                .on_press_maybe(ready.then_some(Message::Quick(QuickMsg::Add))),
        )
        .secondary_action(
            button::standard(fl!("cancel")).on_press(Message::Quick(QuickMsg::Cancel)),
        );
    if reading.kind == QuickKind::Event {
        dialog = dialog.tertiary_action(
            button::text(fl!("quick-details"))
                .on_press_maybe(ready.then_some(Message::Quick(QuickMsg::Details))),
        );
    }
    Some(dialog.into())
}
