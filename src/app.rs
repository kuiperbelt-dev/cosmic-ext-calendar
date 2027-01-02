//! The window: header, sidebar, the three views, settings, keys, and the link to EDS.

use cosmic_ext_log::{debug, error, warning};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use calendar_core::edit::Form;
use calendar_core::model::ReadPlan;
use calendar_core::{EventKey, Model, ViewKind, WeekStart, locale, range};
use chrono::{NaiveDateTime, Utc};
use chrono_tz::Tz;
use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::Subscription;
use cosmic::iced::event::{self, Event as IcedEvent};
use cosmic::iced::keyboard;
use cosmic::widget::menu::KeyBind;
use cosmic::widget::toaster::Toasts;
use cosmic::widget::{self, segmented_button};
use cosmic::{Application, Element};
use cosmic_ext_parts::drawer;
use cosmic_ext_parts::menus::Menus;
use eds_calendar::loading;
use eds_calendar::sign_in::SignIns;
use eds_calendar::{Handle, Reply, Request, clock, health};
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;

use crate::editing::{
    Choice, Creating, Drag, Editor, HalfWritten, Pending, Restoring, Unanswered, Undoable,
};
use crate::fl;
use crate::search::Job;
use crate::settings::{self, Config};
use crate::view;

/// The window's first size, before the compositor says otherwise.
pub const DEFAULT_SIZE: (f32, f32) = (1200.0, 760.0);
/// How often the clock moves.
const TICK: Duration = Duration::from_secs(30);
/// Height of the header bar, used until the window reports its size.
const HEADER_H: f32 = 48.0;
/// The first hour the Week and Day grids show when they open on a day other than today.
const OPEN_HOUR: f32 = 7.0;

mod alerts;
mod options;
pub use options::{AlertChoice, AlertMsg, CustomMsg, ENDS, alert_list};
mod colors;
mod delete;
mod dialogs;
mod first_run;
mod give;
mod google;
mod import;
mod message;
mod navigate;
mod pointer;
mod quick;
mod search;
mod show;
mod tasks;
mod update;
mod writing;

pub use give::{DropAt, OWN_DRAG};
pub use import::{Import, ImportMsg};
use quick::form_of;

/// Narrower than this, the sidebar takes the whole window and the toolbar wraps.
const NARROW_W: f32 = 600.0;
/// Narrower than this, the header bar has no room for the view switch.
const SWITCH_W: f32 = 720.0;
/// What the heading over the grid needs to hold its buttons, New as the plus alone, on one line: with the
/// large heading of the Day view and of the others, then with the small ones of a narrow window.
const HEADING_W: f32 = 760.0;
const SHORT_HEADING_W: f32 = 560.0;
const NARROW_HEADING_W: f32 = 580.0;
const NARROW_SHORT_HEADING_W: f32 = 450.0;
/// What New's word adds to that row.
const NEW_WORD_W: f32 = 50.0;
/// The narrowest view that a drawer beside it may leave.
const BESIDE_DRAWER_MIN: f32 = 648.0;
/// The narrowest calendar the sidebar stays beside while a drawer is beside them.
const BESIDE_SIDEBAR_MIN: f32 = 560.0;

/// What the drawer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawer {
    Settings,
    Shortcuts,
    About,
    Invitations,
}

static REPLIES: Mutex<Option<eds_calendar::Receiver<Reply>>> = Mutex::new(None);
static ACCOUNTS: Mutex<Option<eds_calendar::Receiver<Vec<health::Account>>>> = Mutex::new(None);
static FOUND: Mutex<Option<UnboundedReceiver<crate::search::Out>>> = Mutex::new(None);
static GOOGLE: Mutex<Option<UnboundedReceiver<Vec<crate::google::Answer>>>> = Mutex::new(None);
static WRITTEN: Mutex<Option<UnboundedReceiver<crate::task_io::Done>>> = Mutex::new(None);

pub use alerts::Alerts;
pub use colors::{ColorMenu, ColorMsg};
pub(crate) use delete::{UNDO_TIME, days_missing_text};
pub use dialogs::DIALOG_PRIMARY;
use google::Google;
pub use message::{Cli, MenuAction, Message, keybinds, menu_keybinds};
pub use pointer::QUARTER_H;
pub(crate) use quick::event_when;
pub use quick::{QuickBox, QuickKind, QuickMsg, Saves, alert_choices};
pub use search::Search;
pub use tasks::TaskMsg;

/// What changes the layout around the hour grid: a narrow window, the sidebar, and each line above the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Surroundings {
    narrow: bool,
    sidebar: bool,
    error: bool,
    unread: bool,
    sign_in_bars: usize,
}

