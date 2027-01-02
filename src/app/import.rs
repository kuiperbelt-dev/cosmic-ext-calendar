//! Calendar files that are opened or dropped: read, asked about, added. Nothing is saved without Add.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use calendar_core::import::{self, Found, MAX_BYTES, MAX_EVENTS, Refused};
use chrono::Datelike;
use cosmic::app::Task;
use cosmic_ext_log::debug;
use cosmic_ext_parts::transfer::Given;
use eds_calendar::{Client, Source};

use super::{App, Message};
use crate::editing::{Back, Change};
use crate::fl;
use crate::task_io::{Done, Step};

/// How long the calendar service has to say whether an event is there.
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub enum ImportMsg {
    /// Files named on the command line or by another program.
    Open(Vec<PathBuf>),
    /// File > Open calendar file: ask for one.
    Choose,
    Chosen(Option<PathBuf>),
    /// Something dropped on the window.
    Dropped(Given),
    Read(Result<Found, Unread>),
    Calendar(usize),
    Check(usize, bool),
    /// Which events the calendar chosen holds already, for the question with this number.
    Here(u64, Vec<bool>),
    Add,
    Cancel,
}

/// Why a file was not read.
#[derive(Clone, Copy, Debug)]
pub enum Unread {
    /// The file could not be opened.
    File,
    Refused(Refused),
}

/// The question about what a file holds.
pub struct Import {
    pub found: Found,
    /// The boxes of the list.
    pub on: Vec<bool>,
    /// Events the calendar chosen holds already.
    pub here: Vec<bool>,
    /// The calendars that take events; empty until they are listed.
    pub calendars: Vec<Source>,
    pub names: Vec<String>,
    pub calendar: usize,
    /// Still asking the calendar what it holds.
    pub checking: bool,
    number: u64,
}

impl Import {
    /// The events that Add adds, by their place in the file.
    pub fn picked(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.found.items.len()).filter(|i| self.on[*i] && !self.here[*i])
    }
}

/// The write that adds the events of a file, until it is answered.
pub struct Adding {
    job: u64,
    source: Source,
    total: usize,
    day: chrono::NaiveDate,
    added: Arc<Mutex<Vec<String>>>,
}

/// The bytes of `paths`, refused when they are more than a calendar file may be.
fn bytes_of(paths: &[PathBuf]) -> Result<Vec<Vec<u8>>, Unread> {
    let mut files = Vec::new();
    let mut room = MAX_BYTES + 1;
    for path in paths {
        // A pipe or a device never ends.
        if !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
            return Err(Unread::File);
        }
        let mut bytes = Vec::new();
        let file = File::open(path).map_err(|_| Unread::File)?;
        file.take(room as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| Unread::File)?;
        room -= bytes.len();
        if room == 0 {
            return Err(Unread::Refused(Refused::TooLarge));
        }
        files.push(bytes);
    }
    Ok(files)
}

fn later(msg: ImportMsg) -> cosmic::Action<Message> {
    cosmic::Action::App(Message::Import(msg))
}

impl App {
    pub(super) fn on_import(&mut self, msg: ImportMsg) -> Task<Message> {
        match msg {
            ImportMsg::Open(paths) => {
                // Asked for from outside, so it comes before what is open here; a form closes with its Undo.
                let mut closed = Vec::new();
                if self.editor.is_some() {
                    closed.push(self.dismiss_editor());
                }
                if self.quick.is_some() {
                    closed.push(self.dismiss_quick());
                }
                closed.push(self.cancel_pending());
                self.dialog_open = false;
                closed.push(self.read_file(move || bytes_of(&paths)));
                return Task::batch(closed);
            }
            ImportMsg::Choose => {
                if self.blocked() {
                    return Task::none();
                }
                let title = fl!("import-choose");
                let kind = fl!("import-filter");
                return cosmic::task::future(async move {
                    use cosmic::dialog::file_chooser::{FileFilter, open};
                    let filter = FileFilter::new(&kind)
                        .mimetype("text/calendar")
                        .glob("*.ics");
                    let chosen = open::Dialog::new()
                        .title(title)
                        .filter(filter)
                        .open_file()
                        .await;
                    let path = chosen.ok().and_then(|r| r.url().to_file_path().ok());
                    later(ImportMsg::Chosen(path))
                });
            }
            ImportMsg::Chosen(Some(path)) => return self.read_file(move || bytes_of(&[path])),
            ImportMsg::Chosen(None) => {}
            ImportMsg::Dropped(given) => {
                if !self.blocked() {
                    return self.import_given(given);
                }
            }
            ImportMsg::Read(Ok(found)) => {
                self.error = None;
                self.model.selected = None;
                let n = found.items.len();
                // Only tasks: nothing to ask.
                if n == 0 {
                    self.error = Some(fl!("import-tasks-left", count = found.tasks));
                    return Task::none();
                }
                self.import = Some(Box::new(Import {
                    found,
                    on: vec![true; n],
                    here: vec![false; n],
                    calendars: Vec::new(),
                    names: Vec::new(),
                    calendar: 0,
                    checking: true,
                    number: 0,
                }));
                return self.import_calendars();
            }
            ImportMsg::Read(Err(why)) => {
                self.error = Some(match why {
                    Unread::File => fl!("import-unopened"),
                    Unread::Refused(Refused::Unreadable) => fl!("import-unreadable"),
                    Unread::Refused(Refused::TooLarge) => fl!("import-too-large"),
                    Unread::Refused(Refused::TooMany) => {
                        fl!("import-too-many", count = MAX_EVENTS)
                    }
                    Unread::Refused(Refused::Cancels) => fl!("import-cancels"),
                });
            }
            ImportMsg::Calendar(i) => {
                if let Some(import) = &mut self.import {
                    import.calendar = i;
                }
                return self.import_here();
            }
            ImportMsg::Check(i, on) => {
                if let Some(v) = self.import.as_mut().and_then(|m| m.on.get_mut(i)) {
                    *v = on;
                }
            }
            ImportMsg::Here(number, here) => {
                if let Some(import) = &mut self.import
                    && import.number == number
                {
                    import.here = here;
                    import.checking = false;
                }
            }
            ImportMsg::Add => return self.import_add(),
            ImportMsg::Cancel => self.import = None,
        }
        Task::none()
    }

