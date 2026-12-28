//! The search field and the dated list of what it found.

use calendar_core::Entry;
use calendar_core::format::range_label;
use chrono::{Datelike, NaiveDate};
use cosmic::app::Task;
use cosmic::iced::widget::container::Style;
use cosmic::iced::widget::scrollable::RelativeOffset;
use cosmic::iced::{Alignment, Background, Border, Length};
use cosmic::widget::{self, button, column, container, icon, row, text};
use cosmic::{Element, theme};

use super::popover;
use super::style::{self, entry_color, month_name, one_line, weekday_long, with_alpha};
use crate::app::{App, Message, Search};
use crate::fl;

const TIME_W: f32 = 130.0;
const DOT: f32 = 10.0;
const LIST_MAX_W: f32 = 760.0;

static LIST_ID: std::sync::LazyLock<widget::Id> =
    std::sync::LazyLock::new(|| widget::Id::new("calendar-search-results"));

/// Keeps match `i` of `count` in view.
pub fn scroll_to(i: usize, count: usize) -> Task<Message> {
    let y = if count > 1 {
        i as f32 / (count - 1) as f32
    } else {
        0.0
    };
    cosmic::iced::widget::operation::snap_to(LIST_ID.clone(), RelativeOffset { x: 0.0, y })
}

pub fn view<'a>(app: &'a App, search: &'a Search) -> Element<'a, Message> {
    let sp = theme::spacing();
    let selected = search.selected;
    let field = widget::search_input(fl!("search-placeholder"), &search.text)
        .id(search.input.clone())
        .on_input(Message::SearchText)
        .on_clear(Message::SearchText(String::new()))
        .on_submit(move |_| Message::SearchOpen(selected))
        .width(Length::Fill);
    let top = row::with_capacity(2)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        .padding([sp.space_xs, sp.space_s, sp.space_xxs, sp.space_s])
        .push(field)
        .push(button::standard(fl!("close")).on_press(Message::SearchClose));
    column::with_capacity(2)
        .push(top)
        .push(results(app, search))
        .into()
}

fn note<'a>(line: String) -> Element<'a, Message> {
    container(text::body(line))
        .padding(theme::spacing().space_l)
        .center_x(Length::Fill)
        .into()
}

fn results<'a>(app: &'a App, search: &'a Search) -> Element<'a, Message> {
    let sp = theme::spacing();
    if search.text.trim().is_empty() {
        return widget::space::vertical().height(Length::Fill).into();
    }
    let Some(answer) = &search.answer else {
        return note(fl!("search-running"));
    };
    let found = &answer.found;
    let mut list = column::with_capacity(found.len() * 2 + 3)
        .spacing(sp.space_xxxs)
        .max_width(LIST_MAX_W);
    if answer.failed > 0 {
        list = list.push(note(fl!("search-failed")));
    }
    if found.is_empty() {
        list = list.push(note(fl!("search-nothing")));
    }
    let mut day: Option<NaiveDate> = None;
    for (i, e) in found.upcoming.iter().chain(&found.earlier).enumerate() {
        if i == found.upcoming.len() {
            list = list.push(container(text::title4(fl!("search-earlier"))).padding([
                sp.space_s,
                sp.space_xs,
                0,
                sp.space_xs,
            ]));
            day = None;
        }
        if day != Some(e.first) {
            day = Some(e.first);
            list = list.push(
                container(text::caption_heading(date_heading(
                    e.first,
                    app.model.today,
                )))
                .padding([sp.space_s, sp.space_xs, sp.space_xxxs, sp.space_xs]),
            );
        }
        list = list.push(result(
            app,
            e,
            i == search.selected,
            app.narrow(),
            Message::SearchOpen(i),
        ));
    }
    if found.more > 0 {
        list = list.push(note(fl!("search-more", count = found.more)));
    }
    widget::scrollable(
        container(list)
            .padding([0.0, f32::from(sp.space_s)])
            .center_x(Length::Fill),
    )
    .id(LIST_ID.clone())
    .height(Length::Fill)
    .into()
}

/// The day of a match, with the year when it is not this year's.
pub(super) fn date_heading(d: NaiveDate, today: NaiveDate) -> String {
    let day = fl!(
        "all-day-date",
        weekday = weekday_long(d.weekday()),
        month = month_name(d.month()),
        day = d.day()
    );
    if d.year() == today.year() {
        day
    } else {
        fl!("date-year", date = day, year = d.year().to_string())
    }
}

/// One event of a list: its color, time, title and place. `stacked` puts the time under the title.
pub(super) fn result<'a>(
    app: &'a App,
    e: &Entry,
    selected: bool,
    stacked: bool,
    open: Message,
) -> Element<'a, Message> {
    let sp = theme::spacing();
    let time = if e.event.all_day {
        fl!("all-day")
    } else {
        range_label(e.start.time(), e.end.time(), app.clock24)
    };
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
    let mut words = column::with_capacity(2)
        .width(Length::Fill)
        .push(one_line(text::body(popover::title_of(e))));
    let place = e.event.location.lines().next().unwrap_or_default();
    let under: Vec<String> = (!place.is_empty())
        .then(|| place.to_string())
        .into_iter()
        .chain(super::repeat::of(&e.event, e.start.date()))
        .collect();
    if !under.is_empty() {
        words = words.push(one_line(text::caption(under.join(" · "))));
    }
    let mut line = row::with_capacity(4)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        .push(dot);
    // The time has its own column where there is room, and goes under the title where not.
    if stacked {
        words = words.push(text::caption(time));
    } else {
        line = line.push(text::caption(time).width(Length::Fixed(TIME_W)));
    }
    line = line.push(words);
    if e.event.repeats {
        line = line.push(icon::from_name("media-playlist-repeat-symbolic").size(14));
    }
    let row = button::custom(line)
        .padding([sp.space_xxs, sp.space_xs])
        .width(Length::Fill)
        .class(theme::Button::ListItem(theme::active().cosmic().radius_s()))
        .on_press(open);
    container(row)
        .class(theme::Container::custom(move |t| Style {
            background: selected
                .then(|| Background::Color(with_alpha(t.cosmic().accent.base.into(), 0.14))),
            border: Border {
                radius: style::radius(t).into(),
                width: if selected { 2.0 } else { 0.0 },
                color: t.cosmic().accent.base.into(),
            },
            ..Default::default()
        }))
        .into()
}