pub struct App {
    core: Core,
    pub model: Model,
    pub config: Config,
    config_handle: Option<cosmic_config::Config>,
    keybinds: HashMap<KeyBind, MenuAction>,
    menu_keybinds: HashMap<KeyBind, MenuAction>,
    /// The drawer that is open.
    pub drawer: Option<Drawer>,
    about: cosmic::widget::about::About,
    /// The sidebar of a narrow window, which the saved setting does not reach.
    pub narrow_sidebar: bool,
    pub view_model: segmented_button::SingleSelectModel,
    pub scroll_id: widget::Id,
    pub window: (f32, f32),
    pub clock24: bool,
    /// Why EDS could not be reached, until a read works.
    pub unavailable: bool,
    /// Unavailable because no calendar service is installed, not because it did not answer.
    pub not_installed: bool,
    /// True once there are sources to draw: the source list has arrived, or the copy holds one.
    pub loaded: bool,
    /// True once EDS has listed the sources.
    listed: bool,
    /// The sign that something is still being read.
    pub loading_sign: loading::Sign,
    saver: crate::cache::Saver,
    pub dialog_open: bool,
    /// Presses of Copy in that dialog whose "Copied" is still up.
    pub copied: u32,
    /// The next `Message::Escape` has done its work, on a dropdown's list.
    escape_used: bool,
    /// What an editor or quick add held when it was closed, while Undo offers it.
    dismissed: Option<crate::editing::Dismissed>,
    /// The change whose bar was closed; Ctrl+Z still takes it back.
    pub undo_hidden: Option<u64>,
    /// A press landed on a switch. A switch flips on any release over it, such as the one ending a click that
    /// chose from a list lying over it, so only a flip that follows a press counts.
    switch_pressed: bool,
    pub editor: Option<Editor>,
    pub quick: Option<QuickBox>,
    /// The task whose card is open, as listed on a day.
    pub task_selected: Option<(calendar_core::tasks::TaskKey, chrono::NaiveDate)>,
    pub task_checked: crate::view::tasks::Checked,
    /// The task keys act on once its card or menu has closed, as `focus` is for an event.
    pub task_focus: Option<(calendar_core::tasks::TaskKey, chrono::NaiveDate)>,
    /// The task whose right-click menu is open, on the day it was clicked.
    pub task_menu: Option<(calendar_core::tasks::TaskKey, chrono::NaiveDate)>,
    /// Writes of tasks and quick-added events, and the ones not yet answered.
    task_jobs: mpsc::Sender<crate::task_io::Job>,
    task_waiting: Vec<u64>,
    google: Google,
    pub pending: Option<Pending>,
    /// The event whose right-click menu is open.
    pub event_menu: Option<calendar_core::EventKey>,
    pub drag: Option<Drag>,
    /// What the dragged event is given out as, once it has been read.
    given: Option<(EventKey, cosmic_ext_parts::transfer::Load)>,
    pub search: Option<Search>,
    search_jobs: mpsc::Sender<Job>,
    /// Events with guests from today on; the unanswered ones are the sidebar's Invitations.
    pub invitations: Vec<calendar_core::Entry>,
    /// A press on an empty slot of the Week or Day grid, until it is released.
    pub creating: Option<Creating>,
    /// The last change Undo can take back, while its bar shows.
    pub undo: Option<Undoable>,
    undo_count: u64,
    /// Changes to take back as soon as their writes are answered.
    undo_asked: Vec<Undoable>,
    /// Writes sent and not yet answered.
    unanswered: Vec<Unanswered>,
    /// The writes of new events whose day was not in view, said once they are stored.
    new_days: Vec<(u64, chrono::NaiveDate)>,
    /// Set from opening a search result until the view moves on; Escape goes back there.
    came_from: Option<search::CameFrom>,
    /// The last writes that were answered: a change the server turns out not to have is answered a second time.
    answered: Vec<Unanswered>,
    restores: Vec<Restoring>,
    /// Events a failed write left half written. Kept as long as the app runs, with a bar to put them back.
    /// The bar names the newest: when two changes of one event failed, the older one's state is there again once
    /// the newer is taken back.
    pub half_written: Vec<HalfWritten>,
    /// Deletes written and waiting for a read that no longer has the event.
    settled: Vec<calendar_core::Suppress>,
    /// Writes that wait for the one with the id.
    chain: Vec<(u64, eds_calendar::Op)>,
    /// The app ends when every write is answered.
    quitting: bool,
    /// The event the keyboard is on; it carries the same ring as a selected one.
    pub focus: Option<EventKey>,
    /// A line for a write that failed, until dismissed.
    pub error: Option<String>,
    scroll_y: f32,
    /// The height of the hour grid in view; 0 until it has reported one.
    scroll_h: f32,
    /// What stood around the hour grid when it last reported its position.
    surroundings: Surroundings,
    next_write: u64,
    /// Numbers the previews and other questions asked of the calendar service.
    previews: u64,
    calendar_names: Vec<String>,
    last_plan: Option<ReadPlan>,
    eds: Handle,
    pub accounts: SignIns,
    account_watch: health::Watch,
    frozen_now: Option<NaiveDateTime>,
    week_choices: Vec<String>,
    /// What is typed in the settings' time zone field.
    pub zone_query: String,
    /// The city search of the second time zone is open.
    pub zone_open: bool,
    started: Instant,
    first_events_logged: bool,
    all_events_logged: bool,
    /// An earlier run's copy was on show at the start.
    had_copy: bool,
    pub alerts: Alerts,
    /// The sidebar row under the pointer, and the color menu open under a row.
    pub hover_row: Option<String>,
    pub color_menu: Option<ColorMenu>,
    /// Color writes sent and not yet answered: id, source and color.
    color_writes: Vec<(u64, String, String)>,
    pub toasts: Toasts<Message>,
    pub(crate) menus: Menus<Message>,
    alerter_choices: Vec<String>,
    /// The question about a calendar file that was opened or dropped.
    pub import: Option<Box<Import>>,
    adding: Option<import::Adding>,
    /// The event a notification asked for, until its day has been read.
    to_show: Option<calendar_core::show::Show>,
    /// True when a local calendar holds an event; None until EDS has said.
    pub local_events: Option<bool>,
    /// The height of one week of the Month view as last laid out, for drags.
    pub month_week_h: std::cell::Cell<f32>,
}

