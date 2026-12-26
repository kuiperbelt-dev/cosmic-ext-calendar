//! What Google Tasks says about a task that EDS does not pass on: its deadline and its page on the web. This is the
//! reading and the rules; `google.rs` of the app does the asking.
//!
//! The Tasks API (v1, tasks.list) gives `deadline.date` as year, month and day, and `webViewLink`. EDS names a task
//! list's source `gtasks::<list id>` in the key `Identity` of `[Resource]`, and gives a task Google's id as its UID.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use eds_calendar::RawSource;
use eds_calendar::source::key_value;
use serde::{Deserialize, Serialize};

/// Google Tasks in the browser, for a task without a page of its own here.
pub const PAGE: &str = "https://tasks.google.com/";

/// How long an answer counts as new, in seconds.
const NEW: i64 = 60 * 60;
/// How long after a try that got no answer, such as without a network.
const AGAIN: i64 = 15 * 60;
/// How long after Google or Online Accounts said no.
const REFUSED: i64 = 6 * 60 * 60;
/// The least time between two questions, also when a person asks to refresh.
const LEAST: i64 = 60;

/// What is known of one task.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extra {
    pub deadline: Option<NaiveDate>,
    pub link: Option<String>,
}

/// By task UID.
pub type Extras = BTreeMap<String, Extra>;

/// How the last question about a list went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Answered,
    /// Nobody answered; it can pass on its own.
    Silent,
    Refused,
}

/// What is kept of one list, also between runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    /// When it was last asked for, in seconds since 1970.
    pub asked: i64,
    pub outcome: Outcome,
    pub tasks: Extras,
}

/// By the UID of the list's source.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub lists: BTreeMap<String, List>,
}

impl Kept {
    /// Which of `lists` to ask for at `now`. `refresh` is a person's request.
    pub fn due(&self, lists: &[String], now: i64, refresh: bool) -> Vec<String> {
        let due = |uid: &String| {
            let Some(list) = self.lists.get(uid) else {
                return true;
            };
            let wait = match list.outcome {
                _ if refresh => LEAST,
                Outcome::Answered => NEW,
                Outcome::Silent => AGAIN,
                Outcome::Refused => REFUSED,
            };
            // A clock that was set back asks at once.
            !(0..wait).contains(&(now - list.asked))
        };
        lists.iter().filter(|l| due(l)).cloned().collect()
    }

    /// Takes the answer for a list. Without one, what was known stays.
    pub fn take(&mut self, uid: String, asked: i64, answer: Result<Extras, Outcome>) {
        let (outcome, tasks) = match answer {
            Ok(tasks) => (Outcome::Answered, tasks),
            Err(outcome) => {
                let before = self.lists.remove(&uid);
                (outcome, before.map(|l| l.tasks).unwrap_or_default())
            }
        };
        self.lists.insert(
            uid,
            List {
                asked,
                outcome,
                tasks,
            },
        );
    }

    /// Forgets every list that is not among `lists`. True when there was one.
    pub fn keep_only(&mut self, lists: &[String]) -> bool {
        let before = self.lists.len();
        self.lists.retain(|uid, _| lists.contains(uid));
        self.lists.len() != before
    }
}

/// Where a list is at Google.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The account's id in Online Accounts.
    pub account: String,
    pub list: String,
}

/// The place of the source `uid`; None for a list that is not Google's or not of an Online Accounts account.
pub fn place(sources: &[RawSource], uid: &str) -> Option<Place> {
    let find = |uid: &str| sources.iter().find(|s| s.uid == uid);
    let source = find(uid)?;
    let list = key_value(&source.data, "Resource", "Identity")?
        .strip_prefix("gtasks::")
        .filter(|id| !id.is_empty())?;
    let mut at = source;
    let mut seen = BTreeSet::new();
    while seen.insert(&at.uid) {
        if let Some(id) = key_value(&at.data, "GNOME Online Accounts", "AccountId") {
            return Some(Place {
                account: id.to_string(),
                list: list.to_string(),
            });
        }
        at = find(key_value(&at.data, "Data Source", "Parent")?)?;
    }
    None
}

