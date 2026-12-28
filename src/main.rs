#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

#[macro_use]
mod say;

use calendar_core::show::Show;
use cosmic::iced::Size;
use cosmic_ext_calendar::app::{App, Cli, DEFAULT_SIZE};

const USAGE: &str = "usage: cosmic-ext-calendar
       cosmic-ext-calendar --show-event SOURCE UID RID START
       cosmic-ext-calendar --show-day YYYY-MM-DD
       cosmic-ext-calendar --version | --help";

fn main() {
    cosmic_ext_calendar::install_panic_hook();
    cosmic_ext_calendar::take_over();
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
        Some(_) => {
            say!("{USAGE}");
            std::process::exit(2);
        }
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
        say!("{} the window stopped: {e}", cosmic_ext_calendar::clock());
        std::process::exit(1);
    }
}
