//! The header bar, the top bar over the grid, the sidebar with its mini month, and settings.

use account_bar::slots;
use calendar_core::{Model, ViewKind, accounts, range};
use std::time::Instant;

use chrono::{Datelike, NaiveDate};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::widget::container::Style;
use cosmic::iced::{Alignment, Background, Border, Length};
use cosmic::widget::menu::{Item, ItemHeight, ItemWidth};
use cosmic::widget::{self, button, column, container, icon, row, text};
use cosmic::{Element, theme};
use eds_calendar::Source;

use super::style::{self, month_name, one_line, parse_hex, weekday_initial, weekday_short};
use crate::app::{App, MenuAction, Message};
use crate::fl;

pub const SIDEBAR_W: f32 = 248.0;
const TOGGLE: f32 = 18.0;
const VIEW_SWITCH_W: f32 = 440.0;
const MINI_CELL: f32 = 28.0;
/// Wide enough for a menu entry and its key.
const MENU_W: u16 = 320;

pub fn header_start(app: &App) -> Vec<Element<'_, Message>> {
    let file = vec![
        Item::Button(fl!("menu-new-event"), None, MenuAction::NewEvent),
        Item::Divider,
        Item::Button(fl!("menu-accounts"), None, MenuAction::Accounts),
        Item::Divider,
        Item::Button(fl!("menu-close"), None, MenuAction::CloseWindow),
        Item::Button(fl!("menu-quit"), None, MenuAction::Quit),
    ];
    let acting = app.task_focus.is_some() || app.model.selected.is_some() || app.focus.is_some();
    let undo = match &app.undo {
        Some(_) => Item::Button(fl!("undo"), None, MenuAction::Undo),
        None => Item::ButtonDisabled(fl!("undo"), None, MenuAction::Undo),
    };
    let delete = if acting {
        Item::Button(fl!("delete"), None, MenuAction::DeleteSelected)
    } else {
        Item::ButtonDisabled(fl!("delete"), None, MenuAction::DeleteSelected)
    };
    let edit = vec![undo, Item::Divider, delete];
    let view = vec![
        Item::Button(fl!("menu-search"), None, MenuAction::Find),
        Item::Divider,
        Item::Button(fl!("menu-today"), None, MenuAction::Today),
        Item::Button(fl!("menu-previous"), None, MenuAction::Previous),
        Item::Button(fl!("menu-next"), None, MenuAction::Next),
        Item::Divider,
        Item::Button(fl!("menu-day"), None, MenuAction::Day),
        Item::Button(fl!("menu-week"), None, MenuAction::Week),
        Item::Button(fl!("menu-month"), None, MenuAction::Month),
        Item::Button(fl!("menu-year"), None, MenuAction::Year),
        Item::Divider,
        Item::Button(fl!("menu-sidebar"), None, MenuAction::ToggleSidebar),
        Item::CheckBox(
            fl!("menu-second-zone"),
            None,
            app.second_zone().is_some(),
            MenuAction::SecondZone,
        ),
        Item::CheckBox(
            fl!("show-tasks"),
            None,
            app.config.show_tasks,
            MenuAction::ShowTasks,
        ),
        Item::CheckBox(
            fl!("menu-show-completed"),
            None,
            app.config.show_completed,
            MenuAction::ShowCompleted,
        ),
        Item::Button(fl!("menu-focus-next"), None, MenuAction::FocusNext),
        Item::Button(fl!("menu-focus-previous"), None, MenuAction::FocusPrevious),
        Item::Button(fl!("menu-refresh"), None, MenuAction::Refresh),
        Item::Divider,
        Item::Button(fl!("menu-settings"), None, MenuAction::Settings),
        Item::Button(fl!("menu-shortcuts"), None, MenuAction::Shortcuts),
        Item::Divider,
        Item::Button(
            fl!("menu-about", app = crate::APP_NAME),
            None,
            MenuAction::About,
        ),
    ];
    vec![
        widget::nav_bar_toggle()
            .active(app.sidebar_shown())
            .on_toggle(Message::Menu(MenuAction::ToggleSidebar))
            .into(),
        widget::responsive_menu_bar()
            .item_height(ItemHeight::Dynamic(40))
            .item_width(ItemWidth::Uniform(MENU_W))
            .into_element(
                app.core_ref(),
                app.keybinds_ref(),
                app.menus.id(),
                Message::Surface,
                vec![
                    (fl!("menu-file"), file),
                    (fl!("menu-edit"), edit),
                    (fl!("menu-view"), view),
                ],
            ),
    ]
}

