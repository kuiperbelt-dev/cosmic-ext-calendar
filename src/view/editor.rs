//! The event editor, and the dialogs of writing: the editor or the question over it.

use account_bar::slots;
use calendar_core::custom::CustomError;
use calendar_core::edit::FormError;
use calendar_core::names;
use chrono::{Datelike, NaiveDate, Weekday};
use cosmic::iced::advanced::text::Paragraph as _;
use cosmic::iced::core::text::{Alignment as TextAlignment, Shaping, Text, Wrapping};
use cosmic::iced::keyboard::{Key, key::Named};
use cosmic::iced::{Alignment, Border, Color, Length, Size, alignment};
use cosmic::widget::text_editor::{self, Binding, KeyPress, Status};
use cosmic::widget::{self, button, column, container, row, text};
use cosmic::{Element, theme};
use eds_calendar::Repeat;

use crate::app::{App, Message, QuickKind, QuickMsg};
use crate::editing::{DateField, Editor, bad_address};
use crate::fl;
use crate::view::keys;
use crate::view::options;
use crate::view::question::{self, told_note};
use crate::view::style::month_name;

const LABEL_W: f32 = 84.0;
const TIME_W: f32 = 110.0;
/// Five lines of notes.
const NOTES_H: f32 = 112.0;
/// The side of a day in the date picker.
const DAY_CELL: f32 = 32.0;
/// The height of the fields with a custom repeat and two alerts. The dialog keeps the one height,
/// so that its buttons stay where they are when rows appear.
const FIELDS_H: f32 = 660.0;
/// What the editor's dialog takes of the window's height around the fields: title, buttons and margins.
const AROUND_FIELDS: f32 = 190.0;
/// The date button's padding, icon and the gap before it.
const DATE_EXTRA: f32 = 56.0;

pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    if let Some(p) = &app.pending {
        return Some(question::dialog(app, p));
    }
    app.editor.as_ref().map(|e| editor(app, e))
}

pub fn labeled<'a>(label: String, field: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Center)
        .push(text::body(label).width(Length::Fixed(LABEL_W)))
        .push(field)
        .into()
}

/// A row that belongs to the one above: its label stands in, its field on the common edge.
pub fn labeled_under<'a>(
    label: String,
    field: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let sp = theme::spacing();
    let label = container(text::body(label))
        .padding([0, 0, 0, sp.space_s])
        .width(Length::Fixed(LABEL_W));
    row::with_capacity(2)
        .spacing(sp.space_s)
        .align_y(Alignment::Center)
        .push(label)
        .push(field)
        .into()
}

fn error_text(e: FormError) -> String {
    match e {
        FormError::StartDate => fl!("form-start-date"),
        FormError::StartTime => fl!("form-start-time"),
        FormError::EndDate => fl!("form-end-date"),
        FormError::EndTime => fl!("form-end-time"),
        FormError::EndBeforeStart => fl!("form-end-before-start"),
        FormError::Repeat(CustomError::Every) => fl!("form-repeat-every"),
        FormError::Repeat(CustomError::Times) => fl!("form-repeat-times"),
        FormError::Repeat(CustomError::Until) => fl!("form-repeat-until"),
        FormError::Repeat(CustomError::UntilBeforeStart) => fl!("form-repeat-before"),
        FormError::Alert => fl!("form-alert"),
    }
}

/// Why the event cannot be saved; None when it can.
fn problem(app: &App, ed: &Editor) -> Option<String> {
    if let Err(e) = ed.form.draft(app.model.zone) {
        return Some(error_text(e));
    }
    let bad = bad_address(&ed.guests).filter(|_| app.can_invite(ed))?;
    Some(fl!("form-guests", address = bad))
}

/// What saving sends to other people.
#[derive(Clone, Copy, PartialEq)]
enum Mail {
    Invitations,
    Changes,
}

fn mail(app: &App, ed: &Editor) -> Option<Mail> {
    match &ed.entry {
        Some(e) if app.model.told(e).is_some() => {
            told_note(app.told_of(e, false, None), false).map(|_| Mail::Changes)
        }
        // Guests typed here are told too, before the event has any.
        _ => (app.can_invite(ed)
            && !ed.guests.trim().is_empty()
            && bad_address(&ed.guests).is_none())
        .then_some(Mail::Invitations),
    }
}

/// The main button names the mail it sends.
fn save_label(new: bool, mail: Option<Mail>) -> String {
    match (new, mail) {
        (true, None) => fl!("add"),
        (true, Some(_)) => fl!("add-and-invite"),
        (false, None) => fl!("save"),
        (false, Some(Mail::Invitations)) => fl!("save-and-invite"),
        (false, Some(Mail::Changes)) => fl!("save-and-tell"),
    }
}

