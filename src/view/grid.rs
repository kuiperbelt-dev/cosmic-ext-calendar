//! Week and Day: a header of days, the all-day row, and the hour grid.

use calendar_core::format::{hour_label, range_label, time_label};
use calendar_core::model::{GridLayout, Slot};
use calendar_core::pack::Bar;
use calendar_core::rows;
use calendar_core::tasks::{Item, place};
use calendar_core::zones;
use chrono::{Datelike, NaiveDate, Timelike};
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::widget::container::Style;
use cosmic::iced::widget::{responsive, stack};
use cosmic::iced::{Alignment, Background, Border, Length};
use cosmic::widget::{self, column, container, icon, mouse_area, row, text};
use cosmic::{Element, theme};

use super::popover;
use super::style::{self, Weight, chip, entry_color, hline, one_line, vline, weekday_short};
use super::tasks::{self, TASK_H, TaskRow};
use crate::app::DropAt;
use crate::app::{App, Message, QUARTER_H};
use crate::editing::DragKind;
use crate::fl;

/// Height of one hour in the grid, in logical pixels.
pub const HOUR_H: f32 = 56.0;
const GUTTER_W: f32 = 64.0;
/// Height the header, top bar, day header and all-day row take above the hour rows.
pub const CHROME_ABOVE_HOURS: f32 = 48.0 + 56.0 + 64.0;
/// A row of the all-day area and of a month week. What is clicked in it fills it; what is drawn stands
/// [`CHIP_INSET`] inside, so that rows are apart to the eye.
pub const BAR_H: f32 = 24.0;
pub const CHIP_INSET: f32 = 1.0;
const MIN_CHIP_H: f32 = 24.0;
/// Events with at least this much height get a second line for the time.
const TWO_LINE_H: f32 = 40.0;
/// A block narrower than this inside, in pixels, has no room for a title and marks beside each other.
const NARROW_BLOCK_W: f32 = 76.0;
const TEXT_LINE_H: f32 = 17.0;
const NOW_DOT: f32 = 10.0;
/// The strip at the bottom of an event that resizes it.
const EDGE_H: f32 = 6.0;

/// The width of the hour labels: one column, or two with a second time zone.
pub fn gutter_w(app: &App) -> f32 {
    if app.second_zone().is_some() {
        GUTTER_W * 2.0
    } else {
        GUTTER_W
    }
}

/// The day the second zone's hours and names are read for: today when it is on show.
fn zone_day(app: &App, days: &[NaiveDate]) -> NaiveDate {
    let today = app.model.today;
    if days.contains(&today) {
        today
    } else {
        days.first().copied().unwrap_or(today)
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let layout = app.model.grid();
    column::with_capacity(3)
        .push(day_header(app, &layout))
        .push(all_day(app, &layout))
        .push(hline())
        .push(cosmic_ext_parts::transfer::clip(
            widget::scrollable(hours(app, &layout))
                .id(app.scroll_id.clone())
                .on_scroll(|v| Message::Scrolled(v.absolute_offset().y, v.bounds().height))
                .height(Length::Fill),
        ))
        .into()
}

fn day_header<'a>(app: &'a App, layout: &GridLayout) -> Element<'a, Message> {
    let sp = theme::spacing();
    let corner: Element<'a, Message> = match app.second_zone() {
        Some(other) => {
            let day = zone_day(app, &layout.days);
            let name = |z| {
                container(text::caption_heading(zones::short_name(day, z)))
                    .width(GUTTER_W)
                    .padding([0.0, 8.0, 0.0, 0.0])
                    .align_x(Alignment::End)
            };
            row::with_capacity(2)
                .push(name(app.model.zone))
                .push(name(other))
                .into()
        }
        None => widget::space::horizontal().width(GUTTER_W).into(),
    };
    let mut r =
        row::with_capacity(8)
            .push(corner)
            .padding([0.0, 0.0, f32::from(sp.space_xxs), 0.0]);
    let single = layout.days.len() == 1;
    let head = rows::day_head(app.column_width(layout.days.len()));
    for d in &layout.days {
        let d: NaiveDate = *d;
        let today = d == app.model.today;
        let name: Element<'a, Message> = if head.initial {
            one_line(text::body(style::weekday_initial(d.weekday()))).into()
        } else {
            text::body(weekday_short(d.weekday())).into()
        };
        let label = row::with_capacity(2)
            .spacing(if head.initial { 2 } else { sp.space_xxs })
            .align_y(Alignment::Center)
            .push(name)
            .push(style::day_number(d.day(), today, false, head.circle));
        let cell = container(label).width(Length::Fill).center_x(Length::Fill);
        r = r.push(if single {
            Element::from(cell)
        } else {
            mouse_area(cell).on_press(Message::OpenDay(d)).into()
        });
    }
    r.into()
}

