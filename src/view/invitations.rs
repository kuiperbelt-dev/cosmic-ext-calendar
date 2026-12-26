//! The drawer listing the invitations that wait for an answer.

use cosmic::widget::{column, text};
use cosmic::{Element, theme};

use super::search::{date_heading, result};
use crate::app::{App, Message};
use crate::fl;

pub fn view(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let waiting = app.model.pending_invitations(&app.invitations);
    let mut list = column::with_capacity(waiting.len() * 2 + 1).spacing(sp.space_xxxs);
    if waiting.is_empty() {
        list = list.push(text::body(fl!("invitations-none")));
    }
    let mut day = None;
    for e in waiting {
        if day != Some(e.first) {
            day = Some(e.first);
            list = list.push(text::caption_heading(date_heading(
                e.first,
                app.model.today,
            )));
        }
        let open = Message::OpenInvitation(e.key.clone());
        // The drawer is too narrow for a column of times.
        list = list.push(result(app, e, false, true, open));
    }
    list.into()
}
