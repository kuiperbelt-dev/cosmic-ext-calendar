//! The copy on disk of what the window last showed, so a start has something to draw before EDS answers.
//! It holds sources, the events of the dates around today and the dated tasks among them. A copy that cannot
//! be used is as good as none.

use std::fs;
use std::io;
use std::path::Path;

use chrono::NaiveDate;
use eds_calendar::{Event, RawTodo, Source, cache};
use serde::{Deserialize, Serialize};

/// Changes with what the file holds; a copy of another number is ignored.
pub const FORMAT: u32 = 1;
pub use eds_calendar::cache::MAX_AGE_SECS;
const NAME: &str = "shown.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub format: u32,
    /// When it was taken, in seconds since 1970.
    pub saved: i64,
    /// The days [from, to) the events cover.
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub sources: Vec<Source>,
    pub calendars: Vec<CalendarCopy>,
    pub lists: Vec<ListCopy>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalendarCopy {
    pub uid: String,
    pub writable: bool,
    pub address: String,
    pub sends_invitations: bool,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListCopy {
    pub uid: String,
    pub todos: Vec<RawTodo>,
}

/// The copy in `dir`, if there is one of this format taken no longer than [`MAX_AGE_SECS`] before `now`.
pub fn load(dir: &Path, now: i64) -> Option<Snapshot> {
    let bytes = fs::read(dir.join(NAME)).ok()?;
    let copy: Snapshot = serde_json::from_slice(&bytes).ok()?;
    (copy.format == FORMAT && cache::fresh(copy.saved, now)).then_some(copy)
}

/// Writes the copy whole or not at all, readable by the user alone.
pub fn save(dir: &Path, copy: &Snapshot) -> io::Result<()> {
    cache::write_private(dir, NAME, &serde_json::to_vec(copy)?)
}