pub fn header_center(app: &App) -> Vec<Element<'_, Message>> {
    if app.switch_below() {
        return Vec::new();
    }
    vec![
        container(
            widget::segmented_control::horizontal(&app.view_model).on_activate(Message::ViewEntity),
        )
        .width(Length::Fixed(VIEW_SWITCH_W))
        .into(),
    ]
}

/// The heading over the grid: the month and year, then Today and the arrows.
pub fn topbar(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let m = &app.model;
    let (year, month) = m.heading_month();
    let mut title = row::with_capacity(3)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center);
    let narrow = app.narrow();
    let big = move |s: String| {
        if narrow {
            text::title4(s)
        } else {
            text::title2(s)
        }
    };
    if m.view == ViewKind::Day {
        title = title
            .push(big(format!(
                "{}, {} {}",
                if narrow {
                    weekday_short(m.anchor.weekday())
                } else {
                    style::weekday_long(m.anchor.weekday())
                },
                month_name(month),
                m.anchor.day()
            )))
            .push(big(year.to_string()).class(theme::Text::Custom(dim)));
    } else if m.view == ViewKind::Year {
        title = title.push(big(year.to_string()));
    } else {
        title = title
            .push(big(month_name(month)))
            .push(big(year.to_string()).class(theme::Text::Custom(dim)));
    }
    // The sign has its place whether or not it is on show, so nothing moves when it comes or goes.
    title = title.push(loading_sign(app));
    // Where the label does not fit beside the other buttons, the plus stands alone.
    let new: Element<'_, Message> = if narrow || app.heading_tight() {
        button::icon(icon::from_name("list-add-symbolic"))
            .tooltip(fl!("new-event"))
            .on_press(Message::NewEvent)
            .into()
    } else {
        button::suggested(fl!("new-event"))
            .leading_icon(icon::from_name("list-add-symbolic").size(16))
            .on_press(Message::NewEvent)
            .into()
    };
    let tools = [
        button::icon(icon::from_name("system-search-symbolic"))
            .tooltip(fl!("search-placeholder"))
            .on_press(Message::Menu(MenuAction::Find))
            .into(),
        button::standard(fl!("today"))
            .on_press(Message::Today)
            .into(),
        button::icon(icon::from_name("go-previous-symbolic"))
            .tooltip(fl!("previous"))
            .on_press(Message::Go(-1))
            .into(),
        button::icon(icon::from_name("go-next-symbolic"))
            .tooltip(fl!("next"))
            .on_press(Message::Go(1))
            .into(),
    ];
    let head = row::with_capacity(7)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        .push(title)
        .push(widget::space::horizontal().width(Length::Fill));
    let padding = [sp.space_xs, sp.space_s, sp.space_xxs, sp.space_s];
    if !app.heading_wraps() {
        let head = head.push(new).extend(tools).padding(padding);
        if !app.switch_below() {
            return head.into();
        }
        return column::with_capacity(2)
            .push(head)
            .push(container(view_buttons(app)).padding([0, sp.space_s, sp.space_xxs, sp.space_s]))
            .into();
    }
    let buttons = row::with_capacity(6)
        .spacing(sp.space_xxs)
        .align_y(Alignment::Center)
        .push(new)
        .push(widget::space::horizontal().width(Length::Fill))
        .extend(tools);
    let mut col = column::with_capacity(3)
        .spacing(sp.space_xxs)
        .padding(padding)
        .push(head)
        .push(buttons);
    if app.switch_below() {
        col = col.push(view_buttons(app));
    }
    col.into()
}

/// A spinner while something is still being read.
fn loading_sign<'a>(app: &'a App) -> Element<'a, Message> {
    let size = f32::from(theme::spacing().space_s);
    let inner: Element<'a, Message> = if app.loading_sign.shown(Instant::now()) {
        widget::tooltip(
            widget::indeterminate_circular().size(size),
            text::body(fl!("loading")),
            widget::tooltip::Position::Bottom,
        )
        .into()
    } else {
        widget::space::horizontal().width(0.0).into()
    };
    container(inner)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// The view switch of a narrow window: four buttons sharing its width.
