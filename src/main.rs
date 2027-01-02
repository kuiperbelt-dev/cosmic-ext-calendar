#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

#[macro_use]
mod say;

use calendar_core::show::Show;
use cosmic::iced::Size;
use cosmic_ext_calendar::app::{App, Cli, DEFAULT_SIZE};
use cosmic_ext_parts::transfer::paths_of_uri_list;

const USAGE: &str = "usage: cosmic-ext-calendar
       cosmic-ext-calendar FILE.ics...
       cosmic-ext-calendar --show-event SOURCE UID RID START
       cosmic-ext-calendar --show-day YYYY-MM-DD
       cosmic-ext-calendar --version | --help";

/// A path or `file://` address as the full path a window that is already running can open.
fn full_path(argument: &str) -> Option<String> {
    let path = if argument.contains("://") {
        paths_of_uri_list(argument.as_bytes()).pop()?
    } else {
        std::path::absolute(argument).ok()?
    };
    path.into_os_string().into_string().ok()
}

fn main() {
    let start = if std::env::args_os()
        .skip(1)
        .any(|a| ["--version", "-V", "--help", "-h"].iter().any(|b| a == *b))
    {
        cosmic_ext_log::start_quietly
    } else {
        cosmic_ext_log::start
    };
    start("cosmic-ext-calendar", env!("CARGO_PKG_VERSION"));
    reminders_core::on_trouble(|kind, text| {
        cosmic_ext_log::line(cosmic_ext_log::Level::Warning, kind, format_args!("{text}"));
    });
    cosmic_ext_calendar::take_over();
    cosmic_ext_parts::motion::follow_preference();
    // `args()` panics on text that is not UTF-8, and would print it.
    let args: Vec<String> = match std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect()
    {
        Ok(a) => a,
        Err(_) => {
            say!("{USAGE}");
            std::process::exit(2);
        }
    };
    reminders_core::quick::use_date_order(cosmic_ext_calendar::date_order());
    let mut flags = Cli::default();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            answer!("cosmic-ext-calendar {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--help" | "-h") => {
            answer!("{USAGE}");
            return;
        }
        Some("--show-event") => match Show::parse(&args[1..]) {
            Some(show) => flags = Cli::show_event(&show),
            None => {
                say!("{USAGE}");
                std::process::exit(2);
            }
        },
        Some("--show-day") => match args.get(1).and_then(|d| d.parse().ok()) {
            Some(day) => flags = Cli::show_day(day),
            None => {
                say!("{USAGE}");
                std::process::exit(2);
            }
        },
        Some(option) if option.starts_with('-') => {
            say!("{USAGE}");
            std::process::exit(2);
        }
        Some(_) => match args.iter().map(|a| full_path(a)).collect() {
            Some(paths) => flags = Cli::open_files(paths),
            None => {
                say!("{USAGE}");
                std::process::exit(2);
            }
        },
        None => {}
    }
    let settings = cosmic::app::Settings::default()
        .size(Size::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1))
        .size_limits(
            cosmic::iced::Limits::NONE
                .min_width(360.0)
                .min_height(480.0),
        );
    if let Err(e) = cosmic::app::run_single_instance::<App>(settings, flags) {
        cosmic_ext_log::error!("window-failed", "The window could not run");
        cosmic_ext_log::debug!("window-failed", "{e}");
        std::process::exit(1);
    }
}
