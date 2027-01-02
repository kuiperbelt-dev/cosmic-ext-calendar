//! Events dragged out to other programs, and text dropped on a day.

use calendar_core::edit::DEFAULT_LENGTH;
use calendar_core::format::time_label;
use calendar_core::quick::event_draft;
use calendar_core::{Entry, share};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use cosmic::app::Task;
use cosmic_ext_log::{debug, warning};
use cosmic_ext_parts::transfer::{Given, Load, portal_key};
use eds_calendar::{Client, Source};
use reminders_core::Due;
use reminders_core::quick_event::parse_event;
use std::io;
use std::path::PathBuf;

use super::{App, Message, form_of};
use crate::editing::DragKind;
use crate::fl;

/// How long the calendar service has to hand over an event that is being dragged.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// How long the file of a dragged event stays, since some programs read it late.
const KEPT: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
/// The longest title and notes made from dropped text, in characters.
const TITLE: usize = 1000;
const NOTES: usize = 10_000;

/// A format only a drag out of this window offers, so that it is not taken back in.
pub const OWN_DRAG: &str = "application/x-kuiperbelt-calendar-drag";

/// Where in the views something was dropped.
#[derive(Clone, Copy, Debug)]
pub enum DropAt {
    /// A day of Month: the time a new event there starts at.
    Day(NaiveDate),
    /// The all-day row of a day.
    AllDay(NaiveDate),
    /// A place in a day column, by its quarter hour.
    Quarter(NaiveDate, u32),
}

impl App {
    /// What the event being dragged takes along when it leaves the window.
    pub fn drag_load(&self) -> Option<Load> {
        let drag = self.drag.as_ref().filter(|d| d.kind != DragKind::Resize)?;
        let (key, load) = self.given.as_ref()?;
        (*key == drag.key).then(|| load.clone())
    }

    /// Reads the stored event and writes its file, so both are there when the pointer leaves the window.
    pub(super) fn read_for_drag(&mut self) -> Task<Message> {
        self.given = None;
        let Some((key, entry)) = self.drag.as_ref().and_then(|d| {
            let e = self.model.entries().iter().find(|e| e.key == d.key)?;
            (d.kind != DragKind::Resize).then(|| (d.key.clone(), e))
        }) else {
            return Task::none();
        };
        let Some(source) = self.model.source(&key.source).cloned() else {
            return Task::none();
        };
        let title = crate::view::popover::title_of(entry);
        let line = fl!(
            "copied-line",
            title = title.as_str(),
            when = self.when_line(entry)
        );
        let uid = key.uid.clone();
        let read = async move {
            let made =
                tokio::task::spawn_blocking(move || given_event(&source, &uid, &title)).await;
            made.ok().flatten().map(|made| (made, line))
        };
        cosmic::iced::Task::future(read).then(move |read| {
            let Some(((file, ics, title), line)) = read else {
                return Task::none();
            };
            let key = key.clone();
            portal_key(vec![file.clone()]).map(move |portal| {
                let load = Load::new(title.clone())
                    .own("text/calendar", ics.clone())
                    .own(OWN_DRAG, b"1".to_vec())
                    .named_file(&file)
                    .files(std::slice::from_ref(&file))
                    .portal(portal)
                    .text(line.clone());
                cosmic::Action::App(Message::GiveRead(key.clone(), load))
            })
        })
    }

    /// `Dec 21, 9:00 AM`, with the year when it is another one.
    fn when_line(&self, e: &Entry) -> String {
        let d = e.start.date();
        let month = calendar_core::names::month_short(d.month());
        let day = d.day().to_string();
        let date = if d.year() == self.model.today.year() {
            fl!("short-date", month = month, day = day)
        } else {
            let year = d.year().to_string();
            fl!("short-date-year", month = month, day = day, year = year)
        };
        if e.event.all_day {
            return date;
        }
        // With the minutes also on the hour, as the other apps write it.
        let time = if self.clock24 {
            time_label(e.start.time(), true)
        } else {
            e.start.format("%-I:%M %p").to_string()
        };
        fl!("date-time", date = date, time = time)
    }

