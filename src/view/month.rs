//! Month: weeks as rows, bars across days, one line for each timed event.

use std::collections::HashSet;

use calendar_core::format::time_label;
use calendar_core::model::MonthWeek;
use calendar_core::pack::Bar;
use calendar_core::rows::{self, Kind};
use chrono::{Datelike, NaiveDate};
use cosmic::iced::widget::container::Style;
use cosmic::iced::widget::{responsive, stack};
use cosmic::iced::{Alignment, Border, Length};
use cosmic::widget::{self, column, container, mouse_area, row, text};
use cosmic::{Element, theme};

use super::grid::{BAR_H, CHIP_INSET, bar_lines};
use super::popover;
use super::style::{self, entry_color, hline, one_line, vline, weekday_short};
use super::tasks::{self, TaskRow};
use crate::app::{App, DropAt, Message};
use crate::fl;

const DATE_ROW_H: f32 = 30.0;
const WEEKDAY_ROW_H: f32 = 28.0;
/// Bars and lines take rows of this height, so they line up.
const ROW_H: f32 = BAR_H;
const DOT: f32 = 8.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let weeks = app.model.month();
    let mut names = row::with_capacity(7);
    for d in weeks[0].days {
        names = names.push(
            container(text::caption(weekday_short(d.weekday())))
                .width(Length::Fill)
                .center_x(Length::Fill),
        );
    }
    // The weeks are laid out for the height they really get, so nothing is cut off.
    let grid = responsive(move |size| {
        let week_h = (size.height / weeks.len() as f32 - 1.0).floor();
        app.month_week_h.set(week_h + 1.0);
        let fitting = rows_in(week_h);
        let mut col = column::with_capacity(weeks.len() * 2);
        for w in &weeks {
            col = col.push(hline()).push(week(app, w, week_h, fitting));
        }
        col.into()
    });
    column::with_capacity(2)
        .push(
            container(names)
                .height(Length::Fixed(WEEKDAY_ROW_H))
                .align_y(Alignment::Center),
        )
        .push(grid)
        .into()
}

/// One line of a day cell.
enum Line<'a> {
    Event(usize),
    Task(TaskRow<'a>),
}

/// The rows a week of this height has under its dates.
fn rows_in(week_h: f32) -> usize {
    ((week_h - DATE_ROW_H) / ROW_H).floor().max(0.0) as usize
}

/// Each day's lines: events by time, then open tasks, then finished ones.
fn listed<'a>(app: &'a App, w: &MonthWeek) -> Vec<Vec<Line<'a>>> {
    let m = &app.model;
    w.days
        .iter()
        .zip(&w.timed)
        .map(|(day, timed)| {
            let tasks = tasks::rows(app, *day).into_iter().map(|t| {
                let (kind, time) = match &t {
                    TaskRow::Task(item) if item.task.done => (Kind::DoneTask, item.time),
                    TaskRow::Task(item) => (Kind::OpenTask, item.time),
                    TaskRow::Overdue(_) => (Kind::OpenTask, None),
                };
                (kind, time, Line::Task(t))
            });
            let events = timed.iter().map(|idx| {
                let time = m.entries()[*idx].start.time();
                (Kind::Event, Some(time), Line::Event(*idx))
            });
            rows::month_order(events.chain(tasks).collect())
        })
        .collect()
}

/// The events, by their place in the model's entries, that the weeks have no room for, as last laid out.
pub fn hidden(app: &App) -> HashSet<usize> {
    let fitting = rows_in(app.month_week_h.get() - 1.0);
    let weeks = app.model.month().into_iter().map(|w| {
        let lines = listed(app, &w).into_iter().map(|day| {
            day.into_iter()
                .map(|line| match line {
                    Line::Event(idx) => Some(idx),
                    Line::Task(_) => None,
                })
                .collect()
        });
        let lines = lines.collect();
        (w.bars, lines)
    });
    rows::hidden(weeks, fitting)
}

