//! Taking a task off the views when it is deleted.

use reminders_core::Task;

use super::{TaskBook, TaskKey};

impl TaskBook {
    /// What deleting the task takes: it, then every task under it, each after its parent. Empty for a list that
    /// cannot be changed.
    pub fn doomed(&self, key: &TaskKey) -> Vec<Task> {
        let writable = self.caps(&key.source).is_some_and(|c| c.writable);
        let Some(first) = self.get(key).filter(|_| writable) else {
            return Vec::new();
        };
        let mut out = vec![first.task.clone()];
        let mut at = 0;
        while at < out.len() {
            let parent = TaskKey {
                source: key.source.clone(),
                uid: out[at].uid.clone(),
            };
            for sub in self.subtasks(&parent) {
                // Two tasks that name each other as parent are one of each.
                if !out.iter().any(|t| t.uid == sub.uid) {
                    out.push(sub.clone());
                }
            }
            at += 1;
        }
        out
    }

    /// Takes a task off the views, ahead of the read that will confirm it.
    pub fn remove(&mut self, key: &TaskKey) {
        if let Some(list) = self.lists.get_mut(&key.source) {
            list.tasks.retain(|s| s.task.uid != key.uid);
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono_tz::America::New_York;
    use eds_calendar::{RawTodo, TaskRead};
    use reminders_core::Extras;

    use super::*;

    fn book(writable: bool) -> TaskBook {
        let todo = |uid: &str, body: &str| RawTodo {
            uid: uid.into(),
            ics: format!("BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY:{uid}\r\n{body}END:VTODO\r\n"),
        };
        let mut b = TaskBook::default();
        let read = TaskRead {
            todos: vec![
                todo("trip", ""),
                todo("pack", "RELATED-TO:trip\r\n"),
                todo("socks", "RELATED-TO:pack\r\n"),
                todo("tickets", "RELATED-TO:trip\r\n"),
                todo("other", ""),
            ],
            writable,
        };
        b.apply(
            vec![("list".into(), Ok(read))],
            New_York,
            &Extras::default(),
            |_| "local".into(),
        );
        b
    }

    fn key(uid: &str) -> TaskKey {
        TaskKey {
            source: "list".into(),
            uid: uid.into(),
        }
    }

    fn uids(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|t| t.uid.as_str()).collect()
    }

    #[test]
    fn a_task_goes_with_everything_under_it_and_is_first() {
        let doomed = book(true).doomed(&key("trip"));
        let mut under = uids(&doomed)[1..].to_vec();
        under.sort_unstable();
        assert_eq!(doomed[0].uid, "trip");
        assert_eq!(under, ["pack", "socks", "tickets"]);
        // A subtask follows its parent, so that putting them back in this order finds each parent there.
        let at = |uid| uids(&doomed).iter().position(|u| *u == uid).unwrap();
        assert!(at("pack") < at("socks"));
    }

    #[test]
    fn nothing_of_a_list_that_cannot_be_changed_goes() {
        assert!(book(false).doomed(&key("trip")).is_empty());
        assert!(book(true).doomed(&key("missing")).is_empty());
    }

    #[test]
    fn a_removed_task_is_off_the_views_at_once() {
        let mut b = book(true);
        b.remove(&key("other"));
        assert!(b.get(&key("other")).is_none());
        assert_eq!(b.count("list"), 4);
    }
}