/// Passes a line of `eds_calendar` to the system log.
pub(crate) fn library_line(level: eds_calendar::Level, kind: &'static str, text: &str) {
    use cosmic_ext_log::Level;
    let level = match level {
        eds_calendar::Level::Error => Level::Error,
        eds_calendar::Level::Warning => Level::Warning,
        eds_calendar::Level::Info => Level::Info,
        eds_calendar::Level::Debug => Level::Debug,
    };
    cosmic_ext_log::line(level, kind, format_args!("{text}"));
}

/// The wall-clock time in `zone`. `CALENDAR_NOW` (`2027-03-10T09:41`) freezes it for screenshots.
pub(crate) fn now_in(zone: Tz, frozen: Option<NaiveDateTime>) -> NaiveDateTime {
    frozen.unwrap_or_else(|| Utc::now().with_timezone(&zone).naive_local())
}

pub(crate) fn frozen_clock() -> Option<NaiveDateTime> {
    let v = std::env::var("CALENDAR_NOW").ok()?;
    NaiveDateTime::parse_from_str(&v, "%Y-%m-%dT%H:%M").ok()
}

fn view_model(current: ViewKind) -> segmented_button::SingleSelectModel {
    let mut b = segmented_button::Model::builder();
    for (kind, label) in [
        (ViewKind::Day, fl!("menu-day")),
        (ViewKind::Week, fl!("menu-week")),
        (ViewKind::Month, fl!("menu-month")),
        (ViewKind::Year, fl!("menu-year")),
    ] {
        b = b.insert(move |e| {
            let e = e.text(label).data(kind);
            if kind == current { e.activate() } else { e }
        });
    }
    b.build()
}

impl App {
    fn zone(&self) -> Tz {
        self.model.zone
    }

    pub fn core_ref(&self) -> &Core {
        &self.core
    }

    pub fn about(&self) -> &cosmic::widget::about::About {
        &self.about
    }

    pub fn keybinds_ref(&self) -> &HashMap<KeyBind, MenuAction> {
        &self.menu_keybinds
    }

    pub fn every_keybind(&self) -> &HashMap<KeyBind, MenuAction> {
        &self.keybinds
    }

    pub fn narrow(&self) -> bool {
        self.window.0 < NARROW_W
    }

    /// True when the view switch goes under the heading.
    pub fn switch_below(&self) -> bool {
        self.window.0 < SWITCH_W
    }

    /// True when the heading's buttons go on a line of their own.
    pub fn heading_wraps(&self) -> bool {
        self.main_width() < heading_room(self.model.view, self.narrow())
    }

    /// True when the heading's row has room for New's plus but not its word. A line of its own has room.
    pub fn new_is_compact(&self) -> bool {
        let room = heading_room(self.model.view, self.narrow());
        (room..room + NEW_WORD_W).contains(&self.main_width())
    }

    /// False while there are no calendars to reach. This computer's own takes events on the first screen too.
    pub fn can_start_new(&self) -> bool {
        !self.unavailable
    }

