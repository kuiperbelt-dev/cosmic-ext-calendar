//! A task on the views: the thin row with its check circle, and the details card.

use calendar_core::ViewKind;
use calendar_core::format::time_label;
use std::time::Instant;

use calendar_core::tasks::{Item, TaskKey, fold_carried, is_google};
use chrono::{Datelike, NaiveDate};
use cosmic::iced::widget::container::Style;
use cosmic::iced::widget::{rich_text, span};
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{self, button, column, container, icon, row, text};
use cosmic::{Element, theme};
use cosmic_ext_parts::motion::{self, CheckLook, Done};
use reminders_core::{Due, Task, is_entry};

use super::options::before_words;
use super::style::{self, month_name, one_line, parse_hex, weekday_long};
use crate::app::{App, Message, TaskMsg};
use crate::fl;

/// The height of a task's row.
pub const TASK_H: f32 = super::grid::BAR_H;
const CIRCLE: f32 = 12.0;
const CARD_W: f32 = 320.0;

fn color_of(app: &App, source: &str) -> Option<Color> {
    app.model
        .source(source)
        .and_then(|s| s.color.as_deref())
        .and_then(parse_hex)
}

/// The check last made here: the task and when. Its circle draws the mark.
pub type Checked = Option<(TaskKey, Instant)>;

/// How the circle of `key` stands: a check just made draws itself, any other is at rest.
pub fn done_look(checked: &Checked, key: &TaskKey, done: bool) -> Option<Done> {
    done.then(|| match checked {
        Some((k, since)) if k == key => Done::Now(*since),
        _ => Done::Long,
    })
}

/// The check circle in the list's color: an outline while open, filled with a mark when done.
/// `press` is absent for a list that cannot be changed.
pub fn circle<'a, M: Clone + 'static>(
    color: Option<Color>,
    done: Option<Done>,
    press: Option<M>,
) -> Element<'a, M> {
    let t = theme::active();
    let base = color.unwrap_or_else(|| t.cosmic().accent.base.into());
    let look = CheckLook {
        ring: base,
        fill: base,
        mark: style::on_color(&t, base),
        ring_width: 2.0,
    };
    button::custom(motion::check(CIRCLE, look, done))
        .padding((TASK_H - CIRCLE) / 2.0)
        .class(theme::Button::Icon)
        .on_press_maybe(press)
        .into()
}

fn toggle_press(app: &App, key: &TaskKey) -> Option<Message> {
    app.model
        .tasks
        .caps(&key.source)
        .is_some_and(|c| c.writable)
        .then(|| Message::Task(TaskMsg::Toggle(key.clone())))
}

/// How much of its color a date drawn ahead keeps.
const AHEAD: f32 = 0.5;

/// The title: struck through when done, in the warning color when overdue, faded when drawn ahead.
fn title<'a>(task: &Task, overdue: bool, later: bool) -> Element<'a, Message> {
    let name = if task.title.trim().is_empty() {
        fl!("untitled")
    } else {
        task.title.clone()
    };
    let size = 12.0;
    if task.done {
        let words: [cosmic::iced::widget::text::Span<'a, ()>; 1] = [span(name).strikethrough(true)];
        return rich_text(words)
            .size(size)
            .wrapping(cosmic::iced::core::text::Wrapping::None)
            .into();
    }
    let t = one_line(text::caption(name));
    if later {
        t.class(theme::Text::Custom(|t| {
            let mut c: Color = t.cosmic().on_bg_color().into();
            c.a = AHEAD;
            cosmic::iced::widget::text::Style {
                color: Some(c),
                ..Default::default()
            }
        }))
        .into()
    } else if overdue {
        t.class(warning()).into()
    } else {
        t.into()
    }
}

/// One row of a day's tasks.
pub enum TaskRow<'a> {
    /// So many open tasks from earlier days.
    Overdue(usize),
    Task(Item<'a>),
}

/// The mark of a task listed for its deadline, in the color of its title.
fn flag<'a>(overdue: bool) -> Element<'a, Message> {
    let picture = include_bytes!("../../res/deadline-symbolic.svg");
    let handle = icon::from_svg_bytes(picture.as_slice()).symbolic(true);
    let color = theme::Svg::custom(move |t| {
        let c = t.cosmic();
        let ink = if overdue {
            c.destructive_text_color()
        } else {
            c.on_bg_color()
        };
        cosmic::iced::widget::svg::Style {
            color: Some(ink.into()),
        }
    });
    widget::icon(handle).size(12).class(color).into()
}

/// The task rows of `day`. Day view lists every task; the others give one row to several overdue ones, so
/// that they do not push the day's events out.
pub fn rows(app: &App, day: NaiveDate) -> Vec<TaskRow<'_>> {
    let mut items = app.model.tasks_on(day);
    let folded = if app.model.view == ViewKind::Day {
        0
    } else {
        let open = app.task_selected.as_ref().filter(|(_, d)| *d == day);
        fold_carried(&mut items, open.map(|(key, _)| key))
    };
    (folded > 0)
        .then_some(TaskRow::Overdue(folded))
        .into_iter()
        .chain(items.into_iter().map(TaskRow::Task))
        .collect()
}

