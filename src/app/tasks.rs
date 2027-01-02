//! What the window does with tasks and with the writes of [`crate::task_io`].

use std::time::Instant;

use calendar_core::tasks::TaskKey;
use chrono::NaiveDate;
use cosmic::app::Task as AppTask;
use cosmic_ext_log::{debug, error};
use eds_calendar::{Kind, Request, Source, TaskRead};
use reminders_core::is_entry;

use super::{App, Message};
use crate::editing::{Back, Change};
use crate::fl;
use crate::task_io::{Done, Job, Removed, Step};

#[derive(Clone, Debug)]
pub enum TaskMsg {
    /// Open the card of the task as listed on a day, or close the open one.
    Select(Option<(TaskKey, NaiveDate)>),
    Toggle(TaskKey),
    /// Open the menu of the task as listed on a day, or close the open one.
    Menu(Option<(TaskKey, NaiveDate)>),
    Delete(TaskKey),
    /// The row chosen in the card's Repeat dropdown.
    Repeat(TaskKey, usize),
    OpenReminders,
    OpenGoogle(TaskKey),
}

impl App {
    /// Asks for every task of the task lists.
    pub(super) fn read_tasks(&mut self) {
        let lists: Vec<Source> = self.model.task_lists().cloned().collect();
        self.model.tasks.asked(lists.iter().map(|s| s.uid.as_str()));
        if !lists.is_empty() {
            self.eds.send(Request::Tasks(lists));
        }
    }

    /// True when `uid` is a task list.
    pub(super) fn is_task_list(&self, uid: &str) -> bool {
        self.model
            .source(uid)
            .is_some_and(|s| s.kind == Kind::TaskList)
    }

    pub(super) fn apply_tasks(
        &mut self,
        reads: Vec<(String, Result<TaskRead, eds_calendar::Error>)>,
    ) {
        for (_, read) in &reads {
            if let Err(e) = read {
                debug!("window", "a task list could not be read: {e}");
            }
        }
        let backends: Vec<(String, String)> = self
            .model
            .task_lists()
            .map(|s| (s.uid.clone(), s.backend.clone()))
            .collect();
        let zone = self.model.zone;
        let extras = crate::reminders::extras();
        let read = self.model.tasks.apply(reads, zone, &extras, |uid| {
            backends
                .iter()
                .find(|(id, _)| id == uid)
                .map(|(_, b)| b.clone())
                .unwrap_or_default()
        });
        let saved = crate::reminders::follow_uids(&mut self.model.tasks, &read);
        self.report_extras(saved);
        self.follow_series();
    }

    /// Shows what another program kept since the tasks were read.
    pub(super) fn take_kept(&mut self) {
        let saved = crate::reminders::take_kept(&mut self.model.tasks);
        self.report_extras(saved);
    }

    /// Shows the followed series on the tasks, after a read or a change to what is kept here.
    pub(super) fn follow_series(&mut self) {
        let saved = crate::reminders::follow(&mut self.model.tasks);
        self.report_extras(saved);
    }

    pub(super) fn on_task(&mut self, msg: TaskMsg) -> AppTask<Message> {
        match msg {
            TaskMsg::Select(at) => {
                self.task_menu = None;
                if at.is_some() {
                    self.model.selected = None;
                    self.focus = None;
                    self.task_focus = at.clone();
                }
                self.task_selected = at;
            }
            TaskMsg::Toggle(key) => return self.toggle_task(&key),
            TaskMsg::Menu(at) => {
                if at.is_some() {
                    self.task_selected = None;
                    self.model.selected = None;
                    self.focus = None;
                    self.task_focus = at.clone();
                }
                self.task_menu = at;
            }
            TaskMsg::Delete(key) => return self.delete_task(&key),
            TaskMsg::Repeat(key, at) => self.set_task_repeat(&key, at),
            TaskMsg::OpenGoogle(key) => {
                self.task_selected = None;
                super::open_url(self.model.tasks.google_page(&key));
            }
            TaskMsg::OpenReminders => {
                self.task_selected = None;
                if !crate::applet::spawn_sibling("cosmic-ext-listastic") {
                    self.error = Some(fl!("reminders-missing"));
                }
            }
        }
        AppTask::none()
    }

    fn toggle_task(&mut self, key: &TaskKey) -> AppTask<Message> {
        let zone = self.model.zone;
        let Some(source) = self.model.source(&key.source).cloned() else {
            return AppTask::none();
        };
        let book = &mut self.model.tasks;
        let mut toggled = None;
        let saved = crate::reminders::change_extras(|x| {
            toggled = crate::task_ops::toggle(book, x, &source, key, zone);
        });
        let Some(t) = toggled else {
            self.report_extras(saved);
            return AppTask::none();
        };
        debug!(
            "window",
            "task {}",
            if t.completed { "checked" } else { "unchecked" }
        );
        self.task_checked = t.completed.then(|| (key.clone(), Instant::now()));
        // With nothing to write there is no job to hear of; no write is ever given this number.
        let job = match t.step {
            Some(step) => self.send_steps(vec![step]),
            None => u64::MAX,
        };
        self.report_extras(saved);
        self.follow_series();
        // Opening a task again is undone by checking it, so only checking off gets the bar.
        let caps = self.model.tasks.caps(&key.source);
        if caps.is_none() || !t.completed {
            // A bar over an older task change would put back what was just changed again.
            if matches!(&self.undo, Some(u) if matches!(u.back, Back::Steps { .. }) && !matches!(u.change, Change::TaskDeleted))
            {
                self.undo = None;
            }
            return AppTask::none();
        }
        let left = self.model.tasks.get(key);
        let left = left.map(|s| (key.clone(), Box::new(s.task.clone())));
        self.offer_undo(
            Change::Done,
            Back::Steps {
                job,
                steps: Vec::new(),
                left,
                fields: Some((Box::new(t.before.task), caps)),
            },
        )
    }

