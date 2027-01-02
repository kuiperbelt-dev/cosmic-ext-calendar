//! The widgets: header, sidebar, the three views, the event popover, built from `App`'s state.

pub mod accounts;
pub mod alerts;
pub mod chrome;
pub mod colors;
pub mod editor;
pub mod first_run;
pub mod grid;
pub mod help;
mod import;
pub mod invitations;
mod keys;
pub mod month;
pub mod options;
pub mod popover;
pub mod question;
pub mod quick;
pub mod repeat;
pub mod reveal;
pub mod search;
pub mod settings;
pub mod style;
pub mod tasks;
pub mod year;

use account_bar::slots;
use calendar_core::ViewKind;
use chrono::Datelike;
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, container, icon, row};
use cosmic::{Element, theme};
use cosmic_ext_parts::drawer::{self, Drawer as Panel};
use cosmic_ext_parts::empty;

use crate::app::{App, Drawer, Message};
use crate::editing::{Back, Change};
use crate::fl;
use eds_calendar::alerts::PACKAGE;

/// The drawer that is open, as `which` says.
pub fn drawer(app: &App, which: Drawer) -> Panel<'_, Message> {
    let panel = |content, title: String| {
        drawer::drawer(content, fl!("close"), Message::CloseDrawer).title(title)
    };
    match which {
        Drawer::Settings => panel(settings::view(app), fl!("settings-title")),
        Drawer::Shortcuts => panel(help::shortcuts(app), fl!("shortcuts-title")),
        Drawer::Invitations => panel(invitations::view(app), fl!("invitations")),
        // libcosmic's About page has no title of its own.
        Drawer::About => drawer::drawer(
            widget::about(app.about(), |url| Message::OpenUrl(url.to_string())),
            fl!("close"),
            Message::CloseDrawer,
        ),
    }
}