/// "3 overdue tasks", which opens the day.
pub fn overdue_line<'a>(day: NaiveDate, count: usize) -> Element<'a, Message> {
    let words = one_line(text::caption(fl!("tasks-overdue", count = count))).class(warning());
    button::custom(words)
        .padding([0.0, 6.0])
        .height(Length::Fixed(TASK_H))
        .width(Length::Fill)
        .class(plain())
        .on_press(Message::OpenDay(day))
        .into()
}

/// A button that looks like its content. The toolkit's own transparent style makes the text transparent too.
fn plain() -> theme::Button {
    let style = |_: &cosmic::Theme| button::Style::new();
    theme::Button::Custom {
        active: Box::new(move |_, t| style(t)),
        disabled: Box::new(style),
        hovered: Box::new(move |_, t| style(t)),
        pressed: Box::new(move |_, t| style(t)),
    }
}

fn warning() -> theme::Text {
    theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
        color: Some(t.cosmic().destructive_text_color().into()),
        ..Default::default()
    })
}

/// One task of `day` as a thin row. `backed` gives it an opaque ground, over the hour grid.
pub fn line<'a>(
    app: &'a App,
    item: &Item<'a>,
    day: NaiveDate,
    backed: bool,
) -> Element<'a, Message> {
    let task = item.task;
    let at = (item.key.clone(), day);
    let selected = app.task_selected.as_ref() == Some(&at);
    let focused = app.task_focus.as_ref() == Some(&at);
    let mut name = row::with_capacity(3)
        .spacing(4.0)
        .align_y(Alignment::Center)
        .push_maybe(item.deadline.then(|| flag(item.overdue)))
        .push(
            container(title(task, item.overdue, item.later))
                .width(Length::Fill)
                .clip(true),
        );
    // A week's columns have room for the title alone; the row's place tells the time.
    if let Some(t) = item.time
        && app.model.view == ViewKind::Day
    {
        name = name.push(text::caption(time_label(t, app.clock24)));
    }
    let open = button::custom(name)
        .padding([0.0, 2.0])
        .width(Length::Fill)
        .class(plain())
        .on_press(Message::Task(TaskMsg::Select(
            (!selected).then_some(at.clone()),
        )));
    let done = task.done;
    // A date a repeat comes to is drawn ahead: faded, with a circle that does nothing.
    let faded = |c: Color| Color {
        a: c.a * AHEAD,
        ..c
    };
    let content = row::with_capacity(2)
        .align_y(Alignment::Center)
        .push(circle(
            color_of(app, &item.key.source).map(|c| if item.later { faded(c) } else { c }),
            done_look(&app.task_checked, &item.key, done),
            toggle_press(app, &item.key).filter(|_| !item.later),
        ))
        .push(open);
    let block: Element<'a, Message> = container(content)
        .width(Length::Fill)
        .height(Length::Fixed(TASK_H))
        .align_y(Alignment::Center)
        .clip(true)
        .class(theme::Container::custom(move |t| {
            let c = t.cosmic();
            let mut ink: Color = c.on_bg_color().into();
            if done {
                ink.a = 0.55;
            }
            Style {
                background: backed.then(|| Background::Color(c.bg_component_color().into())),
                text_color: Some(ink),
                border: Border {
                    radius: style::radius(t).into(),
                    width: if selected || focused { 2.0 } else { 0.0 },
                    color: c.accent.base.into(),
                },
                ..Default::default()
            }
        }))
        .into();
    let menu_open = app.task_menu.as_ref() == Some(&at);
    let block: Element<'a, Message> = if app.can_delete(&item.key) {
        widget::mouse_area(block)
            .on_right_press(Message::Task(TaskMsg::Menu(Some(at))))
            .into()
    } else {
        block
    };
    if menu_open {
        anchored::anchored(block)
            .popup(menu(&item.key))
            .modal(true)
            .on_close(Message::Task(TaskMsg::Menu(None)))
            .into()
    } else if selected {
        anchored::anchored(block)
            .popup(card(app, item))
            .modal(true)
            .on_close(Message::Task(TaskMsg::Select(None)))
            .into()
    } else {
        block
    }
}

/// The right-click menu of a task.
fn menu<'a>(key: &TaskKey) -> Element<'a, Message> {
    let sp = theme::spacing();
    let delete = button::custom(text::body(fl!("delete")).width(Length::Fill))
        .padding([sp.space_xxs, sp.space_s])
        .width(Length::Fill)
        .class(theme::Button::MenuItem)
        .on_press(Message::Task(TaskMsg::Delete(key.clone())));
    container(delete)
        .padding(sp.space_xxxs)
        .width(Length::Fixed(160.0))
        .class(theme::Container::custom(card_style))
        .into()
}

fn day_text(d: NaiveDate) -> String {
    fl!(
        "all-day-date",
        weekday = weekday_long(d.weekday()),
        month = month_name(d.month()),
        day = d.day()
    )
}