fn editor<'a>(app: &'a App, ed: &'a Editor) -> Element<'a, Message> {
    let problem = problem(app, ed);
    // Which days are changed, and who is told, is asked after Save when the event repeats.
    let asks = ed.entry.as_ref().is_some_and(|e| e.event.repeats);
    let save = button::suggested(save_label(
        ed.entry.is_none(),
        mail(app, ed).filter(|_| !asks),
    ))
    .on_press_maybe((problem.is_none() && !ed.lacks_title()).then_some(Message::SaveForm));
    // The fields scroll in a window too low for them; the title and the buttons stay.
    let sp = theme::spacing();
    let fields = widget::scrollable(container(fields(app, ed)).padding([0, sp.space_xs, 0, 0]))
        .height(Length::Fill);
    let mut dialog = widget::dialog()
        .title(if ed.entry.is_some() {
            fl!("editor-edit-title")
        } else {
            fl!("editor-new-title")
        })
        .control(container(fields).height(Length::Fixed(
            (app.window.1 - AROUND_FIELDS).clamp(120.0, FIELDS_H),
        )))
        .primary_action(save)
        .secondary_action(button::standard(fl!("cancel")).on_press(Message::CancelEdit));
    // Beside the buttons, so that a problem coming or going moves nothing.
    if let Some(problem) = problem {
        dialog = dialog.tertiary_action(text::caption(problem));
    }
    dialog.into()
}

/// The editor's fields, one labeled row each. Every row keeps its place and size while the event is
/// edited: a part that does not apply leaves its room empty.
pub fn fields<'a>(app: &'a App, ed: &'a Editor) -> Element<'a, Message> {
    let sp = theme::spacing();
    let f = &ed.form;
    // A new event can be a task instead, when there is a list to hold it.
    let kind = (ed.entry.is_none() && app.model.task_lists().next().is_some()).then(|| {
        super::quick::kind_switch(
            QuickKind::Event,
            Message::Quick(QuickMsg::Kind(QuickKind::Event)),
            Message::Quick(QuickMsg::FromEditor),
        )
    });
    let title = labeled(
        fl!("editor-title"),
        widget::text_input("", &f.title)
            .id(ed.title_id.clone())
            .on_input(Message::FormTitle)
            .on_submit(|_| Message::SaveForm),
    );
    // An invitation keeps the organizer's times: they show as they are.
    let locked = ed
        .entry
        .as_ref()
        .is_some_and(|e| app.model.is_invitation(e));
    let calendar = (ed.calendars.len() > 1).then(|| {
        let at = ed.calendars.iter().position(|(uid, _)| *uid == f.calendar);
        let dropdown = widget::dropdown(app.calendar_choices(), at, Message::FormCalendar)
            .padding(dropdown_padding());
        labeled(
            fl!("editor-calendar"),
            keys::escape_closes_list(dropdown, Message::ListClosed),
        )
    });
    let toggler = widget::toggler(f.all_day);
    let all_day = labeled(
        fl!("editor-all-day"),
        if locked {
            Element::from(toggler)
        } else {
            widget::mouse_area(toggler.on_toggle(Message::FormAllDay))
                .on_press(Message::SwitchPressed)
                .into()
        },
    );
    let starts = when_row(app, ed, DateField::Start, locked);
    let ends = when_row(app, ed, DateField::End, locked);
    let repeat_days = ed.rule_days(app.model.zone);
    let repeat = (f.repeat != Repeat::Unchanged).then_some(repeat_days);
    let repeat = repeat.flatten().map(|(was, now, tz)| {
        let fields = f.custom.is_some();
        let choices =
            calendar_core::repeat::choices(ed.own_rule(), &f.repeat, fields, was, now, tz);
        // The days are named as they are shown.
        let shown = now - chrono::Duration::days(ed.later());
        let mut names = super::repeat::plain_names(shown);
        if let Some((meaning, rule)) = choices.own.clone().zip(ed.own_rule()) {
            let meaning = calendar_core::repeat::shown(meaning, ed.later());
            names.push(super::repeat::own_words(&meaning, rule, shown));
        }
        names.push(fl!("repeat-custom-row"));
        let at = choices.selected;
        let name = names.get(at).cloned().unwrap_or_default();
        let dropdown =
            widget::dropdown(names, Some(at), Message::FormRepeat).padding(dropdown_padding());
        let field: Element<'a, Message> = if locked {
            in_place(dropdown, name)
        } else {
            keys::escape_closes_list(dropdown, Message::ListClosed)
        };
        labeled(fl!("editor-repeat"), field)
    });
    let custom = f
        .custom
        .as_ref()
        .zip(repeat_days)
        .filter(|_| !locked)
        .map(|(c, (_, now, _))| options::custom_rows(app, ed, c, now));
    let alerts = options::alert_rows(app, ed);
    let location = labeled(
        fl!("editor-location"),
        widget::text_input("", &f.location)
            .on_input(Message::FormLocation)
            .on_submit(|_| Message::SaveForm),
    );
    let can_invite = app.can_invite(ed);
    let may_invite = app.may_invite(ed);
    let guests = may_invite.then(|| {
        let field = labeled(
            fl!("editor-guests"),
            widget::text_input("", &ed.guests)
                .on_input(Message::FormGuests)
                .on_submit(|_| Message::SaveForm),
        );
        slots::reserve(field, can_invite)
    });
    let notes = row::with_capacity(2)
        .spacing(sp.space_s)
        .push(
            container(text::body(fl!("editor-notes")))
                .width(Length::Fixed(LABEL_W))
                .padding([sp.space_xxs, 0, 0, 0]),
        )
        .push(
            widget::TextEditor::new(&ed.notes)
                .height(Length::Fixed(NOTES_H))
                .on_action(Message::FormNotes)
                .key_binding(notes_key)
                .style(notes_style),
        )
        .into();
    let mail = mail(app, ed);
    let told: Option<Element<'a, Message>> = match &ed.entry {
        Some(e) if app.model.told(e).is_some() => {
            mail.map(|_| text::caption(fl!("told-guests")).into())
        }
        _ => may_invite
            .then(|| slots::reserve(text::caption(fl!("told-new-guests")), mail.is_some())),
    };
    // Fixed places: a field keeps the keyboard when a part above it comes or goes.
    slots::under(
        [
            kind,
            Some(title),
            calendar,
            Some(all_day),
            Some(starts),
            Some(ends),
            repeat,
            custom,
            Some(alerts),
            Some(location),
            guests,
            Some(notes),
        ],
        sp.space_xs.into(),
        column::with_capacity(1).push_maybe(told),
    )
    .into()
}