fn view_buttons<'a>(app: &'a App) -> Element<'a, Message> {
    let mut r = row::with_capacity(4).spacing(theme::spacing().space_xxxs);
    for (kind, label, action) in [
        (ViewKind::Day, fl!("menu-day"), MenuAction::Day),
        (ViewKind::Week, fl!("menu-week"), MenuAction::Week),
        (ViewKind::Month, fl!("menu-month"), MenuAction::Month),
        (ViewKind::Year, fl!("menu-year"), MenuAction::Year),
    ] {
        let b = if app.model.view == kind {
            button::suggested(label)
        } else {
            button::standard(label)
        };
        let b = b.on_press(Message::Menu(action));
        r = r.push(container(b).center_x(Length::Fill));
    }
    r.into()
}

fn dim(t: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    let mut c: cosmic::iced::Color = t.cosmic().on_bg_color().into();
    c.a = 0.6;
    cosmic::iced::widget::text::Style {
        color: Some(c),
        ..Default::default()
    }
}

pub fn sidebar(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let m = &app.model;
    let mut col = column::with_capacity(16).spacing(sp.space_xxxs);
    let bars = super::accounts::bars(app);
    // Each account once, with its calendars and then its task lists under their own heading.
    for group in accounts::groups(m.sources(), &m.tasks) {
        col = col.push(group_header(
            app,
            group.account,
            group.account_uid,
            app.accounts.link(group.account_uid, &bars),
        ));
        for s in group.calendars {
            col = col.push(calendar_row(app, s));
        }
        if !group.task_lists.is_empty() {
            col = col.push(container(text::caption(fl!("task-lists"))).padding([
                sp.space_xxs,
                sp.space_xs,
                0,
                sp.space_xs,
            ]));
            for s in group.task_lists {
                col = col.push(calendar_row(app, s));
            }
        }
    }
    if m.task_lists().next().is_some() {
        col = col.push(
            container(
                widget::toggler(app.config.show_tasks)
                    .label(fl!("show-tasks"))
                    .spacing(sp.space_xs)
                    .on_toggle(|_| Message::Menu(MenuAction::ShowTasks)),
            )
            .padding([sp.space_xs, sp.space_xs]),
        );
    }
    let waiting = m.pending_invitations(&app.invitations).len();
    let invitations = (waiting > 0).then(|| {
        let line = row::with_capacity(3)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .push(icon::from_name("mail-message-new-symbolic").size(16))
            .push(text::body(fl!("invitations")).width(Length::Fill))
            .push(text::caption_heading(waiting.to_string()));
        button::custom(line)
            .padding([sp.space_xxs, sp.space_xs])
            .width(Length::Fill)
            .class(theme::Button::ListItem([8.0; 4]))
            .on_press(Message::ShowInvitations)
            .into()
    });
    let list = widget::scrollable(col.padding([0.0, f32::from(sp.space_xxs), 0.0, 0.0]))
        .id(super::reveal::SIDEBAR.clone())
        .height(Length::Fill);
    let rest = column::with_capacity(3)
        .spacing(sp.space_xs)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(list)
        .push(
            button::text(fl!("add-account"))
                .leading_icon(icon::from_name("list-add-symbolic").size(16))
                .on_press(Message::OpenAccounts),
        )
        .push(mini_month(app));
    // The invitations line has a fixed place, so the list keeps its scroll position when it comes and goes.
    slots::under([invitations], sp.space_xs.into(), rest)
        .padding([sp.space_xs, sp.space_xs, sp.space_xs, sp.space_xs])
        .width(if app.narrow() {
            Length::Fill
        } else {
            Length::Fixed(SIDEBAR_W)
        })
        .height(Length::Fill)
        .into()
}

fn group_header<'a>(
    app: &'a App,
    account: &str,
    account_uid: &str,
    link: bool,
) -> Element<'a, Message> {
    let sp = theme::spacing();
    let name = if account.is_empty() {
        fl!("on-this-computer")
    } else {
        account.to_string()
    };
    let trouble = app.accounts.trouble(account_uid);
    let mut title = row::with_capacity(2)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        // Filling, so a long name leaves the mark its room.
        .push(one_line(text::caption_heading(name)).width(Length::Fill));
    if let Some(state) = trouble {
        title = title.push(super::accounts::mark(state));
    }
    let mut col = column::with_capacity(2).spacing(sp.space_xxxs).push(title);
    if link {
        col = col.push(button::link(fl!("sign-in")).on_press(Message::OpenAccounts));
    }
    container(col)
        .padding([sp.space_xs, sp.space_xs, sp.space_xxxs, sp.space_xs])
        .into()
}