    /// What the sidebar leaves of the window.
    fn main_width(&self) -> f32 {
        if self.sidebar_shown() {
            self.content_w() - view::chrome::SIDEBAR_W
        } else {
            self.content_w()
        }
    }

    /// The sidebar is wanted and there is room for it.
    pub fn sidebar_shown(&self) -> bool {
        self.sidebar_wanted() && self.sidebar_fits()
    }

    /// What the user last asked for. A drawer can hide the sidebar without changing it.
    pub fn sidebar_wanted(&self) -> bool {
        if self.narrow() {
            self.narrow_sidebar
        } else {
            self.config.sidebar_open
        }
    }

    /// False while a drawer beside the calendar leaves no room for both.
    fn sidebar_fits(&self) -> bool {
        sidebar_fits(self.window.0, self.drawer.is_some())
    }

    /// The width of the view: the window's, less a drawer beside it.
    pub fn content_w(&self) -> f32 {
        drawer::content_room(self.window.0, BESIDE_DRAWER_MIN, self.drawer.is_some())
    }

    pub fn calendar_choices(&self) -> &[String] {
        &self.calendar_names
    }

    /// The zone of the second hour column, when it is switched on and names one.
    pub fn second_zone(&self) -> Option<Tz> {
        self.config
            .show_second_zone
            .then(|| self.config.second_zone.parse().ok())
            .flatten()
    }

    pub fn alerter_choices(&self) -> &[String] {
        &self.alerter_choices
    }

    pub fn week_choices(&self) -> &[String] {
        &self.week_choices
    }

    /// Reads the calendars and task lists again, on request: what an account announced as failed is
    /// forgotten, and comes back if it still fails.
    fn read_again(&mut self) {
        self.account_watch.forget();
        self.read_everything();
        self.ask_google(true);
    }

    fn read_everything(&mut self) {
        self.eds.send(Request::Sources);
        self.read(true);
        self.read_tasks();
        self.load_search();
        self.load_invitations();
    }

    fn toggle_calendar(&mut self, uid: String) {
        let hidden = self.model.toggle(&uid);
        self.run_query();
        self.change_settings(|c| c.hidden = hidden);
    }

    /// Changes settings and saves them.
    fn change_settings(&mut self, edit: impl FnOnce(&mut Config)) {
        if self
            .config
            .change(self.config_handle.as_ref(), edit)
            .is_err()
        {
            warning!("settings-save-failed", "The settings could not be saved");
        }
    }

    /// A new event was added to the calendar `uid`, where the next one goes too.
    fn used_calendar(&mut self, uid: &str) {
        self.model.set_last_calendar(uid);
        self.change_settings(|c| c.last_calendar = uid.to_string());
    }

    /// The alert a new timed event starts with.
    pub fn new_alert(&self) -> Option<chrono::Duration> {
        let minutes = self.config.new_alert?;
        Some(chrono::Duration::minutes(minutes.into()))
    }

    /// The calendar's name as quick add and the editor write it: one kept here says so.
    pub fn calendar_label(&self, s: &eds_calendar::Source) -> String {
        if s.account_uid.is_empty() {
            fl!("calendar-here", name = s.name.as_str())
        } else {
            s.name.clone()
        }
    }

    /// Sends the read the current view needs, if there is one.
    fn read(&mut self, force: bool) {
        if let Some(plan) = self.model.plan_read(force) {
            let zone = self.zone();
            self.eds.send(Request::Events {
                seq: plan.seq,
                from: range::day_start(plan.from, zone),
                to: range::day_start(plan.to, zone),
                zone,
                sources: plan.sources.clone(),
            });
            self.last_plan = Some(plan);
        }
    }

