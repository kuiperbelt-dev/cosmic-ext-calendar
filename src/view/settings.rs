//! The settings drawer: the week's first day, alerts, Google deadlines and the second time zone.

use calendar_core::{WeekStart, zones};
use cosmic::iced::Length;
use cosmic::widget::{self, button, column};
use cosmic::{Element, theme};

use crate::app::{App, Message};
use crate::fl;

/// How many zones are listed for what has been typed.
const ZONES_LISTED: usize = 8;

pub fn view(app: &App) -> Element<'_, Message> {
    let at = match app.config.week_start {
        WeekStart::Locale => 0,
        WeekStart::Sunday => 1,
        WeekStart::Monday => 2,
        WeekStart::Saturday => 3,
    };
    let week = widget::settings::section()
        .title(fl!("settings-week"))
        .add(widget::settings::item(
            fl!("settings-week-start"),
            widget::dropdown(app.week_choices(), Some(at), Message::SetWeekStart),
        ));
    let second = app.second_zone();
    let chosen = second.map_or_else(|| fl!("zone-none"), |z| zones::city(z.name()));
    let sp = theme::spacing();
    let mut find = column::with_capacity(ZONES_LISTED + 2)
        .spacing(sp.space_xxxs)
        .push(
            widget::search_input(fl!("zone-search"), &app.zone_query)
                .on_input(Message::ZoneQuery)
                .on_clear(Message::ZoneQuery(String::new()))
                .width(Length::Fill),
        );
    if second.is_some() {
        find = find.push(
            button::text(fl!("zone-none"))
                .on_press(Message::ZonePicked(String::new()))
                .width(Length::Fill),
        );
    }
    let found = zones::matching(&app.zone_query, ZONES_LISTED);
    if found.is_empty() && !app.zone_query.trim().is_empty() {
        find = find.push(widget::text::body(fl!("zone-nothing")));
    }
    for z in found {
        find = find.push(
            button::text(zones::city(z.name()))
                .on_press(Message::ZonePicked(z.name().to_string()))
                .width(Length::Fill),
        );
    }
    let zone = widget::settings::section()
        .title(fl!("settings-zones"))
        .add(widget::settings::item(
            fl!("menu-second-zone"),
            widget::text::body(chosen),
        ))
        .add(find);
    let mut sections = vec![week.into(), super::alerts::section(app)];
    sections.extend(google(app));
    sections.push(zone.into());
    widget::settings::view_column(sections).into()
}

/// One switch for each account with Google task lists.
fn google(app: &App) -> Option<Element<'_, Message>> {
    let accounts = app.google_accounts();
    if accounts.is_empty() {
        return None;
    }
    let mut section = widget::settings::section().title(fl!("settings-google"));
    for a in accounts {
        let uid = a.uid;
        let switch =
            widget::toggler(a.on).on_toggle(move |on| Message::SwitchGoogle(uid.clone(), on));
        section = section.add(
            widget::settings::item::builder(fl!("settings-google-deadlines"))
                .description(a.name)
                .control(widget::mouse_area(switch).on_press(Message::SwitchPressed)),
        );
    }
    Some(section.into())
}
