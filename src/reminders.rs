//! The two files Listastic keeps that Calendar shares so both treat a task alike: the settings (which list
//! quick add saves to) and the fields a task list cannot store.

use std::path::{Path, PathBuf};

use calendar_core::tasks::TaskBook;
use cosmic::iced::Subscription;
use reminders_core::extras::Stamp;
use reminders_core::settings::Settings;
use reminders_core::{Extras, Task, waiting};

/// Listastic's ID, which its data folder is named after. Up to Listastic 0.1.1 that was
/// [`eds_calendar::alerts::EXTRAS_DIR`].
const LISTASTIC_ID: &str = "dev.kuiperbelt.Listastic";

/// The data home.
fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// The folder next to the one of Listastic's local lists, when `LISTASTIC_DATA_DIR` names that.
fn named() -> Option<PathBuf> {
    let lists = std::env::var_os("LISTASTIC_DATA_DIR")?;
    Path::new(&lists).parent().map(Path::to_path_buf)
}

/// The file of Listastic's settings that was written last, of the folders of its two IDs: an installed
/// Listastic of either release is followed.
fn settings_text(data_home: &Path) -> String {
    let written = |id: &str| {
        let path = data_home.join(id).join("settings.txt");
        let at = std::fs::metadata(&path).ok()?.modified().ok()?;
        Some((at, std::fs::read_to_string(path).ok()?))
    };
    let both = (
        written(LISTASTIC_ID),
        written(eds_calendar::alerts::EXTRAS_DIR),
    );
    match both {
        (Some(new), Some(old)) => Some(if old.0 > new.0 { old.1 } else { new.1 }),
        (new, old) => new.or(old).map(|(_, text)| text),
    }
    .unwrap_or_default()
}

pub fn settings() -> Settings {
    let text = match named() {
        Some(dir) => std::fs::read_to_string(dir.join("settings.txt")).unwrap_or_default(),
        None => data_home().map(|d| settings_text(&d)).unwrap_or_default(),
    };
    Settings::from_text(&text)
}

/// The kept fields are in the folder of the earlier ID for every release of both apps.
fn extras_path() -> Option<PathBuf> {
    named()
        .or_else(|| data_home().map(|d| d.join(eds_calendar::alerts::EXTRAS_DIR)))
        .map(|d| d.join("eds-extras.txt"))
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

/// Takes what another program kept, on the tasks read and their series. A file that cannot be read leaves
/// the views as they are.
pub fn take_kept(book: &mut TaskBook) -> std::io::Result<()> {
    if let Some(Ok(extras)) = extras_path().map(|p| Extras::load(&p)) {
        book.reapply(&extras);
    }
    follow(book)
}

/// Notes the reminders of `tasks`, all of `list`, that wait for their server's UID.
pub fn note(list: &str, tasks: &[Task]) -> std::io::Result<()> {
    match extras_path() {
        Some(path) => waiting::note(&path, list, tasks),
        None => Ok(()),
    }
}

/// For lists just read in full: moves what is kept for a reminder that EDS has saved under its server's UID.
pub fn follow_uids(book: &mut TaskBook, lists: &[String]) -> std::io::Result<()> {
    let Some(path) = extras_path() else {
        return Ok(());
    };
    let (mut moved, mut saved) = (false, Ok(()));
    for list in lists {
        let Some(tasks) = book.without_repeat(list) else {
            continue;
        };
        match waiting::follow(&path, list, &tasks) {
            Ok(renamed) => moved |= !renamed.is_empty(),
            Err(e) => saved = Err(e),
        }
    }
    if moved && let Ok(extras) = Extras::load(&path) {
        book.reapply(&extras);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_listastic_are_those_written_last_under_either_id() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(settings_text(home.path()), "");
        let put = |id: &str, text: &str, seconds: u64| {
            let folder = home.path().join(id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("settings.txt"), text).unwrap();
            std::fs::File::options()
                .write(true)
                .open(folder.join("settings.txt"))
                .unwrap()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
                .unwrap();
        };
        put("io.github.prestonbrown.cosmic_ext_listastic", "old", 100);
        assert_eq!(settings_text(home.path()), "old");
        put("dev.kuiperbelt.Listastic", "new", 200);
        assert_eq!(settings_text(home.path()), "new");
        // An earlier Listastic is used again.
        put("io.github.prestonbrown.cosmic_ext_listastic", "back", 300);
        assert_eq!(settings_text(home.path()), "back");
    }
}