    /// A calendar file or its contents, dropped.
    pub(super) fn import_given(&mut self, given: Given) -> Task<Message> {
        match given {
            Given::Own { bytes, .. } => self.read_file(move || Ok(vec![bytes])),
            Given::Files(paths) => self.read_file(move || bytes_of(&paths)),
            _ => {
                self.error = Some(fl!("import-unreadable"));
                Task::none()
            }
        }
    }

    fn read_file(
        &mut self,
        bytes: impl FnOnce() -> Result<Vec<Vec<u8>>, Unread> + Send + 'static,
    ) -> Task<Message> {
        let (zone, year) = (self.model.zone, self.model.today.year());
        cosmic::task::future(async move {
            let read = tokio::task::spawn_blocking(move || {
                let files = bytes()?;
                import::read(&files, zone, year).map_err(Unread::Refused)
            });
            later(ImportMsg::Read(read.await.unwrap_or(Err(Unread::File))))
        })
    }

    /// Fills in the calendars of the question once they are listed, with the usual one for new events chosen.
    pub(super) fn import_calendars(&mut self) -> Task<Message> {
        if !self.listed || self.import.as_ref().is_none_or(|i| !i.calendars.is_empty()) {
            return Task::none();
        }
        let calendars: Vec<Source> = self.model.writable_calendars().cloned().collect();
        let usual = self.model.default_calendar().map(|s| s.uid.clone());
        if calendars.is_empty() {
            self.import = None;
            self.error = Some(fl!("no-writable-calendar"));
            return Task::none();
        }
        let names = calendars.iter().map(|s| self.calendar_label(s)).collect();
        if let Some(import) = &mut self.import {
            let usual = calendars
                .iter()
                .position(|s| Some(&s.uid) == usual.as_ref());
            import.calendar = usual.unwrap_or(0);
            import.calendars = calendars;
            import.names = names;
        }
        self.import_here()
    }

    /// Asks the calendar chosen which of the events it holds already.
    fn import_here(&mut self) -> Task<Message> {
        self.previews += 1;
        let number = self.previews;
        let Some(import) = &mut self.import else {
            return Task::none();
        };
        let Some(source) = import.calendars.get(import.calendar).cloned() else {
            return Task::none();
        };
        import.number = number;
        import.checking = true;
        let uids: Vec<String> = import.found.items.iter().map(|i| i.uid.clone()).collect();
        cosmic::task::future(async move {
            let n = uids.len();
            let asked = tokio::task::spawn_blocking(move || {
                let client = Client::connect(None, TIMEOUT).ok()?;
                let holds = |uid: &String| {
                    let held = client.snapshot_event(&source, uid);
                    held.is_ok_and(|s| !s.components.is_empty())
                };
                Some(uids.iter().map(holds).collect())
            });
            let here = asked.await.ok().flatten();
            later(ImportMsg::Here(number, here.unwrap_or(vec![false; n])))
        })
    }

    fn import_add(&mut self) -> Task<Message> {
        if self
            .import
            .as_ref()
            .is_none_or(|i| i.checking || i.picked().next().is_none())
        {
            return Task::none();
        }
        let Some(import) = self.import.take() else {
            return Task::none();
        };
        let Some(source) = import.calendars.get(import.calendar).cloned() else {
            return Task::none();
        };
        let alert = self.new_alert();
        let picked: Vec<_> = import.picked().map(|i| &import.found.items[i]).collect();
        let day = picked[0].event.local_span(self.model.zone).0.date();
        let events: Vec<(String, Vec<String>)> = picked
            .iter()
            .map(|item| {
                let mut parts = item.parts.clone();
                if let Some(before) = alert.filter(|_| !item.event.all_day) {
                    parts
                        .iter_mut()
                        .for_each(|p| *p = import::with_alert(p, before, &item.event.summary));
                }
                (item.uid.clone(), parts)
            })
            .collect();
        let total = events.len();
        debug!("window", "adding {total} events from a file");
        self.used_calendar(&source.uid);
        let added = Arc::new(Mutex::new(Vec::new()));
        let job = self.send_steps(vec![Step::Import {
            source: source.clone(),
            events,
            added: added.clone(),
        }]);
        self.adding = Some(Adding {
            job,
            source,
            total,
            day,
            added,
        });
        Task::none()
    }

    /// After the write of a file's events: says how it went, offers Undo and goes to the first.
    pub(super) fn imported(&mut self, done: &Done) -> Task<Message> {
        let Some(adding) = self.adding.take_if(|a| a.job == done.id) else {
            return Task::none();
        };
        let count = adding.added.lock().map_or(0, |a| a.len());
        let failed = adding.total - count.min(adding.total);
        self.error = (failed > 0).then(|| fl!("import-failed", count = failed));
        if count == 0 {
            return Task::none();
        }
        let undo = self.offer_undo(
            Change::Imported(count),
            Back::Steps {
                job: adding.job,
                steps: vec![Step::Unimport {
                    source: adding.source,
                    added: adding.added,
                }],
                left: None,
                fields: None,
            },
        );
        self.navigate(|m| m.go_to(adding.day));
        Task::batch([undo, self.scroll_to_hours()])
    }
}