/// Puts a dropdown's text on the left edge of the field column.
pub fn dropdown_padding() -> [u16; 4] {
    let sp = theme::spacing();
    [sp.space_xxs, sp.space_s, sp.space_xxs, 0]
}

/// The text area framed like the one-line fields.
fn notes_style(t: &cosmic::Theme, status: Status) -> text_editor::Style {
    let c = t.cosmic();
    let container = t.current_container();
    let mut background: Color = container.small_widget.into();
    background.a = 0.25;
    text_editor::Style {
        background: background.into(),
        border: Border {
            radius: c.corner_radii.radius_s.into(),
            width: 2.0,
            color: match status {
                Status::Focused { .. } => c.accent.base.into(),
                _ => container.component.divider.into(),
            },
        },
        placeholder: container.on.into(),
        value: c.palette.neutral_9.into(),
        selection: c.accent.base.into(),
    }
}

/// Ctrl+Enter saves, as in quick add; Enter alone breaks the line.
fn notes_key(press: KeyPress) -> Option<Binding<Message>> {
    let save = matches!(press.status, Status::Focused { .. })
        && press.modifiers.command()
        && press.key == Key::Named(Named::Enter);
    if save {
        Some(Binding::Custom(Message::SaveForm))
    } else {
        Binding::from_key_press(press)
    }
}

/// `words` where `field` would be, taking the same room: a value that cannot be changed.
fn in_place<'a>(field: impl Into<Element<'a, Message>>, words: String) -> Element<'a, Message> {
    cosmic::iced::widget::stack![
        slots::reserve(field, false),
        container(text::body(words))
            .height(Length::Fill)
            .align_y(Alignment::Center),
    ]
    .into()
}

/// A date as the date fields write it, such as "Wed, Mar 10, 2027".
pub fn date_text(day: NaiveDate) -> String {
    date_words(
        names::weekday_short(day.weekday()),
        names::month_short(day.month()),
        day.day(),
        day.year(),
    )
}

fn date_words(weekday: String, month: String, day: u32, year: i32) -> String {
    fl!(
        "editor-date-text",
        weekday = weekday,
        month = month,
        day = day.to_string(),
        year = year.to_string()
    )
}

/// How wide `words` are at the interface's text size.
pub fn text_width(words: &str) -> f32 {
    type Paragraph = <cosmic::Renderer as cosmic::iced::advanced::text::Renderer>::Paragraph;
    Paragraph::with_text(Text {
        content: words,
        bounds: Size::INFINITE,
        size: 14.0.into(),
        line_height: Default::default(),
        font: cosmic::font::default(),
        align_x: TextAlignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
        ellipsize: Default::default(),
    })
    .min_bounds()
    .width
}