/// `text` as one part of an address's path or as a value in its query.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b.into());
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The address, under `base`, of one page of a list's open tasks. It asks for nothing that is not used.
pub fn address(base: &str, list: &str, page: Option<&str>) -> String {
    let mut out = format!(
        "{base}/tasks/v1/lists/{}/tasks?maxResults=100&showCompleted=false&showAssigned=true\
         &fields=nextPageToken,items(id,deadline,webViewLink)",
        escaped(list)
    );
    if let Some(page) = page {
        out.push_str("&pageToken=");
        out.push_str(&escaped(page));
    }
    out
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    next_page_token: Option<String>,
    #[serde(default)]
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    deadline: Option<Deadline>,
    web_view_link: Option<String>,
}

#[derive(Deserialize)]
struct Deadline {
    date: Option<Date>,
}

/// Google leaves out a part that is not set.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Date {
    year: i32,
    month: u32,
    day: u32,
}

/// The tasks of one page and the token of the next one; None for a text that is no such page.
pub fn read_page(text: &str) -> Option<(Extras, Option<String>)> {
    let page: Page = serde_json::from_str(text).ok()?;
    let tasks = page
        .items
        .into_iter()
        .map(|i| {
            let date = i.deadline.and_then(|d| d.date);
            let extra = Extra {
                // A date without a year is no day.
                deadline: date
                    .filter(|d| d.year > 0)
                    .and_then(|d| NaiveDate::from_ymd_opt(d.year, d.month, d.day)),
                link: i.web_view_link.filter(|l| is_google_page(l)),
            };
            (i.id, extra)
        })
        .collect();
    Some((tasks, page.next_page_token.filter(|t| !t.is_empty())))
}

