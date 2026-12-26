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

#[cfg(test)]
mod tests {
    use chrono_tz::UTC;
    use eds_calendar::{RawTodo, TaskRead};

    use super::*;

    fn source(uid: &str, kind: Kind, account: &str) -> Source {
        Source {
            uid: uid.into(),
            kind,
            name: uid.into(),
            color: None,
            enabled: true,
            account: account.into(),
            account_uid: account.into(),
            provider: String::new(),
            status: String::new(),
            needs_sign_in: false,
            backend: "local".into(),
            order: 0,
        }
    }

    /// A book in which each of `lists` holds one task, the built-in list none, and no other list was read.
    fn book(lists: &[&str]) -> TaskBook {
        let mut book = TaskBook::default();
        let none = TaskRead {
            todos: Vec::new(),
            writable: true,
        };
        let empty = vec![(BUILT_IN_TASK_LIST.to_string(), Ok(none))];
        book.apply(empty, UTC, &Default::default(), |_| "local".into());
        let reads = lists
            .iter()
            .map(|uid| {
                let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTODO\r\nUID:t\r\nSUMMARY:Post the parcel\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
                let todos = vec![RawTodo {
                    uid: "t".into(),
                    ics: ics.into(),
                }];
                (
                    uid.to_string(),
                    Ok(TaskRead {
                        todos,
                        writable: true,
                    }),
                )
            })
            .collect();
        book.apply(reads, UTC, &Default::default(), |_| "local".into());
        book
    }

    #[test]
    fn a_notice_says_what_of_the_account_is_affected() {
        let calendar = source("work", Kind::Calendar, "acct");
        let list = source("chores", Kind::TaskList, "acct");
        let both = [calendar.clone(), list.clone()];
        let of = |sources: &[Source], book: &TaskBook| affected(sources, book)("acct");
        let what = |calendars, tasks| Some(Affected { calendars, tasks });
        assert_eq!(of(&both, &book(&[])), what(true, Lists::Missing));
        assert_eq!(of(&both, &book(&["chores"])), what(true, Lists::Saved));
        assert_eq!(of(&[calendar], &book(&[])), what(true, Lists::None));
        assert_eq!(of(&[list], &book(&[])), what(false, Lists::Missing));
        assert_eq!(of(&[], &book(&[])), None);
        let mut off = book(&[]);
        off.show = false;
        assert_eq!(of(&both, &off), what(true, Lists::None));
    }

    fn names(groups: &[Group<'_>]) -> Vec<(String, Vec<String>, Vec<String>)> {
        let uids = |l: &[&Source]| l.iter().map(|s| s.uid.clone()).collect();
        groups
            .iter()
            .map(|g| {
                (
                    g.account.to_string(),
                    uids(&g.calendars),
                    uids(&g.task_lists),
                )
            })
            .collect()
    }

    fn strings(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn each_account_lists_its_calendars_and_then_its_task_lists() {
        let sources = [
            source("system-task-list", Kind::TaskList, ""),
            source("personal", Kind::Calendar, ""),
            source("chores", Kind::TaskList, "acct"),
            source("work", Kind::Calendar, "acct"),
        ];
        // The empty built-in list is left out, as another list exists.
        assert_eq!(
            names(&groups(&sources, &book(&[]))),
            [
                ("".into(), strings(&["personal"]), strings(&[])),
                ("acct".into(), strings(&["work"]), strings(&["chores"])),
            ]
        );
        // With a task in it, or as the only list, it is listed.
        assert_eq!(
            names(&groups(&sources, &book(&["system-task-list"])))[0].2,
            strings(&["system-task-list"])
        );
        assert_eq!(
            names(&groups(&sources[..2], &book(&[])))[0].2,
            strings(&["system-task-list"])
        );
        // What could not be read may hold tasks.
        assert_eq!(
            names(&groups(&sources, &TaskBook::default()))[0].2,
            strings(&["system-task-list"])
        );
        // The other list takes no new task.
        let mut fixed = book(&[]);
        let read = TaskRead {
            todos: Vec::new(),
            writable: false,
        };
        let reads = vec![("chores".to_string(), Ok(read))];
        fixed.apply(reads, UTC, &Default::default(), |_| "local".into());
        assert_eq!(
            names(&groups(&sources, &fixed))[0].2,
            strings(&["system-task-list"])
        );
    }

    #[test]
    fn a_list_added_by_itself_stays_under_this_computer() {
        let mut own = source("own", Kind::Calendar, "");
        own.account_uid = "own".into();
        let all = [source("local", Kind::Calendar, ""), own];
        let book = TaskBook::default();
        let groups = groups(&all, &book);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].calendars.len(), 2);
    }
}
