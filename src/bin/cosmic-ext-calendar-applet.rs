#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

fn main() -> cosmic::iced::Result {
    cosmic_ext_log::start("cosmic-ext-calendar-applet", env!("CARGO_PKG_VERSION"));
    reminders_core::on_trouble(|kind, text| {
        cosmic_ext_log::line(cosmic_ext_log::Level::Warning, kind, format_args!("{text}"));
    });
    cosmic_ext_calendar::take_over();
    cosmic_ext_parts::motion::follow_preference();
    cosmic_ext_calendar::applet::run(std::env::args().skip(1).collect())
}
