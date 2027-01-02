//! Quick add: the line, what it was read as, and the event or task it saves.

use calendar_core::edit::Form;
use calendar_core::format::{range_label, time_label};
use calendar_core::quick::{event_draft, task_text};
use calendar_core::tasks::TaskKey;
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use cosmic::app::Task as AppTask;
use cosmic::widget;
use eds_calendar::{Draft, Source, write};
use reminders_core::quick::match_lists;
use reminders_core::quick_event::{QuickEvent, parse_event};
use reminders_core::settings::Settings;
use reminders_core::{Caps, Due, Task, TaskList, ical, plan, store};

use super::{App, Message};
use crate::editing::Editor;
use crate::editing::{Back, Change};
use crate::fl;
use crate::task_io::Step;
use crate::view::style::{month_name, weekday_long};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickKind {
    Event,
    Task,
}

#[derive(Clone, Debug)]
pub enum QuickMsg {
    Text(String),
    Kind(QuickKind),
    Add,
    /// Go on in the event editor, filled with what was read.
    Details,
    Cancel,
    /// "Task" in the editor of a new event.
    FromEditor,
    /// The row of the alert's list that was picked.
    Alert(usize),
}

/// The open quick add box.
pub struct QuickBox {
    pub text: String,
    /// The switch, once it has been used; until then the words decide.
    pub chosen: Option<QuickKind>,
    pub input: widget::Id,
    /// The event's alert, once it has been changed here; until then new events' own.
    pub alert: Option<Option<chrono::Duration>>,
    /// Listastic's settings, for the list a task goes to.
    settings: Settings,
    /// The new event's editor the box came from: "Event" goes back to it, and a task without a date in its
    /// words is due at its start.
    pub from_editor: Option<Box<Editor>>,
}

/// What the line would save.
pub enum Saves {
    Event {
        source: Source,
        draft: Draft,
    },
    Task {
        source: Source,
        task: Box<Task>,
        caps: Caps,
    },
}

/// The line as read, for the box to show.
pub struct Reading {
    pub kind: QuickKind,
    /// The recognized parts, each a label and a value.
    pub rows: Vec<(String, String)>,
    /// A line about what the list cannot keep, or why nothing can be saved.
    pub note: Option<String>,
    /// None until there is a title and somewhere to save it.
    pub saves: Option<Saves>,
}

fn day_label(d: NaiveDate) -> String {
    fl!(
        "all-day-date",
        weekday = weekday_long(d.weekday()),
        month = month_name(d.month()),
        day = d.day()
    )
}

pub(crate) fn event_when(d: &Draft, h24: bool) -> String {
    if d.all_day {
        return fl!(
            "date-time",
            date = day_label(d.start.date()),
            time = fl!("all-day")
        );
    }
    let end = |t: NaiveDateTime| {
        if t.date() == d.start.date() {
            range_label(d.start.time(), t.time(), h24)
        } else {
            fl!(
                "all-day-range",
                first = time_label(d.start.time(), h24),
                last = fl!(
                    "date-time",
                    date = day_label(t.date()),
                    time = time_label(t.time(), h24)
                )
            )
        }
    };
    fl!(
        "date-time",
        date = day_label(d.start.date()),
        time = end(d.end)
    )
}

fn due_label(due: Due, h24: bool) -> String {
    match due.time() {
        Some(t) => fl!(
            "date-time",
            date = day_label(due.date()),
            time = time_label(t, h24)
        ),
        None => day_label(due.date()),
    }
}

impl App {
    pub(super) fn open_quick(&mut self) -> AppTask<Message> {
        if self.blocked() {
            return AppTask::none();
        }
        let input = widget::Id::new("calendar-quick");
        self.model.selected = None;
        self.quick = Some(QuickBox {
            text: String::new(),
            chosen: None,
            alert: None,
            input: input.clone(),
            settings: crate::reminders::settings(),
            from_editor: None,
        });
        widget::text_input::focus(input)
    }

    /// The task lists as `reminders_core` names them.
    fn task_list_choices(&self) -> Vec<TaskList> {
        self.model
            .task_lists()
            .map(|s| TaskList {
                id: s.uid.clone(),
                name: s.name.clone(),
                color: s.color.clone(),
                account: s.account.clone(),
                caps: self
                    .model
                    .tasks
                    .caps(&s.uid)
                    .unwrap_or_else(|| Caps::for_backend(&s.backend, true)),
                sections: Vec::new(),
            })
            .collect()
    }

    /// The alert quick add's event gets when it has a time.
    pub fn quick_alert(&self) -> Option<chrono::Duration> {
        let changed = self.quick.as_ref().and_then(|q| q.alert);
        changed.unwrap_or_else(|| self.new_alert())
    }