/// The all-day row: its label, and bars across the day columns.
fn all_day<'a>(app: &'a App, layout: &GridLayout) -> Element<'a, Message> {
    let untimed: Vec<Vec<TaskRow<'a>>> = layout
        .days
        .iter()
        .map(|d| {
            let mut rows = tasks::rows(app, *d);
            rows.retain(|r| !matches!(r, TaskRow::Task(i) if i.time.is_some()));
            rows
        })
        .collect();
    // Day view has the room to list them all.
    let most = if layout.days.len() == 1 { 12 } else { 4 };
    let counts: Vec<usize> = untimed.iter().map(Vec::len).collect();
    // A day under no bar has their rows for its tasks too.
    let fit = rows::fit(&layout.bars, &counts, layout.bar_rows + most + 1);
    let used = fit
        .days
        .iter()
        .flat_map(|d| d.lines.iter().copied().chain(d.more_row))
        .map(|r| r + 1)
        .chain([layout.bar_rows, 1])
        .max()
        .unwrap_or(1);
    let height = used as f32 * BAR_H + 2.0 * CHIP_INSET;
    let label = container(text::caption(fl!("all-day")))
        .width(gutter_w(app))
        .padding([4.0, 8.0, 0.0, 0.0])
        .align_x(Alignment::End);
    let cols = layout.days.len();
    let mut lines = row::with_capacity(cols);
    let tint = app.drag_days();
    for day in &layout.days {
        let cell = row::with_capacity(1).push(vline()).width(Length::Fill);
        let lit = tint.is_some_and(|(a, b)| a <= *day && *day <= b);
        let cell =
            mouse_area(style::drop_tint(cell.into(), lit)).on_press(Message::AllDayPress(*day));
        lines = lines.push(style::takes_text(app, cell, DropAt::AllDay(*day)));
    }
    let bars = bar_lines(app, &layout.bars, layout.bar_rows, cols);
    let mut layers: Vec<Element<'a, Message>> = vec![
        lines.height(Length::Fixed(height)).into(),
        container(bars)
            .padding([CHIP_INSET, 0.0, 0.0, 0.0])
            .width(Length::Fill)
            .into(),
    ];
    if counts.iter().any(|c| *c > 0) {
        layers.push(task_columns(app, &layout.days, untimed, &fit.days, used));
    }
    let area = stack(layers)
        .width(Length::Fill)
        .height(Length::Fixed(height));
    row::with_capacity(2).push(label).push(area).into()
}