fn due_text(app: &App, due: Due) -> String {
    let day = day_text(due.date());
    match due.time() {
        Some(t) => fl!("date-time", date = day, time = time_label(t, app.clock24)),
        None => day,
    }
}

/// "Repeat" and its dropdown. A rule set elsewhere that no plain row says has a row of its own.
fn repeat_row<'a>(app: &App, key: &TaskKey, task: &Task) -> Element<'a, Message> {
    let (day, zone) = (
        task.due.map_or(app.model.now.date(), |d| d.date()),
        app.model.zone,
    );
    let mut names = super::repeat::plain_names(day);
    let row = crate::task_ops::repeat_row_of(task.repeat.as_ref(), day, zone);
    let at = row.unwrap_or_else(|| {
        let rule = task.repeat.as_ref().map(|r| r.rrule()).unwrap_or_default();
        names.push(super::repeat::say(rule, day, zone));
        names.len() - 1
    });
    let key = key.clone();
    row::with_capacity(2)
        .spacing(theme::spacing().space_xs)
        .align_y(Alignment::Center)
        .push(text::body(fl!("editor-repeat")).width(Length::Fill))
        .push(widget::dropdown(names, Some(at), move |i| {
            Message::Task(TaskMsg::Repeat(key.clone(), i))
        }))
        .into()
}

fn card<'a>(app: &'a App, item: &Item<'a>) -> Element<'a, Message> {
    let sp = theme::spacing();
    let task = item.task;
    let key = &item.key;
    let color = color_of(app, &key.source);
    let source = app.model.source(&key.source);
    let list = source.map(|s| s.name.clone()).unwrap_or_default();
    let account = source.map(|s| s.account.clone()).filter(|a| !a.is_empty());
    let head = row::with_capacity(2)
        .spacing(sp.space_xxs)
        .align_y(Alignment::Center)
        .push(circle(
            color,
            done_look(&app.task_checked, key, task.done),
            toggle_press(app, key).filter(|_| !item.later),
        ))
        .push(text::title4(task.title.clone()).width(Length::Fill));
    let mut col = column::with_capacity(8)
        .spacing(sp.space_xxs)
        .push(head)
        .push(text::caption(match account {
            Some(a) => format!("{list} · {a}"),
            None => list,
        }));
    if let Some(due) = task.due {
        let text_of = fl!("task-due", when = due_text(app, due));
        let overdue = !task.done && !item.later && due.is_overdue(app.model.now);
        col = col.push(text::body(if overdue {
            fl!("task-overdue", due = text_of)
        } else {
            text_of
        }));
    }
    if let Some(last) = app.model.tasks.deadline(key) {
        let text_of = fl!("task-deadline", when = day_text(last));
        col = col.push(text::body(if !task.done && last < app.model.today {
            fl!("task-overdue", due = text_of)
        } else {
            text_of
        }));
    }
    if let Some(minutes) = task.notify.filter(|_| !task.done) {
        col = col.push(text::body(match minutes {
            0 => fl!("task-alert-at-due"),
            m => {
                let before = before_words(chrono::Duration::minutes(m.into()), false, app.clock24);
                fl!("task-alert", before = before)
            }
        }));
    }
    if app
        .model
        .tasks
        .caps(&key.source)
        .is_some_and(|c| c.writable)
    {
        col = col.push(repeat_row(app, key, task));
    } else if task.repeat.is_some() {
        col = col.push(text::caption(fl!("repeats")));
    }
    for sub in app.model.tasks.subtasks(key) {
        let sub_key = TaskKey {
            source: key.source.clone(),
            uid: sub.uid.clone(),
        };
        col = col.push(
            row::with_capacity(2)
                .spacing(sp.space_xxs)
                .align_y(Alignment::Center)
                .push(circle(
                    color,
                    done_look(&app.task_checked, &sub_key, sub.done),
                    toggle_press(app, &sub_key),
                ))
                .push(text::body(sub.title.clone()).width(Length::Fill)),
        );
    }
    if !task.notes.trim().is_empty() {
        col = col
            .push(style::hline())
            .push(text::body(task.notes.trim().to_string()));
    }
    let google = source.is_some_and(|s| is_google(&s.uid, &s.backend)) && !is_entry(&key.uid);
    let body = column::with_capacity(3)
        .spacing(sp.space_xs)
        .push(widget::scrollable(col))
        .push_maybe(google.then(|| {
            button::standard(fl!("open-in-google"))
                .on_press(Message::Task(TaskMsg::OpenGoogle(key.clone())))
        }))
        .push(
            button::standard(fl!("open-in-reminders"))
                .on_press(Message::Task(TaskMsg::OpenReminders)),
        )
        .push_maybe(app.can_delete(key).then(|| {
            button::standard(fl!("delete"))
                .leading_icon(cosmic::widget::icon::from_name("edit-delete-symbolic").size(16))
                .on_press(Message::Task(TaskMsg::Delete(key.clone())))
        }));
    container(body)
        .padding(sp.space_s)
        .width(Length::Fixed(CARD_W))
        .max_height(440.0)
        .class(theme::Container::custom(card_style))
        .into()
}

pub(super) fn card_style(t: &cosmic::Theme) -> Style {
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
}