    pub fn reading(&self) -> Option<Reading> {
        let quick = self.quick.as_ref()?;
        let as_task = task_text(&quick.text);
        let kind = quick.chosen.unwrap_or(if as_task.is_some() {
            QuickKind::Task
        } else {
            QuickKind::Event
        });
        let text = match kind {
            QuickKind::Task => as_task.unwrap_or(&quick.text),
            QuickKind::Event => &quick.text,
        };
        let now = self.model.now;
        Some(match kind {
            QuickKind::Event => self.event_reading(&parse_event(text, now)),
            QuickKind::Task => {
                let preset = quick
                    .from_editor
                    .as_ref()
                    .and_then(|e| e.form.start_parts())
                    .map(|(day, time)| match time {
                        Some(t) => Due::DateTime(day.and_time(t)),
                        None => Due::Date(day),
                    });
                self.task_reading(text, &quick.settings, preset)
            }
        })
    }

    fn event_reading(&self, q: &QuickEvent) -> Reading {
        let writable: Vec<&Source> = self.model.writable_calendars().collect();
        let names: Vec<String> = writable.iter().map(|s| s.name.clone()).collect();
        let source = match &q.list {
            Some(typed) => match_lists(typed, &names).first().map(|i| writable[*i]),
            None => self.model.default_calendar(),
        };
        let draft = event_draft(
            q,
            self.new_event_start(),
            self.model.zone,
            self.quick_alert(),
        );
        let mut rows = Vec::new();
        if !q.title.is_empty() {
            rows.push((fl!("quick-title"), q.title.clone()));
        }
        rows.push((fl!("quick-when"), event_when(&draft, self.clock24)));
        if let Some(place) = &q.place {
            rows.push((fl!("editor-location"), place.clone()));
        }
        if let Some(rule) = draft.repeat.rrule() {
            let name = crate::view::repeat::say(&rule, draft.start.date(), draft.zone);
            rows.push((fl!("editor-repeat"), name));
        }
        if let Some(s) = source {
            rows.push((fl!("editor-calendar"), self.calendar_label(s)));
        }
        let note = source.is_none().then(|| match &q.list {
            Some(typed) => fl!("quick-no-calendar", name = typed.as_str()),
            None => fl!("no-writable-calendar"),
        });
        let saves = source
            .filter(|_| !q.title.is_empty())
            .map(|source| Saves::Event {
                source: source.clone(),
                draft,
            });
        Reading {
            kind: QuickKind::Event,
            rows,
            note,
            saves,
        }
    }

    fn task_reading(&self, text: &str, settings: &Settings, preset: Option<Due>) -> Reading {
        let lists = self.task_list_choices();
        let line = text.lines().next().unwrap_or("");
        let planned = plan::plan(line, self.model.now, &lists, settings, None)
            .into_iter()
            .next();
        let mut rows = Vec::new();
        let (mut note, mut saves) = (None, None);
        if let Some(mut p) = planned {
            p.q.due = p.q.due.or(preset);
            let q = &p.q;
            if !q.title.is_empty() {
                rows.push((fl!("quick-title"), q.title.clone()));
            }
            if let Some(due) = q.due {
                rows.push((fl!("quick-due"), due_label(due, self.clock24)));
            }
            if let Some(r) = &q.repeat {
                let day = q.due.map_or(self.model.now.date(), |d| d.date());
                let name = crate::view::repeat::say(r.rrule(), day, self.model.zone);
                rows.push((fl!("editor-repeat"), name));
            }
            if !q.priority.marks().is_empty() {
                rows.push((fl!("quick-priority"), q.priority.marks().to_string()));
            }
            match p.list {
                Some(list) => {
                    rows.push((fl!("quick-list"), list.name.clone()));
                    let task = plan::reminders(q, &list.id).remove(0);
                    let lost = list.caps.cannot_keep(&task);
                    if lost.contains(&"time") {
                        note = Some(fl!("quick-date-only", list = list.name.as_str()));
                    }
                    if let Some(source) = self.model.source(&list.id)
                        && !q.title.is_empty()
                    {
                        saves = Some(Saves::Task {
                            source: source.clone(),
                            task: Box::new(task),
                            caps: list.caps,
                        });
                    }
                }
                None => {
                    note = Some(match &q.list {
                        Some(typed) => fl!("quick-no-list", name = typed.as_str()),
                        None => fl!("quick-no-lists"),
                    });
                }
            }
        }
        Reading {
            kind: QuickKind::Task,
            rows,
            note,
            saves,
        }
    }