pub fn content(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    // The first-run screen has nothing to step through.
    let topbar = (app.search.is_none() && !first_run_shown(app)).then(|| chrome::topbar(app));
    let error = app.error.as_ref().map(|e| {
        row::with_capacity(2)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .padding([
                0.0,
                f32::from(sp.space_s),
                f32::from(sp.space_xs),
                f32::from(sp.space_s),
            ])
            .push(widget::text::body(e.clone()).width(Length::Fill))
            .push(button::standard(fl!("close")).on_press(Message::DismissError))
            .into()
    });
    let half_written = app.half_written.last().map(|half| {
        // One button for all of them, one after another.
        let press = half.write.is_none().then_some(Message::PutBack);
        let title = match half.title() {
            none if none.is_empty() => fl!("untitled"),
            title => title,
        };
        let text = widget::text::body(fl!("half-written", event = title))
            .wrapping(Wrapping::None)
            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        row::with_capacity(2)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .padding([0, sp.space_s, sp.space_xs, sp.space_s])
            .push(text.width(Length::Fill))
            .push(button::suggested(fl!("half-written-restore")).on_press_maybe(press))
            .into()
    });
    let alerts_off = app.alerts.off_line.then(|| {
        row::with_capacity(3)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .padding([0, sp.space_s, sp.space_xs, sp.space_s])
            .push(widget::text::body(fl!("alerts-off")).width(Length::Fill))
            .push(button::suggested(fl!("alerts-start")).on_press(Message::SetAlerter(1)))
            .push(button::standard(fl!("close")).on_press(Message::CloseAlertsOff))
            .into()
    });
    let alerts_missing = app.alerts.missing_line.then(|| {
        row::with_capacity(3)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .padding([0, sp.space_s, sp.space_xs, sp.space_s])
            .push(widget::text::body(fl!("alerts-missing", package = PACKAGE)).width(Length::Fill))
            .push(alerts::download())
            .push(button::standard(fl!("close")).on_press(Message::CloseAlertsMissing))
            .into()
    });
    let notices = accounts::bars(app);
    let bars = (!notices.is_empty()).then(|| {
        let parts = notices
            .iter()
            .map(|n| {
                let bar = accounts::bar(n, &app.accounts, app.narrow());
                (n.uid.as_str(), bar)
            })
            .collect();
        slots::named(parts, 0.0)
    });
    let read_failed = (app.model.any_failed() && app.search.is_none()).then(|| {
        row::with_capacity(2)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .padding([0, sp.space_s, sp.space_xs, sp.space_s])
            .push(widget::text::body(fl!("read-failed")).width(Length::Fill))
            .push(button::standard(fl!("try-again")).on_press(Message::TryAgain))
            .into()
    });
    // Fixed places: the view keeps its fields and scroll position while the lines above it come and go.
    let view = match &app.search {
        Some(s) => search::view(app, s),
        None => body(app),
    };
    let main = slots::under(
        [
            topbar,
            error,
            half_written,
            alerts_off,
            alerts_missing,
            bars,
            read_failed,
        ],
        0.0,
        view,
    )
    .height(Length::Fill);
    // A narrow window has room for the sidebar or the calendar, not both. Both places are always
    // filled, so the grid keeps its scroll position when the sidebar comes and goes.
    let nothing = || -> Element<'_, Message> { widget::space::horizontal().width(0.0).into() };
    let side = if app.sidebar_shown() {
        chrome::sidebar(app)
    } else {
        nothing()
    };
    let calendar: Element<'_, Message> = if app.narrow() && app.sidebar_shown() {
        nothing()
    } else {
        container(main)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([0.0, f32::from(sp.space_xs), f32::from(sp.space_xs), 0.0])
            .into()
    };
    let r = row::with_capacity(2)
        .height(Length::Fill)
        .push(side)
        .push(calendar);
    let layout: Element<'_, Message> = r.into();
    // The stack is always there so the grid's scroll position survives the bar coming and going.
    let bar: Element<'_, Message> = match &app.undo {
        Some(u) if app.undo_hidden != Some(u.number) => {
            let today_year = app.model.today.year();
            undo_bar(&u.change, today_year, !matches!(u.back, Back::Nothing))
        }
        _ => widget::space::horizontal().width(Length::Shrink).into(),
    };
    widget::toaster(&app.toasts, cosmic::iced::widget::stack([layout, bar]))
}

