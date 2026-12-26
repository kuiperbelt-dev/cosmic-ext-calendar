//! The two files Listastic keeps that Calendar shares so both treat a task alike: the settings (which list
//! quick add saves to) and the fields a task list cannot store.

use std::path::{Path, PathBuf};

use calendar_core::tasks::TaskBook;
use cosmic::iced::Subscription;
use reminders_core::Extras;
use reminders_core::extras::Stamp;
use reminders_core::settings::Settings;

const LISTASTIC_ID: &str = "io.github.prestonbrown.cosmic_ext_listastic";

/// Listastic's data folder: next to the folder its local lists are in, which `LISTASTIC_DATA_DIR` names.
fn dir() -> Option<PathBuf> {
    if let Some(lists) = std::env::var_os("LISTASTIC_DATA_DIR") {
        return Path::new(&lists).parent().map(Path::to_path_buf);
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .map(|base| base.join(LISTASTIC_ID))
}

fn read(name: &str) -> String {
    dir()
        .and_then(|d| std::fs::read_to_string(d.join(name)).ok())
        .unwrap_or_default()
}

pub fn settings() -> Settings {
    Settings::from_text(&read("settings.txt"))
}

fn extras_path() -> Option<PathBuf> {
    dir().map(|d| d.join("eds-extras.txt"))
}

pub fn extras() -> Extras {
    extras_path()
        .and_then(|p| Extras::load(&p).ok())
        .unwrap_or_default()
}

/// Changes the kept fields under the lock Listastic takes too, starting from what the file holds now. When the
/// file cannot be locked or read, `change` does not run.
pub fn change_extras(change: impl FnOnce(&mut Extras)) -> std::io::Result<()> {
    match extras_path() {
        Some(path) => Extras::update(&path, change).map(drop),
        None => {
            change(&mut Extras::default());
            Ok(())
        }
    }
}

/// Shows the followed series on the tasks read, first keeping how far a finished copy has moved one on.
pub fn follow(book: &mut TaskBook) -> std::io::Result<()> {
    let mut saved = Ok(());
    if book.behind(&extras()) {
        saved = change_extras(|x| book.catch_up(x));
    }
    book.follow(&extras());
    saved
}

/// How often the file of kept fields is looked at for what another program wrote.
const LOOK: std::time::Duration = std::time::Duration::from_secs(1);

/// One message each time the file of kept fields has been written: a series changed elsewhere is in no list
/// EDS would say anything about.
pub fn watch() -> Subscription<()> {
    Subscription::run_with(11u8, |_| {
        let stamp = || extras_path().map(|p| Stamp::of(&p)).unwrap_or_default();
        futures::stream::unfold(stamp(), move |seen| async move {
            loop {
                tokio::time::sleep(LOOK).await;
                let now = stamp();
                if now != seen {
                    return Some(((), now));
                }
            }
        })
    })
}