fn calendar_row<'a>(app: &'a App, s: &'a Source) -> Element<'a, Message> {
    let sp = theme::spacing();
    let shown = app.model.is_shown(&s.uid);
    let color = s.color.as_deref().and_then(parse_hex);
    // The name wraps, and where the calendar comes from goes under it, so a long name shows whole.
    let mut label = column::with_capacity(2)
        .width(Length::Fill)
        .push(text::body(s.name.as_str()).wrapping(Wrapping::WordOrGlyph));
    if s.subscribed() {
        label = label.push(one_line(text::caption(fl!("calendar-subscribed"))));
    } else if s.from_contacts() {
        label = label.push(one_line(text::caption(fl!("calendar-from-contacts"))));
    }
    let mut r = row::with_capacity(4)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        .push(toggle(shown, color))
        .push(label);
    if app.model.server_read_only(&s.uid) || app.model.tasks.server_read_only(&s.uid) {
        r = r.push(icon::from_name("changes-prevent-symbolic").size(14));
    }
    if app.model.failed(&s.uid) {
        r = r.push(icon::from_name("dialog-warning-symbolic").size(14));
    }
    let main = button::custom(r)
        .padding([sp.space_xxs, sp.space_xs])
        .width(Length::Fill)
        .class(theme::Button::ListItem([8.0; 4]))
        .on_press(Message::ToggleCalendar(s.uid.clone()));
    super::colors::row_with_menu(app, s, main.into())
}

/// The check box in the calendar's color: filled with a check mark when shown, an outline when not.
fn toggle<'a>(shown: bool, color: Option<cosmic::iced::Color>) -> Element<'a, Message> {
    let inner: Element<'a, Message> = if shown {
        icon::from_name("object-select-symbolic").size(12).into()
    } else {
        widget::space::horizontal().width(0.0).into()
    };
    container(inner)
        .center(Length::Fixed(TOGGLE))
        .class(theme::Container::custom(move |t| {
            let c = t.cosmic();
            let base = color.unwrap_or_else(|| c.accent.base.into());
            Style {
                background: shown.then_some(Background::Color(base)),
                icon_color: Some(style::on_color(t, base)),
                border: Border {
                    radius: style::radius(t).into(),
                    width: 2.0,
                    color: base,
                },
                ..Default::default()
            }
        }))
        .into()
}

/// The sidebar's small month: today filled, the weeks on show shaded.
fn mini_month(app: &App) -> Element<'_, Message> {
    let m: &Model = &app.model;
    // Month and Year shade no week; Week and Day shade the whole week that is on show.
    let range = match m.view {
        ViewKind::Month | ViewKind::Year => None,
        _ => {
            let (a, b) = m.visible_days();
            let weeks = range::month_weeks(m.anchor, m.week_start);
            let mut shown = weeks.iter().filter(|w| w[0] <= b && w[6] >= a);
            shown.next().map(|first| {
                let last = shown.next_back().unwrap_or(first);
                (first[0], last[6])
            })
        }
    };
    mini_month::Month {
        shown: m.anchor,
        week_start: m.week_start,
        today: m.today,
        chosen: Some(m.today),
        cursor: None,
        range,
        title: format!("{} {}", month_name(m.anchor.month()), m.anchor.year()),
        weekday: calendar_core::names::weekday_short,
        cell: MINI_CELL,
        on_day: Box::new(Message::PickDay),
        on_previous: Message::PickDay(range::add_months(m.anchor, -1)),
        on_next: Message::PickDay(range::add_months(m.anchor, 1)),
    }
    .view()
}

/// The first letters of the week's day names, as the head of a small month.
pub fn weekday_initials<'a>(week: [NaiveDate; 7], cell: f32) -> Element<'a, Message> {
    let mut names = row::with_capacity(7);
    for d in week {
        names = names.push(
            container(text::caption(weekday_initial(d.weekday()))).center_x(Length::Fixed(cell)),
        );
    }
    names.into()
}
