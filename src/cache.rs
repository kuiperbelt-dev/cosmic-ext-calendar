//! Where the copy of what was last shown is kept (`calendar_core::cache`), and the thread that writes it.

use cosmic_ext_log::{debug, warning};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use calendar_core::cache::{self, Snapshot};

/// How long the views must have been quiet before the copy is written.
const SETTLE: Duration = Duration::from_millis(500);

fn dir() -> Option<PathBuf> {
    eds_calendar::cache::dir(crate::APP_ID)
}

pub use eds_calendar::cache::now;

pub fn load() -> Option<Snapshot> {
    cache::load(&dir()?, now())
}

/// Writes copies off the thread that draws, the newest once they stop coming.
pub struct Saver(mpsc::Sender<Snapshot>);

impl Saver {
    pub fn start() -> Saver {
        let (tx, rx) = mpsc::channel::<Snapshot>();
        std::thread::spawn(move || {
            let mut written: Option<Snapshot> = None;
            while let Ok(mut copy) = rx.recv() {
                while let Ok(newer) = rx.recv_timeout(SETTLE) {
                    copy = newer;
                }
                // Unchanged, but for when it was taken, is not written again until it is a day older.
                let same = written.as_ref().is_some_and(|w| {
                    let mut at_then = copy.clone();
                    at_then.saved = w.saved;
                    at_then == *w && copy.saved - w.saved < 24 * 60 * 60
                });
                let Some(dir) = dir().filter(|_| !same) else {
                    continue;
                };
                let started = Instant::now();
                match cache::save(&dir, &copy) {
                    Ok(()) => {
                        let events: usize = copy.calendars.iter().map(|c| c.events.len()).sum();
                        let tasks: usize = copy.lists.iter().map(|l| l.todos.len()).sum();
                        debug!(
                            "copy-saved",
                            "copy saved: {events} events, {tasks} tasks, {} ms",
                            started.elapsed().as_millis()
                        );
                        written = Some(copy);
                    }
                    Err(e) => warning!("copy-not-saved", "The copy was not saved: {}", e.kind()),
                }
            }
        });
        Saver(tx)
    }

    pub fn keep(&self, copy: Snapshot) {
        let _ = self.0.send(copy);
    }
}
