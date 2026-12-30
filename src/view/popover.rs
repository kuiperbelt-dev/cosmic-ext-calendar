//! The event details card: opens on click or Enter, placed beside its event where it fits.

use calendar_core::Entry;
use calendar_core::format::range_label;
use chrono::{Datelike, Duration, NaiveDate};
use cosmic::iced::widget::container::Style;
use cosmic::iced::{Alignment, Background, Border, Length};
use cosmic::widget::{self, button, column, container, icon, mouse_area, row, text};
use cosmic::{Element, theme};
use eds_calendar::{Answer, Person, Status};

use super::style::{self, entry_color, month_name, weekday_long};
use super::tasks::card_style;
use crate::app::{App, Message};
use crate::fl;

const CARD_W: f32 = 360.0;
const CARD_MAX_H: f32 = 520.0;
/// The invitees listed before the rest are counted.
const SHOWN_PEOPLE: usize = 5;
const DOT: f32 = 12.0;

/// What the answer buttons with their rule and note take of the card's height.
fn answers_h() -> f32 {
    let sp = theme::spacing();
    // 24 for the line of the note and the rule.
    f32::from(sp.space_l + 2 * sp.space_xxs) + 24.0
}

/// What the Edit and Delete row takes of the card's height.
fn actions_h() -> f32 {
    let sp = theme::spacing();
    f32::from(sp.space_l + 2 * sp.space_xs)
}

pub fn title_of(e: &Entry) -> String {
    if e.event.summary.trim().is_empty() {
        fl!("untitled")
    } else {
        e.event.summary.clone()
    }
}

/// Wraps an event's block so a click selects it, and shows the card under it while it is selected.
pub fn clickable<'a>(app: &'a App, e: &Entry, block: Element<'a, Message>) -> Element<'a, Message> {
    let target = mouse_area(block)
        .on_press(Message::Press(e.key.clone()))
        .on_right_press(Message::EventMenu(Some(e.key.clone())));
    if app.event_menu.as_ref() == Some(&e.key) {
        return anchored::anchored(target)
            .popup(menu(app.model.is_read_only(&e.key.source)))
            .modal(true)
            .on_close(Message::EventMenu(None))
            .into();
    }
    if app.model.selected.as_ref() != Some(&e.key) {
        return target.into();
    }
    anchored::anchored(target)
        .popup(card(app, e))
        .modal(true)
        .on_close(Message::Select(None))
        .into()
}

/// The right-click menu of an event. What a read-only calendar cannot do is gray.
fn menu<'a>(read_only: bool) -> Element<'a, Message> {
    let sp = theme::spacing();
    let entry = |label: String, press: Option<Message>| {
        button::custom(text::body(label).width(Length::Fill))
            .padding([sp.space_xxs, sp.space_s])
            .width(Length::Fill)
            .class(theme::Button::MenuItem)
            .on_press_maybe(press)
    };
    let writes = |m: Message| (!read_only).then_some(m);
    let entries = column::with_capacity(3)
        .push(entry(fl!("edit"), writes(Message::EditSelected)))
        .push(entry(fl!("duplicate"), Some(Message::DuplicateSelected)))
        .push(entry(fl!("delete"), writes(Message::DeleteSelected)));
    container(entries)
        .padding(sp.space_xxxs)
        .width(Length::Fixed(160.0))
        .class(theme::Container::custom(card_style))
        .into()
}

/// "May 20", with the year for a day of another one.
pub fn short_date(d: NaiveDate, today_year: i32) -> String {
    let (month, day) = (month_name(d.month()), d.day());
    if d.year() == today_year {
        fl!("short-date", month = month, day = day)
    } else {
        fl!(
            "short-date-year",
            month = month,
            day = day,
            year = d.year().to_string()
        )
    }
}

fn date_label(d: NaiveDate) -> String {
    fl!(
        "all-day-date",
        weekday = weekday_long(d.weekday()),
        month = month_name(d.month()),
        day = d.day()
    )
}

/// The when line: a date, a date and a time range, or two dates for a long event.
pub fn when(e: &Entry, h24: bool) -> String {
    if e.event.all_day {
        return if e.first == e.last {
            date_label(e.first)
        } else {
            fl!(
                "all-day-range",
                first = date_label(e.first),
                last = date_label(e.last)
            )
        };
    }
    if e.start.date() == e.end.date()
        || (e.end.time() == chrono::NaiveTime::MIN && e.end - e.start <= Duration::hours(24))
    {
        let times = if e.end > e.start {
            range_label(e.start.time(), e.end.time(), h24)
        } else {
            calendar_core::format::time_label(e.start.time(), h24)
        };
        return fl!("date-time", date = date_label(e.start.date()), time = times);
    }
    fl!(
        "all-day-range",
        first = fl!(
            "date-time",
            date = date_label(e.start.date()),
            time = calendar_core::format::time_label(e.start.time(), h24)
        ),
        last = fl!(
            "date-time",
            date = date_label(e.end.date()),
            time = calendar_core::format::time_label(e.end.time(), h24)
        )
    )
}