    /// A drop on a day opens the editor on a new event with the text as its title. A time written in the text is
    /// read and taken out of the title; the day is the one it was dropped on.
    pub(super) fn dropped(&mut self, at: DropAt, given: Given) -> Task<Message> {
        if self.blocked() {
            return Task::none();
        }
        let Given::Text(text) = given else {
            return self.import_given(given);
        };
        let text = text.trim().replace("\r\n", "\n");
        let line = text.lines().next().unwrap_or("").trim();
        if line.is_empty() {
            return Task::none();
        }
        let Some(source) = self.model.default_calendar().cloned() else {
            if self.loaded {
                self.error = Some(fl!("no-writable-calendar"));
            }
            return Task::none();
        };
        let (day, start) = match at {
            DropAt::Day(day) => (day, self.start_on(day)),
            DropAt::AllDay(day) => (day, day.and_time(NaiveTime::MIN)),
            DropAt::Quarter(day, q) => (
                day,
                day.and_time(NaiveTime::MIN) + Duration::minutes(15 * i64::from(q)),
            ),
        };
        let mut read = parse_event(line, self.model.now);
        match read.start {
            Some(Due::DateTime(typed)) if !read.title.is_empty() => {
                let length = read.end.map_or(DEFAULT_LENGTH, |end| end - typed);
                let start = day.and_time(typed.time());
                read.start = Some(Due::DateTime(start));
                read.end = Some(start + length);
            }
            _ => {
                read.title = line.to_string();
                read.place = None;
                read.repeat = None;
                read.end = None;
                read.start = match at {
                    DropAt::AllDay(_) => Some(Due::Date(day)),
                    _ => Some(Due::DateTime(start)),
                };
            }
        }
        read.title = read.title.chars().take(TITLE).collect();
        let draft = event_draft(&read, start, self.model.zone, None);
        let mut form = form_of(&source, &draft, self.clock24);
        if text.lines().count() > 1 {
            form.notes = text.chars().take(NOTES).collect();
        }
        form.offer_alert(self.new_alert());
        debug!("window", "event started from dropped text");
        let task = self.open_editor(form, None);
        // The form holds what was dropped, so closing it asks first.
        if let Some(ed) = &mut self.editor {
            ed.opened = None;
        }
        task
    }
}

/// The stored event `uid` of `source` as a calendar file: where it was written, its bytes and its title.
fn given_event(source: &Source, uid: &str, title: &str) -> Option<(PathBuf, Vec<u8>, String)> {
    let client = Client::connect(None, READ_TIMEOUT).ok()?;
    let stored = client.snapshot_event(source, uid).ok()?;
    let ics = share::calendar_file(&stored.components)?.into_bytes();
    let name = share::file_name(title, &fl!("quick-event"));
    match write_file(&name, &ics) {
        Ok(file) => Some((file, ics, title.to_string())),
        Err(e) => {
            warning!(
                "drag-file",
                "The dragged event's file was not written: {}",
                e.kind()
            );
            None
        }
    }
}

/// Writes the file in a folder of its own under the cache, and removes the folders of earlier days.
fn write_file(name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;

    let dir = eds_calendar::cache::dir(crate::APP_ID)
        .ok_or(io::ErrorKind::NotFound)?
        .join("dragged");
    let old = |d: &std::fs::DirEntry| {
        let changed = d.metadata().and_then(|m| m.modified());
        changed.is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEPT))
    };
    for folder in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if old(&folder) {
            let _ = std::fs::remove_dir_all(folder.path());
        }
    }
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    let folder = dir.join(now.as_nanos().to_string());
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    let file = folder.join(name);
    std::fs::write(&file, bytes)?;
    Ok(file)
}