    pub(super) fn on_quick(&mut self, msg: QuickMsg) -> AppTask<Message> {
        match msg {
            QuickMsg::Text(t) => {
                if let Some(q) = &mut self.quick {
                    q.text = t;
                }
            }
            QuickMsg::FromEditor => {
                let Some(editor) = self.editor.take_if(|e| e.entry.is_none()) else {
                    return AppTask::none();
                };
                let focus = self.open_quick();
                if let Some(q) = &mut self.quick {
                    q.text.clone_from(&editor.form.title);
                    q.chosen = Some(QuickKind::Task);
                    q.from_editor = Some(Box::new(editor));
                }
                return focus;
            }
            QuickMsg::Kind(QuickKind::Event)
                if self.quick.as_ref().is_some_and(|q| q.from_editor.is_some()) =>
            {
                if let Some(q) = self.quick.take()
                    && let Some(mut editor) = q.from_editor
                {
                    editor.form.title = q.text;
                    let title = editor.title_id.clone();
                    self.editor = Some(*editor);
                    return widget::text_input::focus(title);
                }
            }
            QuickMsg::Kind(k) => {
                if let Some(q) = &mut self.quick {
                    q.chosen = Some(k);
                    return widget::text_input::focus(q.input.clone());
                }
            }
            QuickMsg::Alert(i) => {
                if let Some(q) = &mut self.quick {
                    q.alert = Some(alert_choices().get(i).copied().flatten());
                }
            }
            QuickMsg::Add => return self.quick_add(),
            QuickMsg::Details => {
                if let Some(Reading {
                    saves: Some(Saves::Event { source, draft }),
                    ..
                }) = self.reading()
                {
                    self.quick = None;
                    let mut form = form_of(&source, &draft, self.clock24);
                    form.offer_alert(self.quick_alert());
                    let task = self.open_editor(form, None);
                    // The form holds what was typed into the line.
                    if let Some(ed) = &mut self.editor {
                        ed.opened = None;
                    }
                    return task;
                }
            }
            QuickMsg::Cancel => return self.dismiss_quick(),
        }
        AppTask::none()
    }

    fn quick_add(&mut self) -> AppTask<Message> {
        let Some(saves) = self.reading().and_then(|r| r.saves) else {
            return AppTask::none();
        };
        self.quick = None;
        match saves {
            Saves::Event { source, draft } => {
                self.used_calendar(&source.uid);
                self.say_unheard(draft.alarms.is_some());
                let now = chrono::Utc::now();
                let component = write::new_component(&draft, &write::new_uid(now), now);
                let back = Step::RemoveEvent {
                    source: source.clone(),
                    component: component.clone(),
                };
                let day = self.off_view(draft.start.date());
                let job = self.send_steps(vec![Step::CreateEvent { source, component }]);
                self.offer_undo(
                    Change::Added(day),
                    Back::Steps {
                        job,
                        steps: vec![back],
                        left: None,
                        fields: None,
                    },
                )
            }
            Saves::Task { source, task, caps } => {
                let task = store::stamped(&task);
                self.say_unheard(task.notify.is_some());
                let mut kept = None;
                let saved =
                    crate::reminders::change_extras(|x| kept = Some(x.strip_new(&task, &caps)));
                let Some(kept) = kept else {
                    self.report_extras(saved);
                    return AppTask::none();
                };
                let ics = ical::write_todo_in(&kept, &self.model.zone);
                let key = TaskKey {
                    source: source.uid.clone(),
                    uid: task.uid.clone(),
                };
                let back = Step::RemoveTask {
                    source: source.clone(),
                    task: Box::new(kept.clone()),
                    zone: self.model.zone,
                };
                let day = task.due.and_then(|d| self.off_view(d.date()));
                let list = source.uid.clone();
                let job = self.send_steps(vec![Step::CreateTask { source, ics }]);
                self.report_extras(saved);
                // Made offline, it gets another UID later, and Calendar may be closed before its list is read.
                if !caps.repeat {
                    let mut tasks = self.model.tasks.without_repeat(&list).unwrap_or_default();
                    tasks.push(task.clone());
                    let noted = crate::reminders::note(&list, &tasks);
                    self.report_extras(noted);
                }
                self.offer_undo(
                    Change::Added(day),
                    Back::Steps {
                        job,
                        steps: vec![back],
                        left: Some((key, Box::new(kept))),
                        fields: Some((Box::new(task), None)),
                    },
                )
            }
        }
    }
}

/// The rows of a list that picks the alert of new events: none, or a time before the start.
pub fn alert_choices() -> Vec<Option<chrono::Duration>> {
    let offered = calendar_core::alerts::presets(false);
    std::iter::once(None)
        .chain(offered.into_iter().map(Some))
        .collect()
}

/// The editor's fields for a draft that has not been written.
pub(super) fn form_of(source: &Source, d: &Draft, h24: bool) -> Form {
    let mut form = Form::new_span(d.start, d.end, source.uid.clone(), h24);
    form.title.clone_from(&d.summary);
    form.location.clone_from(&d.location);
    form.repeat = d.repeat.clone();
    if d.all_day {
        form.all_day = true;
        // The form names the last day, the draft the day after it.
        form.end_date = d
            .end
            .date()
            .pred_opt()
            .unwrap_or(d.start.date())
            .to_string();
    }
    form
}