fn reply_label(p: &Person) -> String {
    match p.reply {
        Answer::Accepted => fl!("reply-accepted"),
        Answer::Declined => fl!("reply-declined"),
        Answer::Tentative => fl!("reply-tentative"),
        Answer::NeedsAction | Answer::Delegated => fl!("reply-waiting"),
    }
}

fn person_name(p: &Person) -> String {
    if p.name.is_empty() {
        p.email.clone()
    } else {
        p.name.clone()
    }
}

/// An icon, then content, with a divider above.
fn section<'a>(icon_name: &'static str, content: Element<'a, Message>) -> Element<'a, Message> {
    let sp = theme::spacing();
    column::with_capacity(2)
        .push(style::hline())
        .push(
            row::with_capacity(2)
                .spacing(sp.space_s)
                .padding([sp.space_xs, sp.space_s])
                .push(icon::from_name(icon_name).size(16))
                .push(container(content).width(Length::Fill)),
        )
        .into()
}

fn card<'a>(app: &'a App, e: &Entry) -> Element<'a, Message> {
    let sp = theme::spacing();
    let color = entry_color(app, e);
    let dot = container(widget::space::horizontal().width(DOT))
        .height(Length::Fixed(DOT))
        .class(theme::Container::custom(move |t| Style {
            background: Some(Background::Color(
                color.unwrap_or_else(|| t.cosmic().accent.base.into()),
            )),
            border: Border {
                radius: (DOT / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }));
    let calendar = app
        .model
        .source(&e.key.source)
        .map(|s| s.name.clone())
        .unwrap_or_default();
    let mut head = column::with_capacity(4).spacing(sp.space_xxxs);
    head = head.push(
        row::with_capacity(3)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .push(dot)
            .push(text::title4(title_of(e)).width(Length::Fill))
            .push(text::caption(calendar)),
    );
    head = head.push(text::body(when(e, app.clock24)));
    let mut notes: Vec<String> = Vec::new();
    if e.event.status == Status::Canceled {
        notes.push(fl!("canceled"));
    } else if e.event.status == Status::Tentative {
        notes.push(fl!("tentative"));
    }
    if e.event.repeats {
        notes.push(super::repeat::of(&e.event, e.start.date()).unwrap_or_else(|| fl!("repeats")));
    }
    if !notes.is_empty() {
        head = head.push(text::caption(notes.join(" · ")));
    }
    let mut col = column::with_capacity(8).push(container(head).padding([
        sp.space_s,
        sp.space_s,
        sp.space_xs,
        sp.space_s,
    ]));
    if !e.event.location.trim().is_empty() {
        col = col.push(section(
            "mark-location-symbolic",
            text::body(e.event.location.clone()).into(),
        ));
    }
    if !e.event.conference.is_empty() {
        let url = e.event.conference.clone();
        let body = row::with_capacity(2)
            .align_y(Alignment::Center)
            .push(
                column::with_capacity(2)
                    .width(Length::Fill)
                    .push(text::body(fl!("video-call")))
                    .push(style::one_line(text::caption(url.clone()))),
            )
            .push(button::suggested(fl!("join")).on_press(Message::OpenUrl(url)));
        col = col.push(section("camera-video-symbolic", body.into()));
    }
    if !e.event.attendees.is_empty() {
        let people = &e.event.attendees;
        let mut list = column::with_capacity(people.len().min(SHOWN_PEOPLE) + 2)
            .spacing(sp.space_xxxs)
            .push(text::body(fl!("invited", count = people.len())));
        for p in people.iter().take(SHOWN_PEOPLE) {
            let is_organizer = e
                .event
                .organizer
                .as_ref()
                .is_some_and(|o| o.email.eq_ignore_ascii_case(&p.email));
            let tag = if is_organizer {
                fl!("organizer")
            } else {
                reply_label(p)
            };
            list = list.push(
                row::with_capacity(2)
                    .push(style::one_line(text::body(person_name(p))).width(Length::Fill))
                    .push(text::caption(tag)),
            );
        }
        if people.len() > SHOWN_PEOPLE {
            let rest: usize = people.len() - SHOWN_PEOPLE;
            list = list.push(text::caption(fl!("more", count = rest)));
        }
        col = col.push(section("system-users-symbolic", list.into()));
    }
    // An organizer who is not among the guests is named on a line of their own.
    if let Some(o) = e.event.organizer.as_ref().filter(|o| {
        !e.event.attendees.is_empty()
            && !e
                .event
                .attendees
                .iter()
                .any(|p| p.email.eq_ignore_ascii_case(&o.email))
    }) {
        col = col.push(section(
            "avatar-default-symbolic",
            text::body(fl!("organized-by", name = person_name(o))).into(),
        ));
    }
    if !e.event.alarms.is_empty() {
        let mut list = column::with_capacity(e.event.alarms.len());
        for a in &e.event.alarms {
            list = list.push(text::body(super::options::alarm_words(
                a,
                e.event.all_day,
                app.clock24,
                app.model.zone,
            )));
        }
        col = col.push(section("alarm-symbolic", list.into()));
    }
    if !e.event.description.trim().is_empty() {
        col = col.push(section(
            "text-x-generic-symbolic",
            text::body(e.event.description.trim().to_string()).into(),
        ));
    }
    let writable = !app.model.is_read_only(&e.key.source);
    let mine = app.model.my_answer(e).filter(|_| writable);
    // The details scroll in what the buttons below them leave of the card.
    let footer =
        if mine.is_some() { answers_h() } else { 0.0 } + if writable { actions_h() } else { 0.0 };
    let body = container(widget::scrollable(col)).max_height(CARD_MAX_H - footer);
    let mut card = column::with_capacity(3).push(body);
    if let Some(mine) = mine {
        card = card.push(answers(app, e, mine));
    }
    if writable {
        card = card.push(
            row::with_capacity(2)
                .spacing(sp.space_xs)
                .padding(sp.space_xs)
                .push(button::standard(fl!("edit")).on_press(Message::EditSelected))
                .push(
                    button::standard(fl!("delete"))
                        .leading_icon(
                            cosmic::widget::icon::from_name("edit-delete-symbolic").size(16),
                        )
                        .on_press(Message::DeleteSelected),
                ),
        );
    }
    container(card)
        .width(Length::Fixed(CARD_W))
        .max_height(CARD_MAX_H)
        .class(theme::Container::custom(|t| {
            let c = t.cosmic();
            Style {
                background: Some(Background::Color(c.bg_component_color().into())),
                text_color: Some(c.on_bg_color().into()),
                border: Border {
                    radius: c.corner_radii.radius_m.into(),
                    width: 1.0,
                    color: c.bg_divider().into(),
                },
                ..Default::default()
            }
        }))
        .into()
}

/// What pressing an answer does: whether the organizer hears of it, and that a series takes one answer.
/// A calendar that sends nothing speaks of an answer as saved only once one is given.
fn answer_note(sends: bool, repeats: bool, answered: bool) -> String {
    match (sends, repeats, answered) {
        (true, false, _) => fl!("answer-sent"),
        (true, true, _) => fl!("answer-sent-series"),
        (false, _, false) => fl!("answer-cannot-send"),
        (false, false, true) => fl!("answer-not-sent"),
        (false, true, true) => fl!("answer-not-sent-series"),
    }
}

/// Accept, Maybe and Decline, with the answer already given marked.
fn answers<'a>(app: &'a App, e: &Entry, mine: Answer) -> Element<'a, Message> {
    let sp = theme::spacing();
    let choice = |label: String, answer: Answer| {
        let b = if mine == answer {
            button::suggested(label)
        } else {
            button::standard(label)
        };
        b.on_press(Message::Answer(e.key.clone(), answer))
    };
    let buttons = row::with_capacity(3)
        .spacing(sp.space_xs)
        .push(choice(fl!("answer-accept"), Answer::Accepted))
        .push(choice(fl!("answer-maybe"), Answer::Tentative))
        .push(choice(fl!("answer-decline"), Answer::Declined));
    let mut col = column::with_capacity(3)
        .spacing(sp.space_xxs)
        .push(style::hline());
    let mut inner = column::with_capacity(2).spacing(sp.space_xxs).push(buttons);
    inner = inner.push(text::caption(answer_note(
        app.model.sends_invitations(&e.key.source),
        e.event.repeats,
        mine != Answer::NeedsAction,
    )));
    col = col.push(container(inner).padding([0, sp.space_xs]));
    col.into()
}