/// The width of a date button: room for the longest date the locale writes, so no date changes it.
pub fn date_width() -> f32 {
    let wide = text_width;
    let longest = |names: Vec<String>| {
        names
            .into_iter()
            .max_by(|a, b| wide(a).total_cmp(&wide(b)))
            .unwrap_or_default()
    };
    let mut day = Weekday::Mon;
    let weekdays = (0..7)
        .map(|_| {
            let name = names::weekday_short(day);
            day = day.succ();
            name
        })
        .collect();
    let months = (1..=12).map(names::month_short).collect();
    let words = date_words(longest(weekdays), longest(months), 28, 2028);
    (wide(&words) + DATE_EXTRA).ceil()
}

fn when_row<'a>(
    app: &'a App,
    ed: &'a Editor,
    field: DateField,
    locked: bool,
) -> Element<'a, Message> {
    let sp = theme::spacing();
    let f = &ed.form;
    let (label, date, time, on_time): (_, _, _, fn(String) -> Message) = match field {
        DateField::Start => (
            fl!("editor-starts"),
            &f.start_date,
            &f.start_time,
            Message::FormStartTime,
        ),
        // The repeat's last day has no time, and its own row.
        DateField::End | DateField::Until => (
            fl!("editor-ends"),
            &f.end_date,
            &f.end_time,
            Message::FormEndTime,
        ),
    };
    let words = calendar_core::format::parse_date(date).map_or_else(|| date.clone(), date_text);
    let date: Element<'a, Message> = if locked {
        let width = Length::Fixed(ed.date_width);
        let button = button::standard(String::new()).width(width);
        container(in_place(button, words)).width(width).into()
    } else {
        date_button(app, ed, field, words)
    };
    // The time keeps its room when the event is all day.
    let input = widget::text_input("", time)
        .on_input(on_time)
        .on_submit(|_| Message::SaveForm)
        .width(Length::Fixed(TIME_W));
    let time: Element<'a, Message> = if f.all_day {
        slots::reserve(input, false)
    } else if locked {
        container(in_place(input, time.clone()))
            .width(Length::Fixed(TIME_W))
            .into()
    } else {
        input.into()
    };
    // A narrow dialog has the time under the date.
    let fields: Element<'a, Message> = if app.narrow() {
        column::with_capacity(2)
            .spacing(sp.space_xxs)
            .push(date)
            .push(time)
            .into()
    } else {
        row::with_capacity(2)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .push(date)
            .push(time)
            .into()
    };
    labeled(label, fields)
}

/// A date's button, with the picker under it while it is open for this field.
pub fn date_button<'a>(
    app: &'a App,
    ed: &'a Editor,
    field: DateField,
    words: String,
) -> Element<'a, Message> {
    let button = button::standard(words)
        .id(ed.date_ids[field as usize].clone())
        .trailing_icon(widget::icon::from_name("x-office-calendar-symbolic").size(16))
        .on_press(Message::PickDate(field))
        .width(Length::Fixed(ed.date_width));
    let mut anchor = anchored::anchored(button)
        .modal(true)
        .on_close(Message::PickDate(field));
    if let Some(picker) = ed.picker.filter(|p| p.field == field) {
        anchor = anchor.popup(month(app, ed, picker.cursor, field));
    }
    anchor.into()
}

/// The month of the date picker, on the month of the day the keyboard is on.
fn month<'a>(
    app: &'a App,
    ed: &'a Editor,
    cursor: NaiveDate,
    field: DateField,
) -> Element<'a, Message> {
    let f = &ed.form;
    let start = calendar_core::format::parse_date(&f.start_date);
    let end = calendar_core::format::parse_date(&f.end_date);
    let month = mini_month::Month {
        shown: cursor,
        week_start: app.model.week_start,
        today: app.model.today,
        chosen: match field {
            DateField::Start => start,
            DateField::End => end,
            DateField::Until => ed
                .until()
                .and_then(|t| calendar_core::format::parse_date(&t)),
        },
        cursor: Some(cursor),
        range: start.zip(end).filter(|_| field != DateField::Until),
        title: format!("{} {}", month_name(cursor.month()), cursor.year()),
        weekday: names::weekday_short,
        cell: DAY_CELL,
        on_day: Box::new(Message::PickerSelect),
        on_previous: Message::PickerStep(-1),
        on_next: Message::PickerStep(1),
    };
    mini_month::card(mini_month::keys(
        ed.month_id.clone(),
        Message::PickerKey,
        month.view(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_says_when_saving_writes_to_people() {
        let new = |mail| save_label(true, mail);
        let old = |mail| save_label(false, mail);
        assert_eq!(new(None), "Add");
        assert_eq!(old(None), "Save");
        assert_eq!(new(Some(Mail::Invitations)), "Add and invite");
        assert_eq!(old(Some(Mail::Invitations)), "Save and invite");
        assert_eq!(old(Some(Mail::Changes)), "Save and tell guests");
    }
}