/// The toast at the bottom that says what was just done and offers to take it back.
fn undo_bar<'a>(change: &Change, today_year: i32, can_undo: bool) -> Element<'a, Message> {
    let done = match change {
        Change::Deleted(_) => fl!("deleted"),
        Change::Saved => fl!("saved"),
        Change::Moved => fl!("moved"),
        Change::Resized => fl!("resized"),
        Change::Done => fl!("done"),
        Change::TaskDeleted => fl!("task-deleted"),
        Change::Added(None) => fl!("added"),
        Change::Added(Some(day)) => fl!("added-to", date = popover::short_date(*day, today_year)),
        Change::Imported(count) => fl!("events-added", count = (*count as i64)),
        Change::Discarded => fl!("discarded"),
        Change::DaysMissing { count, event } => crate::app::days_missing_text(*count, event),
    };
    let back = match change {
        Change::DaysMissing { .. } => fl!("half-written-restore"),
        _ => fl!("undo"),
    };
    let sp = theme::spacing();
    let mut actions = row::with_capacity(3)
        .spacing(sp.space_xxs)
        .align_y(Alignment::Center);
    if let Change::Added(Some(day)) = change {
        actions = actions.push(button::text(fl!("show-added")).on_press(Message::ShowAdded(*day)));
    }
    if can_undo {
        actions = actions.push(button::standard(back).on_press(Message::Undo));
    }
    let actions = actions.push(
        button::icon(icon::from_name("window-close-symbolic"))
            .name(fl!("close"))
            .on_press(Message::UndoHide),
    );
    let bar = row::with_capacity(2)
        .spacing(sp.space_s)
        .align_y(Alignment::Center)
        .push(widget::text::body(done))
        .push(actions);
    container(
        container(bar)
            .padding([sp.space_xxs, sp.space_s, sp.space_xxs, sp.space_m])
            .class(theme::Container::Tooltip),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    // Where the other toasts stand.
    .padding(15)
    .align_x(Alignment::Center)
    .align_y(Alignment::End)
    .into()
}

/// True until an online calendar is connected, a local one holds events, or the user chooses to do without.
pub fn first_run_shown(app: &App) -> bool {
    first_run_possible(app) && app.local_events == Some(false)
}

/// True while only the local calendars' contents can still rule the first-run screen out.
fn first_run_possible(app: &App) -> bool {
    app.loaded && !app.unavailable && !app.config.local_only && !app.model.has_online_calendar()
}

/// The events, by their place in the model's entries, that the view on show has no room for.
pub fn hidden(app: &App) -> std::collections::HashSet<usize> {
    match app.model.view {
        ViewKind::Month => month::hidden(app),
        _ => Default::default(),
    }
}

fn body(app: &App) -> Element<'_, Message> {
    if app.unavailable {
        return empty::page("dialog-warning-symbolic", fl!("unavailable-title"))
            .line(if app.not_installed {
                fl!("unavailable-not-installed")
            } else {
                fl!("unavailable-body")
            })
            .buttons([(fl!("try-again"), Message::TryAgain)])
            .view();
    }
    if first_run_shown(app) {
        return first_run::view();
    }
    // Until the sources are listed the grid stands empty, with the sign that they are coming.
    if app.loaded && !app.model.has_sources() {
        return empty::page("x-office-calendar-symbolic", fl!("no-calendars-title"))
            .line(fl!("no-calendars-body"))
            .buttons([(fl!("add-account"), Message::OpenAccounts)])
            .view();
    }
    match app.model.view {
        ViewKind::Month => month::view(app),
        ViewKind::Week | ViewKind::Day => grid::view(app),
        ViewKind::Year => year::view(app),
    }
}

pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    if app.dialog_open {
        return Some(accounts_dialog(app.copied > 0));
    }
    import::dialog(app)
        .or_else(|| quick::dialog(app))
        .or_else(|| editor::dialog(app))
        .or_else(|| colors::dialog(app))
}

/// Room for "Copy" and for "Copied", so that the button keeps one width and Close stays where it is.
fn copy_width() -> f32 {
    let widest =
        editor::text_width(&fl!("color-copy")).max(editor::text_width(&fl!("color-copied")));
    (widest + 2.0 * f32::from(theme::spacing().space_s) + 8.0).ceil()
}

/// The accounts tool is not installed: the command that installs it, to copy. The app never runs it.
fn accounts_dialog(copied: bool) -> Element<'static, Message> {
    let command = eds_calendar::accounts_install_command();
    let label = if copied {
        fl!("color-copied")
    } else {
        fl!("color-copy")
    };
    widget::dialog()
        .title(fl!("accounts-missing-title"))
        .body(fl!("accounts-missing-body"))
        .control(widget::text::monotext(command))
        .primary_action(
            // Its words are centered in a width that does not follow them.
            button::custom(
                container(widget::text::body(label))
                    .center_x(Length::Fixed(copy_width()))
                    .center_y(Length::Fixed(theme::spacing().space_l.into()))
                    .class(theme::Container::custom(|t| container::Style {
                        text_color: Some(t.cosmic().accent_button.on.into()),
                        ..Default::default()
                    })),
            )
            .padding(0)
            .class(theme::Button::Suggested)
            .id(crate::app::DIALOG_PRIMARY.clone())
            .on_press(Message::Copy(command.to_string())),
        )
        .secondary_action(button::standard(fl!("close")).on_press(Message::CloseDialog))
        .into()
}