/// The untimed tasks of each day, in the rows its bars leave free; a count that opens the day stands
/// for those that do not fit.
fn task_columns<'a>(
    app: &'a App,
    days: &[NaiveDate],
    untimed: Vec<Vec<TaskRow<'a>>>,
    fit: &[rows::Day],
    used: usize,
) -> Element<'a, Message> {
    let mut cols = row::with_capacity(days.len());
    for ((day, items), shown) in days.iter().zip(untimed).zip(fit) {
        let mut col = column::with_capacity(used);
        let mut items = items.iter().zip(shown.lines.iter()).peekable();
        for r in 0..used {
            col = col.push(
                if let Some((item, _)) = items.next_if(|(_, at)| **at == r) {
                    match item {
                        TaskRow::Overdue(count) => tasks::overdue_line(*day, *count),
                        TaskRow::Task(item) => tasks::line(app, item, *day, false),
                    }
                } else if shown.more_row == Some(r) {
                    mouse_area(
                        container(text::caption(fl!("more", count = shown.more)))
                            .padding([0.0, 6.0])
                            .height(TASK_H),
                    )
                    .on_press(Message::OpenDay(*day))
                    .into()
                } else {
                    Element::from(widget::space::vertical().height(BAR_H))
                },
            );
        }
        cols = cols.push(container(col).width(Length::Fill).padding([0.0, 1.0]));
    }
    container(cols)
        .padding([CHIP_INSET, 0.0, 0.0, 0.0])
        .width(Length::Fill)
        .into()
}

/// Rows of bars across `cols` equal columns. Each bar is placed by weighting spacers and the bar by
/// the columns they cover.
pub fn bar_lines<'a>(app: &'a App, bars: &[Bar], rows: usize, cols: usize) -> Element<'a, Message> {
    let mut out = column::with_capacity(rows.max(1));
    for r in 0..rows {
        let mut in_row: Vec<&Bar> = bars.iter().filter(|b| b.row == r).collect();
        in_row.sort_by_key(|b| b.col);
        let mut line = row::with_capacity(in_row.len() * 2 + 1).height(Length::Fixed(BAR_H));
        let mut at = 0;
        for b in in_row {
            if b.col > at {
                line = line.push(
                    widget::space::horizontal().width(Length::FillPortion((b.col - at) as u16)),
                );
            }
            line = line.push(bar(app, b).width(Length::FillPortion(b.span as u16)));
            at = b.col + b.span;
        }
        if at < cols {
            line = line
                .push(widget::space::horizontal().width(Length::FillPortion((cols - at) as u16)));
        }
        out = out.push(line);
    }
    out.into()
}

/// One bar of the all-day row or a month week, as a container the caller sizes.
fn bar<'a>(app: &'a App, b: &Bar) -> widget::Container<'a, Message, cosmic::Theme> {
    let e = &app.model.entries()[b.id];
    let weight = if app.model.is_past(e) {
        Weight::Past
    } else if app.model.unanswered(e) {
        Weight::Unanswered
    } else {
        Weight::Strong
    };
    let mut r = row::with_capacity(3)
        .spacing(4.0)
        .align_y(Alignment::Center)
        .push(one_line(text::caption_heading(popover::title_of(e))).width(Length::Fill));
    if e.event.repeats {
        r = r.push(icon::from_name("media-playlist-repeat-symbolic").size(12));
    }
    let selected = app.ringed(&e.key);
    let c = chip(
        r.into(),
        entry_color(app, e),
        weight,
        selected,
        Length::Fixed(BAR_H - 2.0 * CHIP_INSET),
    );
    let c = container(c).padding([CHIP_INSET, 0.0]);
    container(popover::clickable(app, e, c.into())).padding([0.0, 1.0])
}

fn hours<'a>(app: &'a App, layout: &GridLayout) -> Element<'a, Message> {
    let mut gutter = row::with_capacity(2).push(hour_column(|h| hour_label(h, app.clock24)));
    if let Some(other) = app.second_zone() {
        let day = zone_day(app, &layout.days);
        let local = app.model.zone;
        gutter = gutter.push(hour_column(|h| {
            time_label(zones::hour_in(day, h, local, other), app.clock24)
        }));
    }
    let mut cols = row::with_capacity(layout.days.len());
    for (i, day) in layout.days.iter().enumerate() {
        cols = cols.push(day_column(app, *day, &layout.columns[i]));
    }
    row::with_capacity(2).push(gutter).push(cols).into()
}