    /// Whether the task can be deleted: it is there, in a list that takes changes.
    pub(crate) fn can_delete(&self, key: &TaskKey) -> bool {
        !self.model.tasks.doomed(key).is_empty()
    }

    /// Deletes the task and its subtasks at once, with Undo in the bar.
    pub(super) fn delete_task(&mut self, key: &TaskKey) -> AppTask<Message> {
        if self.blocked() {
            return AppTask::none();
        }
        let zone = self.model.zone;
        let tasks = self.model.tasks.doomed(key);
        let (Some(source), Some(caps)) = (
            self.model.source(&key.source).cloned(),
            self.model.tasks.caps(&key.source),
        ) else {
            return AppTask::none();
        };
        if tasks.is_empty() {
            return AppTask::none();
        }
        self.task_selected = None;
        self.task_menu = None;
        self.task_focus = None;
        let kept = Box::new(crate::reminders::extras());
        for task in &tasks {
            self.model.tasks.remove(&TaskKey {
                source: key.source.clone(),
                uid: task.uid.clone(),
            });
        }
        debug!("window", "task deleted");
        let back = if is_entry(&key.uid) {
            let saved = crate::reminders::change_extras(|x| x.forget(&key.uid));
            self.report_extras(saved);
            self.follow_series();
            Back::Series {
                uid: key.uid.clone(),
                kept,
            }
        } else {
            let removed = Removed::default();
            let job = self.send_steps(vec![Step::DeleteTasks {
                source: source.clone(),
                tasks,
                kept: kept.clone(),
                caps,
                zone,
                removed: removed.clone(),
            }]);
            Back::Steps {
                job,
                steps: vec![Step::RestoreTasks {
                    source,
                    kept,
                    removed,
                }],
                left: None,
                fields: None,
            }
        };
        self.offer_undo(Change::TaskDeleted, back)
    }

    fn set_task_repeat(&mut self, key: &TaskKey, at: usize) {
        let (zone, today) = (self.model.zone, self.model.today);
        let Some(source) = self.model.source(&key.source).cloned() else {
            return;
        };
        // A row past the choices is the task's own rule, which choosing again leaves as it is.
        let Some(choice) = crate::task_ops::repeat_choices().into_iter().nth(at) else {
            return;
        };
        let book = &mut self.model.tasks;
        let mut step = None;
        let saved = crate::reminders::change_extras(|x| {
            step = crate::task_ops::set_repeat(book, x, &source, key, choice, today, zone);
        });
        self.report_extras(saved);
        let Some(step) = step else {
            return;
        };
        debug!("window", "task repeat set");
        // A bar over an older task change would put back what was just changed again.
        if matches!(&self.undo, Some(u) if matches!(u.back, Back::Steps { .. }) && !matches!(u.change, Change::TaskDeleted))
        {
            self.undo = None;
        }
        if let Some(step) = step {
            self.send_steps(vec![step]);
        }
        self.follow_series();
    }

    /// Sends writes to the task worker; returns the job's number.
    pub(super) fn send_steps(&mut self, steps: Vec<Step>) -> u64 {
        let id = self.next_write;
        self.next_write += 1;
        self.error = None;
        self.task_waiting.push(id);
        let lists = steps.iter().map(|s| s.list().to_string()).collect();
        self.model.tasks.writing(id, lists);
        if self.task_jobs.send(Job { id, steps }).is_err() {
            self.task_waiting.pop();
            self.model.tasks.wrote(id);
            self.error = Some(fl!("write-failed"));
        }
        id
    }

    /// Says so when the local task fields could not be saved.
    pub(super) fn report_extras(&mut self, saved: std::io::Result<()>) {
        if saved.is_err() {
            error!("save-failed", "the local task fields could not be saved");
            self.error = Some(fl!("write-failed"));
        }
    }

    pub(super) fn on_task_written(&mut self, done: Done) -> AppTask<Message> {
        self.task_waiting.retain(|w| *w != done.id);
        let written = self.model.tasks.wrote(done.id);
        // As after a write of the event worker, reads of events sent before this are of no use.
        if written.iter().any(|list| !self.is_task_list(list)) {
            self.model.drop_older();
        }
        if let Some(text) = crate::task_ops::failed_text(&done) {
            if matches!(&self.undo, Some(u) if matches!(u.back, Back::Steps { job, .. } if job == done.id))
            {
                self.undo = None;
            }
            self.error = Some(text);
        }
        let next = self.imported(&done);
        self.read(true);
        self.read_tasks();
        self.leave_if_settled();
        next
    }
}
