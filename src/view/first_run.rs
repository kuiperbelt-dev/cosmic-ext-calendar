//! What the window shows before any online calendar is connected.

use cosmic::Element;
use cosmic_ext_parts::empty;

use crate::app::Message;
use crate::fl;

pub fn view<'a>() -> Element<'a, Message> {
    empty::page("x-office-calendar-symbolic", fl!("first-run-title"))
        .line(fl!("first-run-body"))
        .buttons([
            (fl!("add-account"), Message::OpenAccounts),
            (fl!("first-run-local"), Message::UseThisComputer),
        ])
        .view()
}