/// One column of labels, a row for each hour after midnight.
fn hour_column<'a>(label: impl Fn(u32) -> String) -> Element<'a, Message> {
    let mut col = column::with_capacity(24).width(Length::Fixed(GUTTER_W));
    for h in 0..24u32 {
        let text_of = if h == 0 { String::new() } else { label(h) };
        col = col.push(
            container(text::caption(text_of))
                .width(Length::Fill)
                .height(Length::Fixed(HOUR_H))
                .padding([0.0, 8.0, 0.0, 0.0])
                .align_x(Alignment::End),
        );
    }
    col.into()
}

fn day_column<'a>(app: &'a App, day: NaiveDate, slots: &[Slot]) -> Element<'a, Message> {
    let mut lines = column::with_capacity(24);
    for _ in 0..24 {
        lines = lines
            .push(hline())
            .push(widget::space::vertical().height(HOUR_H - 1.0));
    }
    let mut layers: Vec<Element<'a, Message>> = vec![
        row::with_capacity(2)
            .push(vline())
            .push(lines.width(Length::Fill))
            .into(),
        press_layer(app, day),
    ];
    // While an event is resized its preview stands in for it, so two sets of times never overlap.
    let resized = app
        .drag
        .as_ref()
        .filter(|d| d.active && d.kind == DragKind::Resize)
        .map(|d| &d.key);
    for s in slots {
        let e = &app.model.entries()[s.entry];
        if resized == Some(&e.key) && e.start.date() == day {
            continue;
        }
        layers.push(slot_layer(app, day, s));
    }
    if let Some((d, from, to)) = app.creating_span()
        && d == day
        && app.creating.as_ref().is_some_and(|c| c.active)
    {
        let at = |q: u32| {
            day.and_hms_opt(q % 96 / 4, q % 4 * 15, 0)
                .expect("a quarter")
        };
        let end = if to >= 96 {
            day.and_hms_opt(23, 59, 0).expect("end")
        } else {
            at(to)
        };
        layers.push(new_ghost_layer(app, at(from), end, to >= 96));
    }
    if let Some((key, start, end)) = app.drag_preview()
        && start.date() == day
    {
        layers.push(ghost_layer(app, &key, start, end));
    }
    let mut due = app.model.tasks_on(day);
    due.retain(|i| i.time.is_some());
    let times: Vec<_> = due.iter().filter_map(|i| i.time).collect();
    for (item, at) in due.iter().zip(place(&times, slots)) {
        layers.push(task_layer(app, day, item, at));
    }
    let today = day == app.model.today;
    if today {
        layers.push(now_line(app));
    }
    container(
        stack(layers)
            .width(Length::Fill)
            .height(Length::Fixed(24.0 * HOUR_H)),
    )
    .width(Length::Fill)
    .class(theme::Container::custom(move |t| Style {
        background: today.then(|| {
            let mut c: cosmic::iced::Color = t.cosmic().accent.base.into();
            c.a = 0.07;
            Background::Color(c)
        }),
        ..Default::default()
    }))
    .into()
}

/// A timed task's row, `top` minutes down the column.
fn task_layer<'a>(app: &'a App, day: NaiveDate, item: &Item<'a>, top: u32) -> Element<'a, Message> {
    container(tasks::line(app, item, day, true))
        .padding([top as f32 / 60.0 * HOUR_H, 2.0, 0.0, 3.0])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Start)
        .into()
}

