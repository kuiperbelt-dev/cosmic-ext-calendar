//! What is said about an online account that is not working: the bar over the views and the sidebar's mark.

use account_bar::Bar;
use calendar_core::accounts::{Notice, affected};
use cosmic::Element;
use cosmic::widget::{self, tooltip};
use eds_calendar::Trouble;
use eds_calendar::health::State;
use eds_calendar::sign_in::{Lists, SignIns};

use crate::app::{App, Message};
use crate::fl;

/// The widest a reason in a tooltip gets before it wraps.
const TIP_W: f32 = 280.0;

fn bar_text(n: &Notice, held: bool) -> String {
    let stale = match (n.what.calendars, n.what.tasks) {
        (true, Lists::None) => fl!("account-stale-calendars"),
        (true, Lists::Saved) => fl!("account-stale-both"),
        (true, Lists::Missing) => fl!("account-stale-calendars-tasks-missing"),
        (false, Lists::Saved) => fl!("account-stale-tasks"),
        (false, _) => fl!("account-tasks-missing"),
    };
    let name = n.name.as_str();
    let what = if held {
        fl!("account-signed-out", name = name)
    } else {
        fl!("account-password", name = name)
    };
    format!("{what} {stale}")
}

/// What to do about it: what the sign-in button leads to, or where a password of its own is given.
pub fn next_steps(accounts: &SignIns, uid: &str) -> String {
    if !accounts.held(uid) {
        fl!("password-next")
    } else if accounts.is_google(uid) {
        format!("{} {}", fl!("sign-in-next"), fl!("sign-in-google"))
    } else {
        fl!("sign-in-next")
    }
}

/// The bar of one signed-out account.
pub fn bar<'a>(n: &Notice, accounts: &SignIns, narrow: bool) -> Element<'a, Message> {
    let held = accounts.held(&n.uid);
    Bar {
        message: bar_text(n, held),
        hint: Some(next_steps(accounts, &n.uid)),
        action: held.then(|| (fl!("sign-in"), Message::OpenAccounts)),
        close: Some((fl!("close"), Message::CloseSignIn(n.uid.clone()))),
    }
    .view(narrow)
}

/// The bars to show.
pub fn bars(app: &App) -> Vec<Notice> {
    app.accounts
        .bars(affected(app.model.sources(), &app.model.tasks))
}

/// The warning mark beside an account's name, with the reason on hover.
pub fn mark<'a>(state: &State) -> Element<'a, Message> {
    let reason = match state {
        State::NeedsSignIn => fl!("account-needs-sign-in"),
        State::Unreachable => fl!("account-unreachable"),
        State::Error(message) => match eds_calendar::trouble(message) {
            Trouble::Full => fl!("account-error-full"),
            Trouble::Denied => fl!("account-error-denied"),
            Trouble::Gone => fl!("account-error-gone"),
            Trouble::Other => fl!("account-error"),
        },
        State::Fine => String::new(),
    };
    tooltip(
        account_bar::mark(14),
        widget::container(widget::text::body(reason)).max_width(TIP_W),
        tooltip::Position::Bottom,
    )
    .into()
}
