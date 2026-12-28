#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

fn main() -> cosmic::iced::Result {
    cosmic_ext_calendar::install_panic_hook();
    cosmic_ext_calendar::take_over();
    cosmic_ext_calendar::applet::run(std::env::args().skip(1).collect())
}