    fn on_reply(&mut self, reply: Reply) -> Task<Message> {
        match reply {
            Reply::Sources(Ok(list)) => {
                debug!("window", "{} sources", list.len());
                let first = !self.loaded || self.unavailable;
                let first_list = !self.listed;
                self.unavailable = false;
                self.loaded = true;
                self.listed = true;
                let watch: Vec<_> = list.iter().filter(|s| s.enabled).cloned().collect();
                // The first list is acted on also when the copy held the same one.
                if self.model.set_sources(list) || first_list {
                    self.eds.send(Request::Watch(watch));
                    self.read(true);
                    self.read_tasks();
                    self.load_search();
                    self.load_invitations();
                }
                self.close_color_menu_of_none();
                self.ask_google(false);
                let ask = self.ask_local_events();
                // The hour grid comes on screen with the first list, so it is placed then.
                let place = if first && self.to_show.is_none() {
                    self.scroll_to_hours()
                } else {
                    self.try_show()
                };
                let import = self.import_calendars();
                return Task::batch([ask, place, import]);
            }
            Reply::Sources(Err(e)) => {
                debug!("window", "EDS unavailable: {e}");
                self.unavailable = true;
                self.not_installed = e.not_installed();
                self.loaded = true;
            }
            Reply::Preview { id, result } => {
                // For the question that asked; a later one has another number.
                if let (
                    Some(Pending::Scope {
                        preview, stored, ..
                    }),
                    Ok(found),
                ) = (&mut self.pending, result)
                    && *preview == id
                {
                    *stored = Some(Box::new(found));
                }
            }
            Reply::Changed(uid) => {
                if self.is_task_list(&uid) {
                    self.read_tasks();
                } else if self.model.source(&uid).is_some() {
                    self.read(true);
                    self.load_search();
                    self.load_invitations();
                    if self.local_events == Some(false) {
                        return self.ask_local_events();
                    }
                }
            }
            Reply::SourcesChanged => self.eds.send(Request::Sources),
            Reply::Written { id, result, saved } => {
                // A color changes no event, so reads under way are still good.
                if self.color_written(id, &result) {
                    return self.on_written(id, None, None);
                }
                self.model.drop_older();
                match &result {
                    Ok(()) => debug!("window", "write {id} done"),
                    Err(e) => {
                        debug!("window", "write {id} failed: {e}");
                        self.error = Some(self.failed_text(id, e));
                    }
                }
                let next = self.on_written(id, result.err(), saved);
                self.read(true);
                self.load_invitations();
                return next;
            }
            Reply::Tasks(reads) => {
                self.apply_tasks(reads);
                self.keep_copy();
            }
            Reply::Events(r) => {
                let Some(plan) = self.last_plan.as_ref() else {
                    return Task::none();
                };
                let (from, to) = (plan.from, plan.to);
                if self.model.apply(r.seq, from, to, r.calendars) {
                    if !self.first_events_logged {
                        self.first_events_logged = true;
                        self.log_since_start("first events shown");
                    }
                    if !self.model.loading() {
                        self.release_settled();
                        if !self.all_events_logged {
                            self.all_events_logged = true;
                            self.select_for_screenshot();
                            self.log_since_start("all events shown");
                        }
                        self.keep_copy();
                    }
                    return self.try_show();
                }
            }
        }
        Task::none()
    }

    fn log_since_start(&self, what: &str) {
        debug!(
            "timing",
            "{what} after {} ms",
            self.started.elapsed().as_millis()
        );
    }

    /// Draws what was on show last time, until EDS answers.
    fn show_copy(&mut self) {
        let Some(copy) = crate::cache::load() else {
            return;
        };
        self.model.restore(copy, &crate::reminders::extras());
        if !self.model.has_sources() {
            return;
        }
        self.loaded = true;
        self.had_copy = true;
        let events = self.model.entries().len();
        debug!("window", "copy: {events} events");
        self.log_since_start("copy shown");
    }

    /// Keeps what is on show for the next start, when a read has settled and it is worth keeping.
    fn keep_copy(&mut self) {
        let first_run = self.local_events == Some(false) && !self.model.has_online_calendar();
        if !self.listed || self.unavailable || first_run {
            return;
        }
        if let Some(copy) = self.model.snapshot(crate::cache::now()) {
            self.saver.keep(copy);
        }
    }

    /// True while the calendars are read with nothing from an earlier run to show meanwhile.
    pub fn first_load(&self) -> bool {
        !self.had_copy && !self.all_events_logged && self.loading()
    }

    /// True while the source list, a calendar or a task list has yet to answer.
    fn loading(&self) -> bool {
        !self.unavailable && (!self.listed || self.model.loading() || self.model.tasks.loading())
    }

    /// Follows [`App::loading`] with the sign, and draws again when it is due.
    fn watch_loading(&mut self) -> Task<Message> {
        if !self.loading_sign.set(self.loading(), Instant::now()) {
            return Task::none();
        }
        cosmic::task::future(async {
            tokio::time::sleep(loading::AFTER).await;
            Message::SignDue
        })
    }

    /// With the clock frozen for screenshots, `CALENDAR_SELECT` opens the card of the first event with that
    /// title, since the virtual desktop has no pointer to click with.
    fn select_for_screenshot(&mut self) {
        let (Some(_), Ok(title)) = (self.frozen_now, std::env::var("CALENDAR_SELECT")) else {
            return;
        };
        self.model.selected = self
            .model
            .entries()
            .iter()
            .find(|e| e.event.summary == title)
            .map(|e| e.key.clone());
    }
}

