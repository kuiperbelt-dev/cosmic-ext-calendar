//! What of the views a signed-out account affects, and how the sidebar groups calendars and task lists
//! under their accounts.

use eds_calendar::sign_in::{self, Lists};
use eds_calendar::{Kind, Source};

use crate::tasks::TaskBook;

/// EDS's own task list on this computer.
const BUILT_IN_TASK_LIST: &str = "system-task-list";

/// What of a signed-out account is on the views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Affected {
    pub calendars: bool,
    /// Its task lists; [`Lists::None`] also while tasks are not shown.
    pub tasks: Lists,
}

pub type Notice = sign_in::Notice<Affected>;

/// What an account with a calendar or a task list among `sources` affects, for
/// [`sign_in::SignIns::signed_out`].
pub fn affected<'a>(
    sources: &'a [Source],
    book: &'a TaskBook,
) -> impl Fn(&str) -> Option<Affected> + 'a {
    move |uid| {
        let of = |kind: Kind| {
            sources
                .iter()
                .filter(move |s| s.enabled && s.account_uid == uid && s.kind == kind)
        };
        let calendars = of(Kind::Calendar).next().is_some();
        let tasks = if book.show {
            Lists::of(of(Kind::TaskList).map(|s| book.count(&s.uid)))
        } else {
            Lists::None
        };
        (calendars || tasks != Lists::None).then_some(Affected { calendars, tasks })
    }
}

/// One account in the sidebar.
#[derive(Debug, PartialEq, Eq)]
pub struct Group<'a> {
    /// The account's display name; empty for this computer.
    pub account: &'a str,
    pub account_uid: &'a str,
    pub calendars: Vec<&'a Source>,
    pub task_lists: Vec<&'a Source>,
}

/// The sidebar's groups, in the order of `sources`. The built-in task list of this computer is left out
/// while it is known to hold nothing and a task can go to another list.
pub fn groups<'a>(sources: &'a [Source], book: &TaskBook) -> Vec<Group<'a>> {
    let other_list = sources.iter().any(|s| {
        s.kind == Kind::TaskList
            && s.uid != BUILT_IN_TASK_LIST
            && book.caps(&s.uid).is_none_or(|c| c.writable)
    });
    let empty = |uid: &str| book.caps(uid).is_some() && book.count(uid) == 0;
    let listed = |s: &Source| !(s.uid == BUILT_IN_TASK_LIST && other_list && empty(&s.uid));
    let mut out: Vec<Group<'a>> = Vec::new();
    // Accounts in the order their first calendar comes, then those with task lists only.
    for kind in [Kind::Calendar, Kind::TaskList] {
        for s in sources.iter().filter(|s| s.kind == kind && listed(s)) {
            // A list added by itself has an account UID and no account name: it is with this computer.
            let uid = if s.account.is_empty() {
                ""
            } else {
                s.account_uid.as_str()
            };
            let at = match out.iter().position(|g| g.account_uid == uid) {
                Some(at) => at,
                None => {
                    out.push(Group {
                        account: &s.account,
                        account_uid: uid,
                        calendars: Vec::new(),
                        task_lists: Vec::new(),
                    });
                    out.len() - 1
                }
            };
            match kind {
                Kind::Calendar => out[at].calendars.push(s),
                Kind::TaskList => out[at].task_lists.push(s),
            }
        }
    }
    out
}
