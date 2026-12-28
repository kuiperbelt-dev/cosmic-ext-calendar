//! The alerts section of the settings.

use cosmic::iced::Length;
use cosmic::widget::{self, button};
use cosmic::{Element, theme};
use eds_calendar::alerts::{Alerter, PACKAGE, Service, Status};

use super::options::before_words;
use crate::app::{App, Message, alert_choices};
use crate::fl;

/// The alert a new event starts with.
fn new_events(app: &App) -> Element<'_, Message> {
    let alert = app.new_alert();
    let choices = alert_choices();
    let at = choices.iter().position(|c| *c == alert);
    let names = choices
        .iter()
        .map(|c| match c {
            None => fl!("alert-none"),
            Some(before) => before_words(*before, false, app.clock24),
        })
        .collect::<Vec<_>>();
    widget::settings::item(
        fl!("settings-new-alert"),
        widget::dropdown(names, at, Message::SetNewAlert),
    )
    .into()
}

/// Opens the page the alert service's package is downloaded from.
pub fn download<'a>() -> Element<'a, Message> {
    let page = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
    button::standard(fl!("alerts-download"))
        .on_press(Message::OpenUrl(page.to_string()))
        .into()
}

pub fn section(app: &App) -> Element<'_, Message> {
    let section = widget::settings::section()
        .title(fl!("settings-alerts"))
        .add(new_events(app));
    let package = || {
        widget::column::with_capacity(2)
            .spacing(theme::spacing().space_xxs)
            .push(widget::text::body(fl!("alerts-missing", package = PACKAGE)).width(Length::Fill))
            .push(download())
    };
    let at = match app.alerts.alerter {
        Alerter::Cosmic => 0,
        Alerter::Evolution => 1,
    };
    let line = match app.alerts.service {
        Some(Service::NotCosmic) => {
            return section
                .add(widget::text::body(fl!("alerts-not-cosmic")))
                .into();
        }
        // Without the service there is nothing to choose, unless the choice is Evolution.
        Some(Service::Missing) | None if app.alerts.alerter == Alerter::Cosmic => {
            return section.add(package()).into();
        }
        _ if app.alerts.starting && app.alerts.alerter == Alerter::Evolution => {
            Some(fl!("alerts-starting"))
        }
        _ => app.alerts.status.map(|status| match status {
            Status::Cosmic => fl!("alerts-on-cosmic"),
            Status::Evolution { at_login: true } => fl!("alerts-on-evolution"),
            Status::Evolution { at_login: false } => fl!("alerts-on-now-only"),
            Status::EvolutionOff => fl!("alerts-off-here"),
            Status::EvolutionInstead => fl!("alerts-instead"),
        }),
    };
    let mut col = widget::column::with_capacity(4).spacing(theme::spacing().space_xxs);
    if let Some(line) = line {
        col = col.push(widget::text::body(line).width(Length::Fill));
    }
    if app.alerts.status == Some(Status::EvolutionOff) && !app.alerts.starting {
        col = col.push(button::standard(fl!("alerts-start")).on_press(Message::SetAlerter(1)));
    }
    if let Some(note) = &app.alerts.note {
        col = col.push(widget::text::body(note.clone()).width(Length::Fill));
    }
    section
        .add(widget::settings::item(
            fl!("settings-alerts-from"),
            widget::dropdown(app.alerter_choices(), Some(at), Message::SetAlerter),
        ))
        .add(col)
        .into()
}