fn week<'a>(app: &'a App, w: &MonthWeek, week_h: f32, fitting: usize) -> Element<'a, Message> {
    let m = &app.model;
    let listed = listed(app, w);
    let counts: Vec<usize> = listed.iter().map(Vec::len).collect();
    let fit = rows::fit(&w.bars, &counts, fitting);
    let anchor_month = m.anchor.month();
    let mut cells = row::with_capacity(7);
    let tint = app.drag_days();
    for ((day, lines), shown) in w.days.iter().zip(listed).zip(&fit.days) {
        let d = *day;
        let number = day_cursor(
            style::day_number(
                day.day(),
                *day == m.today,
                day.month() != anchor_month,
                24.0,
            ),
            d == m.anchor,
        );
        // The number opens the day; the rest of the cell takes a new event.
        let number = mouse_area(number).on_press(Message::OpenDay(d));
        let mut head = row::with_capacity(3).align_y(Alignment::Center);
        // A week too low for any row counts beside the day's number.
        if shown.more > 0 && shown.more_row.is_none() {
            head = head.push(more(d, shown.more));
        }
        head = head.push(widget::space::horizontal()).push(number);
        let mut cell = column::with_capacity(fitting + 1).push(
            container(head)
                .height(Length::Fixed(DATE_ROW_H))
                .padding([4.0, 6.0, 0.0, 0.0])
                .width(Length::Fill),
        );
        let mut lines = lines.into_iter().zip(shown.lines.iter()).peekable();
        for r in 0..fitting {
            let content: Element<'a, Message> = if let Some((line, _)) =
                lines.next_if(|(_, at)| **at == r)
            {
                match line {
                    Line::Event(idx) => timed_line(app, idx),
                    Line::Task(TaskRow::Overdue(count)) => tasks::overdue_line(d, count),
                    Line::Task(TaskRow::Task(item)) => container(tasks::line(app, &item, d, false))
                        .padding([0.0, 2.0])
                        .into(),
                }
            } else if shown.more_row == Some(r) {
                more(d, shown.more)
            } else {
                widget::space::horizontal().into()
            };
            cell = cell.push(container(content).height(Length::Fixed(ROW_H)));
        }
        let lit = tint.is_some_and(|(a, b)| a <= *day && *day <= b);
        let cell = style::drop_tint(
            row::with_capacity(2)
                .push(vline())
                .push(cell.width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .into(),
            lit,
        );
        // Events, tasks and counts inside take their own presses first.
        let cell = mouse_area(cell).on_press(Message::NewOnDay(d));
        cells = cells.push(style::takes_text(app, cell, DropAt::Day(d)));
    }
    let visible: Vec<Bar> = w
        .bars
        .iter()
        .zip(&fit.bars)
        .filter(|(_, shown)| **shown)
        .map(|(b, _)| *b)
        .collect();
    let bar_rows = visible.iter().map(|b| b.row + 1).max().unwrap_or(0);
    let bars = container(bar_lines(app, &visible, bar_rows, 7))
        .padding([DATE_ROW_H, 0.0, 0.0, 0.0])
        .width(Length::Fill);
    stack([cells.height(Length::Fill).into(), bars.into()])
        .width(Length::Fill)
        .height(Length::Fixed(week_h))
        .into()
}

/// The ring of the day the arrow keys are on, as in Year.
fn day_cursor<'a>(number: Element<'a, Message>, here: bool) -> Element<'a, Message> {
    container(number)
        .class(theme::Container::custom(move |t| Style {
            border: Border {
                radius: 12.0.into(),
                width: if here { 2.0 } else { 0.0 },
                color: t.cosmic().accent.base.into(),
            },
            ..Default::default()
        }))
        .into()
}

/// "3 more", which opens the day.
fn more<'a>(day: NaiveDate, count: usize) -> Element<'a, Message> {
    mouse_area(
        container(one_line(text::caption(fl!("more", count = count))))
            .padding([0.0, 6.0])
            .height(Length::Fixed(BAR_H))
            .align_y(Alignment::Center),
    )
    .on_press(Message::OpenDay(day))
    .into()
}

fn timed_line<'a>(app: &'a App, idx: usize) -> Element<'a, Message> {
    let e = &app.model.entries()[idx];
    let past = app.model.is_past(e);
    let color = entry_color(app, e);
    // An invitation without an answer has a ring for its dot.
    let ring = app.model.unanswered(e);
    let dot = container(widget::space::horizontal().width(DOT))
        .height(Length::Fixed(DOT))
        .class(theme::Container::custom(move |t| Style {
            background: (!ring).then(|| {
                cosmic::iced::Background::Color(
                    color.unwrap_or_else(|| t.cosmic().accent.base.into()),
                )
            }),
            border: Border {
                radius: (DOT / 2.0).into(),
                width: if ring { 1.0 } else { 0.0 },
                color: color.unwrap_or_else(|| t.cosmic().accent.base.into()),
            },
            ..Default::default()
        }));
    let title = one_line(text::caption(popover::title_of(e))).width(Length::Fill);
    let when = text::caption(time_label(e.start.time(), app.clock24));
    let mut line = row::with_capacity(3)
        .spacing(4.0)
        .align_y(Alignment::Center)
        .push(dot)
        .push(title);
    // A narrow cell has room for the title alone.
    if !app.narrow() {
        line = line.push(when);
    }
    let selected = app.ringed(&e.key);
    let c = container(line)
        .padding([0.0, 4.0])
        .height(Length::Fixed(BAR_H - 2.0 * CHIP_INSET))
        .width(Length::Fill)
        .class(theme::Container::custom(move |t| Style {
            text_color: Some(if past {
                let mut c: cosmic::iced::Color = t.cosmic().on_bg_color().into();
                c.a = 0.6;
                c
            } else {
                t.cosmic().on_bg_color().into()
            }),
            border: Border {
                radius: style::radius(t).into(),
                width: if selected { 2.0 } else { 0.0 },
                color: t.cosmic().accent.base.into(),
            },
            ..Default::default()
        }));
    let c = container(c).padding([CHIP_INSET, 0.0]);
    container(popover::clickable(app, e, c.into()))
        .padding([0.0, 2.0])
        .into()
}