/// Whether a link leads to a Google page, by its host.
fn is_google_page(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.strip_suffix(".google.com").is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, d).unwrap()
    }

    #[test]
    fn a_page_gives_deadlines_links_and_the_next_page() {
        let (tasks, next) = read_page(
            r#"{"nextPageToken": "p2", "items": [
                {"id": "a", "deadline": {"date": {"year": 2027, "month": 3, "day": 12}},
                 "webViewLink": "https://tasks.google.com/task/a?sa=6"},
                {"id": "b", "title": "not asked for"},
                {"id": "c", "deadline": {}},
                {"id": "d", "deadline": {"date": {"month": 3, "day": 12}}},
                {"id": "e", "deadline": {"date": {"year": 2027, "month": 2, "day": 30}}}]}"#,
        )
        .unwrap();
        assert_eq!(next.as_deref(), Some("p2"));
        assert_eq!(tasks["a"].deadline, Some(date(12)));
        assert_eq!(
            tasks["a"].link.as_deref(),
            Some("https://tasks.google.com/task/a?sa=6")
        );
        for id in ["b", "c", "d", "e"] {
            assert_eq!(tasks[id], Extra::default(), "{id}");
        }
        assert_eq!(read_page("{}"), Some((Extras::new(), None)));
        assert_eq!(read_page("<html>Sign in</html>"), None);
    }

    #[test]
    fn only_a_google_page_is_a_link() {
        for good in [
            "https://tasks.google.com/task/x",
            "https://tasks.google.com",
            "https://tasks.google.com?sa=6",
            "https://tasks.google.com#a",
        ] {
            assert!(is_google_page(good), "{good}");
        }
        for bad in [
            "http://tasks.google.com/task/x",
            "https://google.com.example.test/",
            "https://example.test/.google.com",
            "https://example.test?.google.com",
            "https://example.test#.google.com",
            "https://user@tasks.google.com/",
            "https://example.test\\.google.com",
            "https://.google.com/",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!is_google_page(bad), "{bad}");
        }
    }

    #[test]
    fn a_link_to_another_site_is_left_out_of_a_page() {
        let page = r#"{"items": [{"id": "a", "webViewLink": "https://example.test/task/a"}]}"#;
        let (tasks, _) = read_page(page).unwrap();
        assert_eq!(tasks["a"].link, None);
    }

    #[test]
    fn an_address_asks_for_open_tasks_and_escapes_what_it_is_given() {
        assert_eq!(
            address("https://t.test", "a/b?c", None),
            "https://t.test/tasks/v1/lists/a%2Fb%3Fc/tasks?maxResults=100&showCompleted=false\
             &showAssigned=true&fields=nextPageToken,items(id,deadline,webViewLink)"
        );
        assert!(address("https://t.test", "l", Some("x&y=")).ends_with("&pageToken=x%26y%3D"));
    }

    fn source(uid: &str, data: &str) -> RawSource {
        RawSource {
            uid: uid.into(),
            data: data.into(),
            status: String::new(),
        }
    }

    #[test]
    fn a_lists_place_is_its_own_id_and_its_accounts() {
        let sources = [
            source(
                "acct",
                "[Data Source]\nDisplayName=x\n[GNOME Online Accounts]\nAccountId=account_1\n",
            ),
            source("mid", "[Data Source]\nParent=acct\n"),
            source(
                "list",
                "[Data Source]\nParent=mid\n[Resource]\nIdentity=gtasks::MTIz\n",
            ),
            source(
                "calendar",
                "[Data Source]\nParent=acct\n[Resource]\nIdentity=https://x.test/\n",
            ),
            source(
                "unnamed",
                "[Data Source]\nParent=acct\n[Resource]\nIdentity=gtasks::\n",
            ),
            source("alone", "[Data Source]\n[Resource]\nIdentity=gtasks::1\n"),
            source(
                "loop",
                "[Data Source]\nParent=loop\n[Resource]\nIdentity=gtasks::1\n",
            ),
        ];
        assert_eq!(
            place(&sources, "list"),
            Some(Place {
                account: "account_1".into(),
                list: "MTIz".into()
            })
        );
        for uid in ["calendar", "unnamed", "alone", "loop", "gone"] {
            assert_eq!(place(&sources, uid), None, "{uid}");
        }
    }

    #[test]
    fn a_list_is_asked_for_again_after_an_hour_and_later_when_refused() {
        let lists = ["a".to_string()];
        let asks = |k: &Kept, now, refresh| !k.due(&lists, now, refresh).is_empty();
        let mut k = Kept::default();
        assert!(asks(&k, 1000, false));
        for (answer, wait) in [
            (Ok(Extras::new()), 3600),
            (Err(Outcome::Silent), 900),
            (Err(Outcome::Refused), 21600),
        ] {
            k.take("a".into(), 1000, answer);
            assert!(!asks(&k, 1000 + wait - 1, false), "{wait}");
            assert!(asks(&k, 1000 + wait, false), "{wait}");
            // A refresh does not wait, but for a minute.
            assert!(!asks(&k, 1059, true), "{wait}");
            assert!(asks(&k, 1060, true), "{wait}");
            assert!(asks(&k, 999, false), "{wait}");
        }
    }

    #[test]
    fn a_question_without_an_answer_keeps_what_was_known() {
        let known: Extras = [(
            "t".to_string(),
            Extra {
                deadline: Some(date(12)),
                link: None,
            },
        )]
        .into();
        let mut k = Kept::default();
        k.take("a".into(), 1, Ok(known.clone()));
        k.take("a".into(), 2, Err(Outcome::Silent));
        assert_eq!(k.lists["a"].tasks, known);
        k.take("a".into(), 3, Ok(Extras::new()));
        assert!(k.lists["a"].tasks.is_empty());
        assert!(!k.keep_only(&["a".to_string()]));
        assert!(k.keep_only(&["b".to_string()]));
        assert!(k.lists.is_empty());
    }
}
