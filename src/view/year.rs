//! Year: twelve small months. A day with events carries a dot; a click on a day opens it, on a month's
//! name its month.

use std::collections::HashSet;

use calendar_core::range;
use chrono::{Datelike, NaiveDate};
use cosmic::iced::widget::container::Style;
use cosmic::iced::{Alignment, Background, Border, Length};
use cosmic::widget::{self, button, column, container, mouse_area, row};
use cosmic::{Element, theme};

use super::chrome::{SIDEBAR_W, weekday_initials};
use super::style::{self, month_name};
use crate::app::{App, Message};

const CELL: f32 = 30.0;
const DOT: f32 = 4.0;
const MONTH_W: f32 = CELL * 7.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let busy = app.model.busy_days();
    let columns = columns_for(app.window.0, app.sidebar_shown(), f32::from(sp.space_m));
    let year = app.model.anchor.year();
    let mut grid = column::with_capacity(12)
        .spacing(sp.space_m)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    let months: Vec<u32> = (1..=12).collect();
    for line in months.chunks(columns) {
        let mut r = row::with_capacity(columns).spacing(sp.space_m);
        for month in line {
            if let Some(first) = NaiveDate::from_ymd_opt(year, *month, 1) {
                r = r.push(month_block(app, first, &busy));
            }
        }
        grid = grid.push(r);
    }
    widget::scrollable(container(grid).padding([sp.space_xs, sp.space_s]))
        .height(Length::Fill)
        .into()
}

/// As many months side by side as fit, up to four.
fn columns_for(window_w: f32, sidebar: bool, gap: f32) -> usize {
    let room = window_w - if sidebar { SIDEBAR_W } else { 0.0 } - 2.0 * gap;
    let fit = ((room + gap) / (MONTH_W + gap)).floor().max(1.0) as usize;
    // Twelve months divide evenly into one, two, three or four columns.
    fit.min(4)
}

fn month_block<'a>(
    app: &'a App,
    first: NaiveDate,
    busy: &HashSet<NaiveDate>,
) -> Element<'a, Message> {
    let weeks = range::month_weeks(first, app.model.week_start);
    let title = button::text(month_name(first.month())).on_press(Message::OpenMonth(first));
    let mut col = column::with_capacity(8)
        .width(Length::Fixed(MONTH_W))
        .push(title)
        .push(weekday_initials(weeks[0], CELL));
    for week in weeks {
        let mut r = row::with_capacity(7).height(Length::Fixed(CELL + DOT + 2.0));
        for d in week {
            r = r.push(if d.month() == first.month() {
                day(app, d, busy.contains(&d))
            } else {
                widget::space::horizontal().width(CELL).into()
            });
        }
        col = col.push(r);
    }
    col.into()
}

fn day<'a>(app: &'a App, d: NaiveDate, busy: bool) -> Element<'a, Message> {
    let cursor = d == app.model.anchor;
    let number: Element<'a, Message> =
        style::day_number(d.day(), d == app.model.today, false, CELL);
    let mark = container(widget::space::horizontal().width(DOT))
        .height(Length::Fixed(DOT))
        .class(theme::Container::custom(move |t| Style {
            background: busy.then(|| Background::Color(t.cosmic().accent.base.into())),
            border: Border {
                radius: (DOT / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }));
    let cell = container(
        column::with_capacity(2)
            .align_x(Alignment::Center)
            .push(number)
            .push(mark),
    )
    .width(Length::Fixed(CELL))
    .class(theme::Container::custom(move |t| Style {
        border: Border {
            radius: style::radius(t).into(),
            width: if cursor { 2.0 } else { 0.0 },
            color: t.cosmic().accent.base.into(),
        },
        ..Default::default()
    }));
    mouse_area(cell).on_press(Message::OpenDay(d)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_months_fall_into_as_many_columns_as_fit() {
        assert_eq!(columns_for(360.0, false, 16.0), 1);
        assert_eq!(columns_for(500.0, false, 16.0), 2);
        assert_eq!(columns_for(1200.0, true, 16.0), 4);
        assert_eq!(columns_for(3000.0, true, 16.0), 4);
        assert_eq!(columns_for(100.0, true, 16.0), 1);
    }
}
