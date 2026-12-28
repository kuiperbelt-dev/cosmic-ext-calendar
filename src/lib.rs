//! Calendar for the COSMIC desktop: Month, Week and Day views over Evolution Data Server.

#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

#[macro_use]
mod say;
pub mod app;
pub mod applet;
mod cache;
pub mod editing;
pub mod fl;
mod google;
mod reminders;
pub mod search;
pub mod settings;
pub mod task_io;
mod task_ops;
pub mod view;

/// The name shown to people: the window, the About text. The same name is in `res/*.desktop` and
/// `res/*.metainfo.xml`.
pub const APP_NAME: &str = "Calendar";

/// The application id, also the cosmic-config id and the D-Bus name of the single running window. libcosmic turns the
/// id into an object path by replacing dots with slashes and does not replace hyphens, which a path may not hold,
/// so the id has none.
pub const APP_ID: &str = "dev.kuiperbelt.Calendar";
/// The ID up to version 0.1.0, under which settings and panel entries of those versions are.
pub const OLD_APP_ID: &str = "io.github.prestonbrown.cosmic_ext_calendar";

/// The order the user's locale (LC_TIME) writes a date's day and month in, as Listastic reads it.
pub fn date_order() -> reminders_core::quick::DateOrder {
    // SAFETY: the locale object is made, read and freed here, and the text is copied before it is freed.
    let format = unsafe {
        let locale = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return Default::default();
        }
        let format = std::ffi::CStr::from_ptr(libc::nl_langinfo_l(libc::D_FMT, locale))
            .to_string_lossy()
            .into_owned();
        libc::freelocale(locale);
        format
    };
    reminders_core::quick::DateOrder::of_format(&format)
}

/// UTC time of day with milliseconds, for log lines.
pub use eds_calendar::clock;

/// The log line for a panic: time, file and line. The message is left out because it can quote event text.
pub fn panic_line(location: Option<(&str, u32)>) -> String {
    match location {
        Some((file, line)) => format!("{} panic at {file}:{line}", clock()),
        None => format!("{} panic at an unknown place", clock()),
    }
}

/// Takes along the settings of the earlier ID. Both programs call it first, before anything reads them.
pub fn take_over() {
    use cosmic_ext_new_id::{Carried, carry, home_folders};
    if let Carried::Failed(e) = carry(&home_folders(OLD_APP_ID, APP_ID)) {
        say!(
            "{} the settings of the earlier version were not taken over: {:?}",
            clock(),
            e.kind()
        );
    }
}

/// Replaces the default panic output, which prints the message.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let at = info.location().map(|l| (l.file(), l.line()));
        say!("{}", panic_line(at));
    }));
}