/// The narrowest calendar whose heading, New's plus, Today and the arrows fit on one line. The Day view's
/// heading is the long one.
fn heading_room(view: ViewKind, narrow: bool) -> f32 {
    match (view == ViewKind::Day, narrow) {
        (true, false) => HEADING_W,
        (false, false) => SHORT_HEADING_W,
        (true, true) => NARROW_HEADING_W,
        (false, true) => NARROW_SHORT_HEADING_W,
    }
}

/// Whether a window `width` wide has room for the sidebar, with a drawer open or not.
fn sidebar_fits(width: f32, drawer_open: bool) -> bool {
    let room = drawer::content_room(width, BESIDE_DRAWER_MIN, drawer_open);
    room == width || room - view::chrome::SIDEBAR_W >= BESIDE_SIDEBAR_MIN
}

trait HourF32 {
    fn hour_f32(&self) -> f32;
}

impl HourF32 for chrono::NaiveTime {
    fn hour_f32(&self) -> f32 {
        use chrono::Timelike;
        self.hour() as f32 + self.minute() as f32 / 60.0
    }
}

/// Scrolls the hour grid to `y` once it is on screen.
fn scroll_later(y: f32) -> Task<Message> {
    cosmic::task::future(async move {
        tokio::time::sleep(Duration::from_millis(60)).await;
        Message::Scroll(y)
    })
}

pub(crate) fn open_url(url: &str) {
    // Only web links: an event's text must not start arbitrary programs.
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let spawned = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(_) => error!("open-failed", "no program could open a link"),
    }
}

impl App {
    /// Closes the top thing. `captured`: a widget used the key press.
    fn escape(&mut self, captured: bool) -> Task<Message> {
        if self.menus.escape(captured) {
            return Task::none();
        }
        if self.import.take().is_some() {
        } else if self.pending.is_some() {
            return self.cancel_pending();
        } else if let Some(menu) = &mut self.color_menu {
            // The custom color closes first.
            if menu.picker.take().is_none() {
                self.color_menu = None;
            }
        } else if self.dialog_open {
            self.dialog_open = false;
        } else if self.quick.is_some() {
            return self.dismiss_quick();
        } else if self.event_menu.take().is_some() {
            self.focus = None;
        } else if self.task_menu.is_some() {
            self.task_menu = None;
            self.task_focus = None;
        } else if self.task_selected.is_some() {
            self.task_selected = None;
            self.task_focus = None;
        } else if self.editor.is_some() {
            // An open date picker closes first.
            if self.editor.as_ref().is_some_and(|e| e.picker.is_some()) {
                return self.close_picker();
            }
            return self.dismiss_editor();
        } else if self.drag.is_some() {
            self.drag = None;
        } else if self.creating.is_some() {
            self.creating = None;
        } else if self.drawer.is_some() {
            self.drawer = None;
        } else if self.search.is_some() {
            self.close_search();
            return self.restore_scroll();
        } else if self.model.selected.is_none() && self.came_from.is_some() {
            return self.back_to_results();
        } else {
            self.model.selected = None;
            self.focus = None;
            self.task_focus = None;
        }
        Task::none()
    }
}