/// One transparent target for every quarter hour of the day, under the events: a press on it starts a new event,
/// and so does text dropped on a half hour.
fn press_layer<'a>(app: &'a App, day: NaiveDate) -> Element<'a, Message> {
    let quarter = |q: u32| {
        mouse_area(
            widget::space::vertical()
                .width(Length::Fill)
                .height(QUARTER_H),
        )
        .on_press(Message::SlotPress { day, quarter: q })
    };
    let mut halves = column::with_capacity(48);
    for h in 0..48u32 {
        let half = column::with_capacity(2)
            .push(quarter(2 * h))
            .push(quarter(2 * h + 1));
        halves = halves.push(style::takes_text(app, half, DropAt::Quarter(day, 2 * h)));
    }
    container(halves).width(Length::Fill).into()
}

/// The span a press and drag on empty slots has selected so far: an outlined block with a plain title.
fn new_ghost_layer<'a>(
    app: &'a App,
    start: chrono::NaiveDateTime,
    end: chrono::NaiveDateTime,
    to_midnight: bool,
) -> Element<'a, Message> {
    let minutes = |t: chrono::NaiveDateTime| t.time().num_seconds_from_midnight() as f32 / 60.0;
    let y = minutes(start) / 60.0 * HOUR_H;
    let end_minutes = if to_midnight {
        24.0 * 60.0
    } else {
        minutes(end)
    };
    let h = ((end_minutes - minutes(start)) / 60.0 * HOUR_H - 2.0).max(MIN_CHIP_H);
    let shown_end = if to_midnight {
        chrono::NaiveTime::MIN
    } else {
        end.time()
    };
    let body = column::with_capacity(2)
        .push(one_line(text::caption_heading(fl!("new-event"))))
        .push(one_line(text::caption(range_label(
            start.time(),
            shown_end,
            app.clock24,
        ))));
    let c = chip(body.into(), None, Weight::Strong, true, Length::Fixed(h));
    container(container(c).width(Length::Fill))
        .padding([y, 2.0, 0.0, 3.0])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Start)
        .into()
}

fn slot_layer<'a>(app: &'a App, day: NaiveDate, s: &Slot) -> Element<'a, Message> {
    let e = &app.model.entries()[s.entry];
    let y = s.start as f32 / 60.0 * HOUR_H;
    let h = ((s.end - s.start) as f32 / 60.0 * HOUR_H - 2.0).max(MIN_CHIP_H);
    let past = app.model.is_past(e);
    let body = block_text(
        popover::title_of(e),
        range_label(e.start.time(), e.end.time(), app.clock24),
        !e.event.conference.is_empty(),
        e.event.repeats,
        h,
    );
    let selected = app.ringed(&e.key);
    let weight = if past {
        Weight::Past
    } else if app.model.unanswered(e) {
        Weight::Unanswered
    } else {
        Weight::Normal
    };
    let c = chip(
        body,
        entry_color(app, e),
        weight,
        selected,
        Length::Fixed(h),
    );
    let mut clickable = popover::clickable(app, e, c);
    // The segment that reaches the event's end carries the handle.
    let segment_end =
        day.and_time(chrono::NaiveTime::MIN) + chrono::Duration::minutes(i64::from(s.end));
    let ends_here = e.end == segment_end;
    if ends_here && app.times_can_change(e) {
        clickable = with_edge(clickable, e.key.clone(), h);
    }
    let left = (s.left * 1000.0).round() as u16;
    let width = ((s.width * 1000.0).round() as u16).max(1);
    let mut r = row::with_capacity(2).width(Length::Fill);
    if left > 0 {
        r = r.push(widget::space::horizontal().width(Length::FillPortion(left)));
    }
    r = r.push(container(clickable).width(Length::FillPortion(width)));
    let right = 1000u16.saturating_sub(left + width);
    // Thirds round up and down; a sliver of one is no room.
    if right > 1 {
        r = r.push(widget::space::horizontal().width(Length::FillPortion(right)));
    }
    container(r)
        .padding([y, 2.0, 0.0, 3.0])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Start)
        .into()
}

