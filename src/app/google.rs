//! When the window asks Google Tasks for deadlines, and for which lists.

use std::sync::mpsc;

use calendar_core::google::Kept;
use calendar_core::tasks::is_google;
use cosmic::app::Task;
use eds_calendar::{Kind, Source, cache};

use super::{App, Message};
use crate::google::{Answer, Job};

/// What the window knows from Google, and the thread that asks.
pub struct Google {
    kept: Kept,
    jobs: mpsc::Sender<Job>,
    /// A question has not been answered yet.
    waiting: bool,
}

impl Google {
    pub fn new(jobs: mpsc::Sender<Job>) -> Google {
        Google {
            kept: crate::google::load(),
            jobs,
            waiting: false,
        }
    }

    pub fn kept(&self) -> &Kept {
        &self.kept
    }
}

/// An account with Google task lists, for Settings.
#[derive(Debug, PartialEq, Eq)]
pub struct Account {
    pub uid: String,
    pub name: String,
    pub on: bool,
}

fn google_lists(sources: &[Source]) -> impl Iterator<Item = &Source> {
    sources
        .iter()
        .filter(|s| s.kind == Kind::TaskList && s.enabled && is_google(&s.uid, &s.backend))
}

fn accounts(sources: &[Source], on: &[String]) -> Vec<Account> {
    let mut out: Vec<Account> = Vec::new();
    for s in google_lists(sources) {
        if out.iter().all(|a| a.uid != s.account_uid) {
            out.push(Account {
                uid: s.account_uid.clone(),
                name: s.account.clone(),
                on: on.contains(&s.account_uid),
            });
        }
    }
    out
}

/// The lists of the accounts that are switched on.
fn lists(sources: &[Source], on: &[String]) -> Vec<String> {
    google_lists(sources)
        .filter(|s| on.contains(&s.account_uid))
        .map(|s| s.uid.clone())
        .collect()
}

impl App {
    pub fn google_accounts(&self) -> Vec<Account> {
        accounts(self.model.sources(), &self.config.google_tasks)
    }

    fn google_lists(&self) -> Vec<String> {
        lists(self.model.sources(), &self.config.google_tasks)
    }

    /// Asks about the lists whose answer has grown old, and forgets those no longer wanted. `refresh` is a
    /// person's request. Does nothing before EDS has listed the sources.
    pub(super) fn ask_google(&mut self, refresh: bool) {
        if !self.listed || self.unavailable {
            return;
        }
        let lists = self.google_lists();
        if self.google.kept.keep_only(&lists) {
            self.show_google();
        }
        if self.google.waiting || !self.config.show_tasks {
            return;
        }
        let due = self.google.kept.due(&lists, cache::now(), refresh);
        if !due.is_empty() {
            self.google.waiting = self.google.jobs.send(Job::Ask(due)).is_ok();
        }
    }

    pub(super) fn on_google(&mut self, answers: Vec<Answer>) -> Task<Message> {
        self.google.waiting = false;
        // An account may have been switched off since.
        let lists = self.google_lists();
        for a in answers.into_iter().filter(|a| lists.contains(&a.list)) {
            self.google.kept.take(a.list, a.asked, a.tasks);
        }
        self.show_google();
        // One switched on since is asked about now.
        self.ask_google(false);
        Task::none()
    }

    /// Puts what is known on the views and keeps it for the next start.
    fn show_google(&mut self) {
        self.model.tasks.set_google(&self.google.kept);
        let _ = self.google.jobs.send(Job::Keep(self.google.kept.clone()));
        self.keep_copy();
    }

    pub(super) fn switch_google(&mut self, account: String, on: bool) {
        self.change_settings(|c| {
            c.google_tasks.retain(|a| *a != account);
            if on {
                c.google_tasks.push(account);
            }
        });
        self.ask_google(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(uid: &str, account: &str, kind: Kind, backend: &str) -> Source {
        Source {
            uid: uid.into(),
            kind,
            name: uid.into(),
            color: None,
            enabled: true,
            account: format!("{account}@example.test"),
            account_uid: account.into(),
            provider: "Google".into(),
            status: String::new(),
            needs_sign_in: false,
            backend: backend.into(),
            order: 0,
        }
    }

    #[test]
    fn only_google_lists_of_accounts_switched_on_are_asked_about() {
        let mut off = source("off", "b", Kind::TaskList, "gtasks");
        off.enabled = false;
        let sources = [
            source("a1", "a", Kind::TaskList, "gtasks"),
            source("a2", "a", Kind::TaskList, "gtasks"),
            source("calendar", "a", Kind::Calendar, "gtasks"),
            source("b1", "b", Kind::TaskList, "gtasks"),
            off,
            source("c1", "c", Kind::TaskList, "caldav"),
        ];
        assert!(lists(&sources, &[]).is_empty());
        assert_eq!(lists(&sources, &["b".into(), "c".into()]), ["b1"]);
        assert_eq!(lists(&sources, &["a".into()]), ["a1", "a2"]);
        let found = accounts(&sources, &["b".into()]);
        let said: Vec<_> = found.iter().map(|a| (a.name.as_str(), a.on)).collect();
        assert_eq!(said, [("a@example.test", false), ("b@example.test", true)]);
    }
}