impl Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = Cli;
    type Message = Message;
    const APP_ID: &'static str = crate::APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, flags: Cli) -> (Self, Task<Message>) {
        crate::fl::init();
        core.set_header_title(String::new());
        core.set_keyboard_nav(true);
        let started = Instant::now();
        let config = Config::load();
        let zone = eds_calendar::local_zone();
        let frozen_now = frozen_clock();
        let now = now_in(zone, frozen_now);
        let mut model = Model::new(zone, locale::week_start(config.week_start), now);
        model.view = config.view;
        model.set_hidden(config.hidden.clone());
        model.set_last_calendar(&config.last_calendar);
        model.set_own_colors(config.colors.clone());
        model.tasks.show = config.show_tasks;
        model.tasks.show_completed = config.show_completed;
        let sink: eds_calendar::LogSink = std::sync::Arc::new(crate::app::library_line);
        let eds = eds_calendar::start(eds_calendar::Config {
            log: sink,
            answer_each: true,
            ..eds_calendar::Config::default()
        });
        *REPLIES.lock().expect("replies lock") = Some(eds.replies().clone());
        eds.send(Request::Sources);
        let account_watch = health::watch(&eds_calendar::Config {
            log: std::sync::Arc::new(crate::app::library_line),
            ..eds_calendar::Config::default()
        });
        *ACCOUNTS.lock().expect("accounts lock") = Some(account_watch.reports().clone());
        let (search_jobs, found) = crate::search::start();
        *FOUND.lock().expect("answers lock") = Some(found);
        let (task_jobs, written) = crate::task_io::start();
        *WRITTEN.lock().expect("writes lock") = Some(written);
        let (google_jobs, told) = crate::google::start();
        *GOOGLE.lock().expect("google lock") = Some(told);
        let google = Google::new(google_jobs);
        model.tasks.set_google(google.kept());
        let (menus, menu_actions) = Menus::new("calendar-menu");
        let app = App {
            core,
            view_model: view_model(config.view),
            model,
            config_handle: settings::handle(),
            keybinds: keybinds(),
            menu_keybinds: menu_keybinds(),
            drawer: None,
            about: view::help::about(),
            narrow_sidebar: false,
            scroll_id: widget::Id::new("calendar-grid"),
            window: DEFAULT_SIZE,
            clock24: clock::from_env(),
            unavailable: false,
            not_installed: false,
            loaded: false,
            dialog_open: false,
            copied: 0,
            escape_used: false,
            dismissed: None,
            undo_hidden: None,
            switch_pressed: false,
            editor: None,
            quick: None,
            task_selected: None,
            task_checked: None,
            task_focus: None,
            task_menu: None,
            task_jobs,
            task_waiting: Vec::new(),
            google,
            pending: None,
            event_menu: None,
            drag: None,
            given: None,
            search: None,
            search_jobs,
            invitations: Vec::new(),
            creating: None,
            undo: None,
            undo_count: 0,
            undo_asked: Vec::new(),
            unanswered: Vec::new(),
            new_days: Vec::new(),
            came_from: None,
            answered: Vec::new(),
            restores: Vec::new(),
            half_written: Vec::new(),
            settled: Vec::new(),
            chain: Vec::new(),
            quitting: false,
            focus: None,
            error: None,
            scroll_y: 0.0,
            scroll_h: 0.0,
            surroundings: Surroundings::default(),
            next_write: 1,
            previews: 0,
            calendar_names: Vec::new(),
            last_plan: None,
            eds,
            accounts: SignIns::default(),
            account_watch,
            frozen_now,
            week_choices: vec![
                fl!("week-start-locale"),
                fl!("week-start-sunday"),
                fl!("week-start-monday"),
                fl!("week-start-saturday"),
            ],
            zone_query: String::new(),
            zone_open: false,
            started,
            first_events_logged: false,
            all_events_logged: false,
            had_copy: false,
            listed: false,
            loading_sign: loading::Sign::default(),
            saver: crate::cache::Saver::start(),
            alerts: Alerts::load(),
            hover_row: None,
            color_menu: None,
            color_writes: Vec::new(),
            toasts: Toasts::new(Message::ToastClose),
            menus,
            alerter_choices: vec![fl!("alerts-cosmic-long"), fl!("alerts-evolution-long")],
            import: None,
            adding: None,
            to_show: None,
            local_events: None,
            month_week_h: std::cell::Cell::new(0.0),
            config,
        };
        debug!("window", "started");
        let mut app = app;
        // Without libcosmic's navigation bar its margin would still be there.
        app.core.nav_bar_set_toggled(false);
        app.show_copy();
        let first = match (flags.event(), flags.day()) {
            (Some(show), _) => app.show_event(show),
            (None, Some(day)) => app.show_day(day),
            (None, None) => app.scroll_to_hours(),
        };
        let sign = app.watch_loading();
        let files = match flags.files() {
            Some(paths) => app.on_import(ImportMsg::Open(paths)),
            None => Task::none(),
        };
        (
            app,
            Task::batch([menu_actions, first, sign, files, alerts::start()]),
        )
    }

    fn dbus_activation(&mut self, msg: cosmic::dbus_activation::Message) -> Task<Message> {
        if let cosmic::dbus_activation::Details::ActivateAction { action, args } = msg.msg {
            if action == message::SHOW_EVENT
                && let Some(show) = calendar_core::show::Show::parse(&args)
            {
                return self.show_event(show);
            }
            if action == message::SHOW_DAY
                && let Some(day) = args.first().and_then(|d| d.parse().ok())
            {
                return self.show_day(day);
            }
            if action == message::OPEN_FILES {
                let paths = args.iter().map(Into::into).collect();
                return self.on_import(ImportMsg::Open(paths));
            }
        }
        Task::none()
    }

    fn on_window_resize(&mut self, _id: cosmic::iced::window::Id, width: f32, height: f32) {
        self.window = (width, height.max(HEADER_H));
    }

    fn on_escape(&mut self) -> Task<Message> {
        self.escape(false)
    }

    fn on_close_requested(&self, id: cosmic::iced::window::Id) -> Option<Message> {
        self.menus.closed(id);
        // Only the main window ends the app; menus and popups close on their own.
        self.core
            .main_window_id()
            .is_none_or(|main| main == id)
            .then_some(Message::CloseRequested)
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        view::dialog(self)
    }

    fn header_start(&self) -> Vec<Element<'_, Message>> {
        view::chrome::header_start(self)
    }

    fn header_center(&self) -> Vec<Element<'_, Message>> {
        view::chrome::header_center(self)
    }

    fn header_end(&self) -> Vec<Element<'_, Message>> {
        view::chrome::header_end(self)
    }

    fn subscription(&self) -> Subscription<Message> {
        let keys = event::listen_with(|e, status, _| match e {
            // A key a widget took (a text field) is not ours.
            IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            }) if status == event::Status::Ignored => Some(Message::Key {
                key,
                physical: physical_key,
                modifiers,
            }),
            _ => None,
        });
        let replies = Subscription::run_with(3u8, |_| {
            let rx = REPLIES
                .lock()
                .expect("replies lock")
                .take()
                .expect("the EDS receiver is set before the first subscription");
            futures::stream::unfold(rx, |rx| async move {
                let r = rx.recv().await.ok()?;
                Some((Message::Eds(r), rx))
            })
        });
        let accounts = Subscription::run_with(7u8, |_| {
            let rx = ACCOUNTS
                .lock()
                .expect("accounts lock")
                .take()
                .expect("the account receiver is set before the first subscription");
            futures::stream::unfold(rx, |rx| async move {
                let r = rx.recv().await.ok()?;
                Some((Message::Accounts(r), rx))
            })
        });
        let found = Subscription::run_with(4u8, |_| {
            let rx = FOUND
                .lock()
                .expect("answers lock")
                .take()
                .expect("the search receiver is set before the first subscription");
            rx.map(|out| match out {
                crate::search::Out::Answer(a) => Message::SearchFound(a),
                crate::search::Out::Invitations(found) => Message::InvitationsFound(found),
            })
        });
        let written = Subscription::run_with(6u8, |_| {
            let rx = WRITTEN
                .lock()
                .expect("writes lock")
                .take()
                .expect("the write receiver is set before the first subscription");
            rx.map(Message::TaskWritten)
        });
        let google = Subscription::run_with(8u8, |_| {
            let rx = GOOGLE
                .lock()
                .expect("google lock")
                .take()
                .expect("the receiver is set before the first subscription");
            rx.map(Message::Google)
        });
        let config = self
            .core
            .watch_config::<Config>(crate::APP_ID)
            .map(|u| Message::ConfigChanged(u.config));
        let tick = cosmic::iced::time::every(TICK).map(|_| Message::Tick);
        let kept = crate::reminders::watch().map(|()| Message::KeptChanged);
        let mut subs = vec![
            keys, replies, accounts, found, written, google, config, tick, kept,
        ];
        if self.quick.is_some()
            || self.editor.is_some()
            || self.search.is_some()
            || self.color_menu.is_some()
        {
            // A text field takes Escape to let go of the keyboard; the same press closes what holds it.
            subs.push(event::listen_with(|e, status, _| match e {
                IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) if status == event::Status::Captured => Some(Message::Escape),
                _ => None,
            }));
        }
        if self.drag.is_some() || self.creating.is_some() {
            subs.push(event::listen_with(|e, _, _| match e {
                IcedEvent::Mouse(cosmic::iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::PointerMoved(position))
                }
                IcedEvent::Mouse(cosmic::iced::mouse::Event::ButtonReleased(_)) => {
                    Some(Message::PointerReleased)
                }
                _ => None,
            }));
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let asked = self.asked();
        let task = self.handle(message);
        Task::batch([task, self.focus_asked(asked), self.watch_loading()])
    }

    fn view(&self) -> Element<'_, Message> {
        // Around everything, also while no drawer is open: the content keeps its place in the tree.
        // A calendar file can be dropped anywhere; the days inside take text as well.
        // Nothing is taken, and nothing marked, while a dialog is up.
        let wants = cosmic_ext_parts::transfer::Wants::new();
        let wants = if self.blocked() {
            wants
        } else {
            wants.own("text/calendar").files().not(OWN_DRAG)
        };
        let content = cosmic_ext_parts::transfer::source(
            cosmic_ext_parts::transfer::area(view::content(self), wants, |given| {
                Message::Import(ImportMsg::Dropped(given))
            }),
            self.core.main_window_id(),
            || self.drag_load(),
        )
        .on_start(Message::GaveOut);
        drawer::with(
            content,
            self.drawer.map(|d| view::drawer(self, d)),
            drawer::place(self.window.0, BESIDE_DRAWER_MIN),
        )
    }
}