/// The words of an event's block `height` high. A block too narrow for its title and more gives all its lines
/// to the title; otherwise the marks stand beside it and the times under it.
fn block_text<'a>(
    title: String,
    times: String,
    meeting: bool,
    repeats: bool,
    height: f32,
) -> Element<'a, Message> {
    responsive(move |size| {
        let words = text::caption_heading(title.clone());
        if size.width < NARROW_BLOCK_W {
            let lines = ((height - 4.0) / TEXT_LINE_H).floor().max(1.0) as usize;
            return words
                .wrapping(Wrapping::WordOrGlyph)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(lines)))
                .width(Length::Fill)
                .into();
        }
        let mut first = row::with_capacity(3)
            .spacing(4.0)
            .align_y(Alignment::Center)
            .push(one_line(words).width(Length::Fill));
        for (on, mark) in [
            (meeting, "camera-video-symbolic"),
            (repeats, "media-playlist-repeat-symbolic"),
        ] {
            if on {
                first = first.push(icon::from_name(mark).size(12));
            }
        }
        let mut body = column::with_capacity(2).push(first);
        if height >= TWO_LINE_H {
            body = body.push(one_line(text::caption(times.clone())));
        }
        body.into()
    })
    .into()
}

/// `block`, `height` high, with a strip along its bottom that drags the end.
fn with_edge<'a>(
    block: Element<'a, Message>,
    key: calendar_core::EventKey,
    height: f32,
) -> Element<'a, Message> {
    let strip = mouse_area(widget::space::vertical().width(Length::Fill).height(EDGE_H))
        .interaction(cosmic::iced::mouse::Interaction::ResizingVertically)
        .on_press(Message::ResizePress(key));
    stack([
        block,
        container(strip)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::End)
            .into(),
    ])
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

/// Where a dragged event would land: an outlined block at its new time.
fn ghost_layer<'a>(
    app: &'a App,
    key: &calendar_core::EventKey,
    start: chrono::NaiveDateTime,
    end: chrono::NaiveDateTime,
) -> Element<'a, Message> {
    let Some(e) = app.model.entries().iter().find(|e| &e.key == key) else {
        return widget::space::horizontal().into();
    };
    let minutes = |t: chrono::NaiveDateTime| t.time().num_seconds_from_midnight() as f32 / 60.0;
    let y = minutes(start) / 60.0 * HOUR_H;
    let h = ((end - start).num_minutes() as f32 / 60.0 * HOUR_H - 2.0).max(MIN_CHIP_H);
    let body = column::with_capacity(2)
        .push(one_line(text::caption_heading(popover::title_of(e))))
        .push(one_line(text::caption(range_label(
            start.time(),
            end.time(),
            app.clock24,
        ))));
    let c = chip(
        body.into(),
        entry_color(app, e),
        Weight::Strong,
        true,
        Length::Fixed(h),
    );
    container(container(c).width(Length::Fill))
        .padding([y, 2.0, 0.0, 3.0])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Start)
        .into()
}

fn now_line<'a>(app: &'a App) -> Element<'a, Message> {
    let minutes = app.model.now.time().num_seconds_from_midnight() as f32 / 60.0;
    let y = minutes / 60.0 * HOUR_H;
    let line = container(widget::space::vertical().height(2.0))
        .width(Length::Fill)
        .class(theme::Container::custom(|t| Style {
            background: Some(Background::Color(t.cosmic().destructive.base.into())),
            ..Default::default()
        }));
    let dot = container(widget::space::horizontal().width(NOW_DOT))
        .height(Length::Fixed(NOW_DOT))
        .class(theme::Container::custom(|t| Style {
            background: Some(Background::Color(t.cosmic().destructive.base.into())),
            border: Border {
                radius: (NOW_DOT / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }));
    container(
        row::with_capacity(2)
            .align_y(Alignment::Center)
            .push(dot)
            .push(line),
    )
    .padding([y - NOW_DOT / 2.0, 0.0, 0.0, 0.0])
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Alignment::Start)
    .into()
}
