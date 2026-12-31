//! The panel applet: the clock button, and a popup with the month, the next event, and today's and tomorrow's.
//!
//! It runs beside COSMIC's own time applet. Events come from the same EDS as the window, read for the month
//! on show and for the next two days.

use cosmic_ext_log::{debug, error};
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::Duration;
use std::time::Instant;

use account_bar::Bar;
use calendar_core::accounts::affected;
use calendar_core::agenda;
use calendar_core::feed::{Asked, Feed};
use calendar_core::format::{range_label, time_label};
use calendar_core::show::Show;
use calendar_core::tasks::{Item, TaskBook, TaskKey, fold_carried, same_task};
use calendar_core::{Entry, ViewKind, locale, make_entry, names, range};
use chrono::{Datelike, Duration as Span, NaiveDate, NaiveDateTime};
use chrono_tz::Tz;
use cosmic::app::{Core, Task};
use cosmic::iced::core::window;
use cosmic::iced::{Alignment, Length, Limits, Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::widget::{self, button, column, container, icon, mouse_area, row, text};
use cosmic::{Element, theme};
use eds_calendar::sign_in::SignIns;
use eds_calendar::write::rid_of;
use eds_calendar::{EventsReply, Handle, Kind, Reply, Request, Source, clock, health};
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;

use crate::app::{UNDO_TIME, frozen_clock, now_in, open_url};
use crate::fl;
use crate::settings::Config;
use crate::task_io::{Done, Job, Step};
use crate::view::style::{self, parse_hex, with_alpha};

/// The popup's width, and the width of the trial window (`--window`).
const POPUP_W: f32 = 360.0;
const WINDOW_W: f32 = 380.0;
/// The tallest the popup gets: it fits under a panel on a screen 720 high.
const POPUP_H: f32 = 680.0;

/// The applet's own application id; the desktop file carries the same name.
pub const APPLET_ID: &str = "dev.kuiperbelt.Calendar.Applet";
/// The applet's name in the panel's lists up to version 0.1.0.
const OLD_APPLET_ID: &str = "io.github.prestonbrown.cosmic_ext_calendar_applet";
/// A tick waits this long past the minute, so it never fires just before it.
const MINUTE_MARGIN: Duration = Duration::from_millis(20);
/// The next event shows when it starts within this long.
const NEXT_HORIZON: i64 = 24;
/// A dot next to the panel clock shows when an event starts within this many minutes.
const SOON: i64 = 15;
const MAX_DOTS: usize = 3;
const DOT: f32 = 5.0;
const TIME_W: f32 = 76.0;

static REPLIES: Mutex<Option<eds_calendar::Receiver<Reply>>> = Mutex::new(None);
static ACCOUNTS: Mutex<Option<eds_calendar::Receiver<Vec<health::Account>>>> = Mutex::new(None);
static WRITTEN: Mutex<Option<UnboundedReceiver<Done>>> = Mutex::new(None);

/// Runs the applet in the panel. With `--window` the popup's content opens as an ordinary window instead, for
/// screenshots where no panel runs.
pub fn run(args: Vec<String>) -> cosmic::iced::Result {
    let window = args.iter().any(|a| a == "--window");
    if window {
        let settings = cosmic::app::Settings::default()
            .size(cosmic::iced::Size::new(380.0, 740.0))
            .resizable(None);
        return cosmic::app::run::<Applet>(settings, Flags { window });
    }
    if let Some(config) = cosmic_ext_new_id::xdg("XDG_CONFIG_HOME", ".config")
        && let Err(e) = cosmic_ext_new_id::rename_applet(&config, OLD_APPLET_ID, APPLET_ID)
    {
        cosmic_ext_log::warning!(
            "panel-not-renamed",
            "The panel still names the applet's old ID: {:?}",
            e.kind()
        );
    }
    cosmic::applet::run::<Applet>(Flags { window })
}

#[derive(Clone, Copy, Debug)]
pub struct Flags {
    window: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    Eds(Reply),
    Accounts(Vec<health::Account>),
    OpenAccounts,
    Tick,
    PopupClosed(window::Id),
    Surface(cosmic::surface::Action<Message>),
    Month(i32),
    ThisMonth,
    OpenCalendar,
    /// Opens Calendar on the card of an event of the lists.
    OpenEvent(Show),
    OpenDay(NaiveDate),
    OpenSettings,
    Join(String),
    ConfigChanged(Config),
    Toggle(TaskKey),
    TaskWritten(Done),
    UndoCheck,
    /// Another program, or this one, wrote the file of fields kept here.
    KeptChanged,
    /// The Undo of check-off number `n` has run out of time.
    UndoExpired(u64),
}

/// The last check-off, while the popup offers to take it back.
struct Checked {
    before: Box<reminders_core::Task>,
    /// The task as the check-off left it.
    left: (TaskKey, Box<reminders_core::Task>),
    number: u64,
}

pub struct Applet {
    core: Core,
    window: bool,
    popup: Option<window::Id>,
    eds: Handle,
    accounts: SignIns,
    /// Held so the watcher runs as long as the applet.
    _account_watch: health::Watch,
    zone: Tz,
    clock24: bool,
    week_start: chrono::Weekday,
    hidden: Vec<String>,
    /// Colors kept in the settings because EDS would not take them.
    colors: std::collections::BTreeMap<String, String>,
    frozen: Option<NaiveDateTime>,
    now: NaiveDateTime,
    /// A day of the month on show.
    anchor: NaiveDate,
    sources: Vec<Source>,
    month: Feed,
    agenda: Feed,
    asked: Asked,
    tasks: TaskBook,
    task_jobs: mpsc::Sender<Job>,
    writes: u64,
    checked: Option<Checked>,
    /// The circle that draws its check.
    just_checked: crate::view::tasks::Checked,
    /// Why the last change of a task was not made.
    notice: Option<String>,
    seq: u64,
    /// A calendar has answered since the start.
    answered: bool,
    /// The read whose answers are waited for, and what it fills.
    pending: Option<(u64, Fill)>,
}

/// What a read's answer fills in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fill {
    /// The month on show and the agenda of today and tomorrow.
    Both,
    /// The month on show only.
    Month,
}

/// What a new read fills in when `pending` is still unanswered: the agenda stays wanted, since only the
/// newest read is answered.
fn merged_fill(pending: Option<(u64, Fill)>, wanted: Fill) -> Fill {
    match pending {
        Some((_, Fill::Both)) => Fill::Both,
        _ => wanted,
    }
}

/// How long until the next minute begins at `now`.
fn until_next_minute(now: chrono::DateTime<chrono::Utc>) -> Duration {
    use chrono::Timelike;
    let into = Duration::new(u64::from(now.second()), now.nanosecond() % 1_000_000_000);
    Duration::from_secs(60) - into + MINUTE_MARGIN
}

fn report_extras(saved: std::io::Result<()>) {
    if saved.is_err() {
        error!("save-failed", "the local task fields could not be saved");
    }
}

fn spawn(program: &std::path::Path, args: &[&str]) -> bool {
    let spawned = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => {
            error!("start-failed", "a program could not be started");
            false
        }
    }
}

/// A program installed beside this one: the one next to it when it is there, else the one on the PATH.
fn sibling(name: &str) -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| name.into())
}

/// Starts such a program. False when it could not be started.
pub(crate) fn spawn_sibling(name: &str) -> bool {
    spawn(&sibling(name), &[])
}

impl Applet {
    fn shown(&self, uid: &str) -> bool {
        !self.hidden.iter().any(|h| h == uid)
            && self
                .sources
                .iter()
                .any(|s| s.uid == uid && s.kind == Kind::Calendar && s.enabled)
    }

    fn today(&self) -> NaiveDate {
        self.now.date()
    }

    fn read_tasks(&self) {
        let lists: Vec<Source> = self
            .sources
            .iter()
            .filter(|s| s.kind == Kind::TaskList && s.enabled)
            .cloned()
            .collect();
        if !lists.is_empty() {
            self.eds.send(Request::Tasks(lists));
        }
    }

    /// The tasks `day` lists, of the task lists that are shown.
    fn tasks_on(&self, day: NaiveDate) -> Vec<Item<'_>> {
        let mut items = self.tasks.on_day(day, self.now, |uid| {
            !self.hidden.iter().any(|h| h == uid)
                && self.sources.iter().any(|s| s.uid == uid && s.enabled)
        });
        // The popup lists what is due; the dates a repeat comes to are the window's to draw.
        items.retain(|i| !i.later);
        items
    }

    fn toggle(&mut self, key: &TaskKey) -> Task<Message> {
        let Some(source) = self.sources.iter().find(|s| s.uid == key.source).cloned() else {
            return Task::none();
        };
        self.notice = None;
        let (book, zone) = (&mut self.tasks, self.zone);
        let mut toggled = None;
        let saved = crate::reminders::change_extras(|x| {
            toggled = crate::task_ops::toggle(book, x, &source, key, zone);
        });
        report_extras(saved);
        let Some(t) = toggled else {
            return Task::none();
        };
        debug!("applet", "task changed");
        self.just_checked = t.completed.then(|| (key.clone(), Instant::now()));
        if let Some(step) = t.step {
            self.write_task(step);
        } else {
            self.writes += 1;
        }
        report_extras(crate::reminders::follow(&mut self.tasks));
        // Opening a task again is undone by checking it, so only checking off can be taken back.
        if !t.completed {
            self.checked = None;
            return Task::none();
        }
        let number = self.writes;
        let left = self.tasks.get(key);
        let left = left.map(|s| (key.clone(), Box::new(s.task.clone())));
        self.checked = left.map(|left| Checked {
            before: Box::new(t.before.task),
            left,
            number,
        });
        cosmic::task::future(async move {
            tokio::time::sleep(UNDO_TIME).await;
            Message::UndoExpired(number)
        })
    }

    fn write_task(&mut self, step: Step) {
        self.writes += 1;
        self.tasks
            .writing(self.writes, vec![step.list().to_string()]);
        let job = Job {
            id: self.writes,
            steps: vec![step],
        };
        if self.task_jobs.send(job).is_err() {
            self.tasks.wrote(self.writes);
            debug!("applet", "the task worker is gone");
        }
    }

    fn undo_check(&mut self) {
        let Some(checked) = self.checked.take() else {
            return;
        };
        let (key, left) = checked.left;
        let Some(source) = self.sources.iter().find(|s| s.uid == key.source) else {
            return;
        };
        let (book, zone) = (&mut self.tasks, self.zone);
        if let Some(now) = book.get(&key)
            && !same_task(&now.task, &left)
        {
            debug!("applet", "a task changed since was not undone");
            self.notice = Some(fl!("undo-task-changed"));
            return;
        }
        debug!("applet", "check-off undone");
        let mut step = None;
        report_extras(crate::reminders::change_extras(|x| {
            step = crate::task_ops::take_back(book, x, source, &left, *checked.before, zone);
        }));
        if let Some(step) = step {
            self.write_task(step);
        }
        report_extras(crate::reminders::follow(&mut self.tasks));
    }

    fn color_of(&self, uid: &str) -> Option<cosmic::iced::Color> {
        self.sources
            .iter()
            .find(|s| s.uid == uid)
            .and_then(|s| s.color.as_deref())
            .and_then(parse_hex)
    }

    /// Reads the days a request must cover: the month on show, and with `Fill::Both` today and tomorrow too.
    /// One request at a time: the worker answers only the last of several queued reads.
    fn read(&mut self, fill: Fill) {
        let fill = merged_fill(self.pending, fill);
        let calendars: Vec<Source> = self
            .sources
            .iter()
            .filter(|s| s.kind == Kind::Calendar && s.enabled)
            .cloned()
            .collect();
        if calendars.is_empty() {
            return;
        }
        let (mut from, mut to) = range::visible(self.anchor, ViewKind::Month, self.week_start);
        to += Span::days(1);
        if fill == Fill::Both {
            from = from.min(self.today());
            to = to.max(self.today() + Span::days(2));
        }
        self.seq += 1;
        self.pending = Some((self.seq, fill));
        let (from, to) = (
            range::day_start(from, self.zone),
            range::day_start(to, self.zone),
        );
        self.asked
            .ask(from, to, calendars.iter().map(|s| s.uid.clone()).collect());
        self.eds.send(Request::Events {
            seq: self.seq,
            from,
            to,
            zone: self.zone,
            sources: calendars,
        });
    }

    fn on_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Sources(Ok(list)) => {
                debug!("applet", "{} sources", list.len());
                let mut list = list;
                calendar_core::colors::apply(&mut list, &self.colors);
                let watch: Vec<_> = list.iter().filter(|s| s.enabled).cloned().collect();
                self.sources = list;
                let sources = &self.sources;
                let kept = |uid: &str| sources.iter().any(|s| s.uid == uid && s.enabled);
                self.month.retain(kept);
                self.agenda.retain(kept);
                self.eds.send(Request::Watch(watch));
                self.read(Fill::Both);
                self.read_tasks();
            }
            Reply::Sources(Err(e)) => debug!("applet", "EDS unavailable: {e}"),
            Reply::Changed(uid) => {
                let task_list = self
                    .sources
                    .iter()
                    .any(|s| s.uid == uid && s.kind == Kind::TaskList);
                if task_list {
                    self.read_tasks();
                } else {
                    self.read(Fill::Both);
                }
            }
            Reply::SourcesChanged => self.eds.send(Request::Sources),
            Reply::Written { .. } | Reply::Preview { .. } => {}
            Reply::Tasks(reads) => {
                let sources = &self.sources;
                let extras = crate::reminders::extras();
                let read = self.tasks.apply(reads, self.zone, &extras, |uid| {
                    sources
                        .iter()
                        .find(|s| s.uid == uid)
                        .map(|s| s.backend.clone())
                        .unwrap_or_default()
                });
                report_extras(crate::reminders::follow_uids(&mut self.tasks, &read));
                report_extras(crate::reminders::follow(&mut self.tasks));
                debug!("applet", "tasks shown");
            }
            Reply::Events(r) => self.take_events(r),
        }
    }

    /// Takes the calendars that answered, each in place of what it showed before.
    fn take_events(&mut self, r: EventsReply) {
        // Whether the range holds today and tomorrow, which the agenda lists.
        let today = self.today();
        let agenda = r.from <= range::day_start(today, self.zone)
            && r.to >= range::day_start(today + Span::days(2), self.zone);
        for (uid, read) in r.calendars {
            let Some(all) = self.asked.answer(r.from, r.to, &uid) else {
                return;
            };
            if let Ok(read) = read {
                let entries: Vec<Entry> = read
                    .events
                    .into_iter()
                    .map(|e| make_entry(e, self.zone))
                    .collect();
                if agenda {
                    self.agenda.set(uid.clone(), entries.clone());
                }
                self.month.set(uid, entries);
                if !std::mem::replace(&mut self.answered, true) {
                    debug!("applet", "first calendar shown");
                }
            }
            if all && let Some((_, fill)) = self.pending.take() {
                debug!(
                    "applet",
                    "{}",
                    match fill {
                        Fill::Both => "agenda shown",
                        Fill::Month => "month shown",
                    }
                );
            }
        }
    }

    /// Draws what the window last showed, until the calendars answer. Its tasks are left out, and the applet
    /// never writes the copy.
    fn show_copy(&mut self) {
        let Some(copy) = crate::cache::load() else {
            return;
        };
        self.sources = copy.sources;
        calendar_core::colors::apply(&mut self.sources, &self.colors);
        let mut count = 0;
        for c in copy.calendars {
            let zone = self.zone;
            let entries: Vec<Entry> = c.events.into_iter().map(|e| make_entry(e, zone)).collect();
            count += entries.len();
            self.month.set(c.uid.clone(), entries.clone());
            self.agenda.set(c.uid, entries);
        }
        debug!("applet", "copy shown: {count} events");
    }

    fn tick(&mut self) {
        let before = self.today();
        let zone = eds_calendar::local_zone();
        let zone_moved = zone != self.zone;
        self.zone = zone;
        self.now = now_in(self.zone, self.frozen);
        // The clock format may have been changed in COSMIC Settings since.
        self.clock24 = clock::from_env();
        if zone_moved || self.today() != before {
            self.anchor = self.today();
            self.read(Fill::Both);
        }
    }

    /// The zone as "New York (EST)".
    fn zone_label(&self) -> String {
        use chrono::TimeZone;
        use chrono_tz::OffsetName;
        let city = self
            .zone
            .name()
            .rsplit('/')
            .next()
            .unwrap_or("")
            .replace('_', " ");
        let at = self.zone.from_local_datetime(&self.now).earliest();
        match at.and_then(|t| t.offset().abbreviation().map(str::to_string)) {
            Some(abbr) => format!("{city} ({abbr})"),
            None => city,
        }
    }

    fn next_event(&self) -> Option<&Entry> {
        agenda::next_event(
            self.agenda.entries(),
            self.now,
            Span::hours(NEXT_HORIZON),
            |s| self.shown(s),
        )
    }

    /// The panel's clock text.
    fn clock_text(&self) -> String {
        format!(
            "{} {} {} · {}",
            names::weekday_short(self.today().weekday()),
            names::month(self.today().month())
                .chars()
                .take(3)
                .collect::<String>(),
            self.today().day(),
            time_label(self.now.time(), self.clock24)
        )
    }

    fn panel_button(&self) -> Element<'_, Message> {
        let soon = self
            .next_event()
            .filter(|e| agenda::minutes_until(e.start, self.now) <= SOON);
        let mut content = row::with_capacity(2)
            .spacing(theme::spacing().space_xxs)
            .align_y(Alignment::Center);
        if let Some(e) = soon {
            content = content.push(dot(self.color_of(&e.key.source), DOT + 2.0));
        }
        content = content.push(style::one_line(self.core.applet.text(self.clock_text())));
        let have_popup = self.popup;
        self.core
            .applet
            .button_from_element(content, false)
            .on_press_with_rectangle(move |offset, bounds| {
                if let Some(id) = have_popup {
                    Message::Surface(destroy_popup(id))
                } else {
                    Message::Surface(app_popup::<Applet>(
                        |_| Default::default(),
                        move |state: &mut Applet| {
                            let id = window::Id::unique();
                            state.popup = Some(id);
                            let mut settings = state.core.applet.get_popup_settings(
                                state.core.main_window_id().unwrap_or(window::Id::RESERVED),
                                id,
                                None,
                                None,
                                None,
                            );
                            settings.positioner.anchor_rect = Rectangle {
                                x: (bounds.x - offset.x) as i32,
                                y: (bounds.y - offset.y) as i32,
                                width: bounds.width as i32,
                                height: bounds.height as i32,
                            };
                            settings.positioner.size_limits = popup_limits();
                            settings
                        },
                        Some(Box::new(|state: &Applet| {
                            let popup = state
                                .core
                                .applet
                                .popup_container(state.popup_content())
                                .limits(popup_limits());
                            Element::from(popup).map(cosmic::Action::App)
                        })),
                    ))
                }
            })
            .into()
    }

    // The popup.

    /// The header, the month and the footer are always in view; what stands between the month and the footer
    /// scrolls when the popup would be taller than `POPUP_H`.
    fn popup_content(&self) -> Element<'_, Message> {
        let sp = theme::spacing();
        // The fixed parts have a width of their own and the list fills it: the column then lays the list
        // out last, in the height the others leave.
        let (gap, pad) = popup_spacing();
        let width = if self.window { WINDOW_W } else { POPUP_W } - 2.0 * f32::from(pad);
        let fixed = |e| container(e).width(Length::Fixed(width));
        let mut col = column::with_capacity(7)
            .spacing(gap)
            .padding(pad)
            .push(fixed(self.header()));
        for notice in self
            .accounts
            .signed_out(affected(&self.sources, &self.tasks))
        {
            col = col.push(fixed(self.signed_out_line(&notice.uid, &notice.name)));
        }
        col = col.push(fixed(self.month_grid()));
        let mut list = column::with_capacity(3)
            .spacing(gap)
            // Room for the scrollbar beside the text at the right edge.
            .padding([0, sp.space_xs, 0, 0])
            .width(Length::Fixed(width));
        if let Some(e) = self.next_event() {
            list = list.push(self.next_card(e));
        }
        list = list.push(self.day_section(fl!("today"), self.today()));
        list = list.push(self.day_section(fl!("tomorrow"), self.today() + Span::days(1)));
        col = col.push(widget::scrollable(list).width(Length::Fill));
        col = col.push(fixed(
            column::with_capacity(2)
                .spacing(gap)
                .push(style::hline())
                .push(self.footer())
                .into(),
        ));
        col.width(Length::Shrink).into()
    }

    fn header(&self) -> Element<'_, Message> {
        let sp = theme::spacing();
        let this_month = self.anchor.year() == self.today().year()
            && self.anchor.month() == self.today().month();
        let (title, sub) = if this_month {
            (
                fl!(
                    "all-day-date",
                    weekday = names::weekday_long(self.today().weekday()),
                    month = names::month(self.today().month()),
                    day = self.today().day()
                ),
                format!("{} · {}", self.today().year(), self.zone_label()),
            )
        } else {
            (
                format!(
                    "{} {}",
                    names::month(self.anchor.month()),
                    self.anchor.year()
                ),
                fl!("applet-go-today"),
            )
        };
        let titles = mouse_area(
            column::with_capacity(2)
                .push(style::one_line(text::title4(title)))
                .push(text::caption(sub)),
        )
        .on_press(Message::ThisMonth);
        row::with_capacity(4)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .push(container(titles).width(Length::Fill))
            .push(
                button::icon(icon::from_name("go-previous-symbolic")).on_press(Message::Month(-1)),
            )
            .push(button::icon(icon::from_name("go-next-symbolic")).on_press(Message::Month(1)))
            .into()
    }

    fn signed_out_line<'a>(&self, uid: &str, name: &str) -> Element<'a, Message> {
        let held = self.accounts.held(uid);
        Bar {
            message: if held {
                fl!("account-signed-out", name = name)
            } else {
                fl!("account-password", name = name)
            },
            hint: Some(crate::view::accounts::next_steps(&self.accounts, uid)),
            action: held.then(|| (fl!("sign-in"), Message::OpenAccounts)),
            close: None,
        }
        .view(true)
    }

    fn month_grid(&self) -> Element<'_, Message> {
        let weeks = range::month_weeks(self.anchor, self.week_start);
        let mut col = column::with_capacity(weeks.len() + 1).spacing(2.0);
        let mut names_row = row::with_capacity(7);
        for d in weeks[0] {
            let initial: String = names::weekday_short(d.weekday()).chars().take(1).collect();
            names_row = names_row.push(
                container(text::caption(initial))
                    .width(Length::Fill)
                    .center_x(Length::Fill),
            );
        }
        col = col.push(names_row);
        for week in weeks {
            let mut r = row::with_capacity(7);
            for d in week {
                r = r.push(self.day_cell(d));
            }
            col = col.push(r);
        }
        col.into()
    }

    fn day_cell(&self, d: NaiveDate) -> Element<'_, Message> {
        let colors = agenda::dots(self.month.entries(), d, MAX_DOTS, |s| self.shown(s));
        let mut dots = row::with_capacity(MAX_DOTS)
            .spacing(2.0)
            .height(Length::Fixed(DOT));
        for uid in colors {
            dots = dots.push(dot(self.color_of(&uid), DOT));
        }
        let number = style::day_number(
            d.day(),
            d == self.today(),
            d.month() != self.anchor.month(),
            28.0,
        );
        let cell = container(
            column::with_capacity(2)
                .align_x(Alignment::Center)
                .push(number)
                .push(dots),
        )
        .center_x(Length::Fill);
        button::custom(cell)
            .padding(0)
            .width(Length::Fill)
            .class(theme::Button::AppletMenu)
            .on_press(Message::OpenDay(d))
            .into()
    }

    fn next_card<'a>(&'a self, e: &'a Entry) -> Element<'a, Message> {
        let sp = theme::spacing();
        let mins = agenda::minutes_until(e.start, self.now);
        let (hours, rest) = (mins / 60, mins % 60);
        let when = if mins >= 60 {
            fl!("applet-next-hours", hours = hours, minutes = rest)
        } else {
            fl!("applet-next-minutes", minutes = mins)
        };
        let source = self
            .sources
            .iter()
            .find(|s| s.uid == e.key.source)
            .map(|s| s.name.as_str())
            .unwrap_or("");
        let mut details = column::with_capacity(3)
            .width(Length::Fill)
            .push(text::caption_heading(when))
            .push(style::one_line(text::heading(title_of(e))))
            .push(style::one_line(text::caption(format!(
                "{} · {source}",
                range_label(e.start.time(), e.end.time(), self.clock24)
            ))));
        details = details.spacing(2.0);
        let mut r = row::with_capacity(3)
            .spacing(sp.space_s)
            .align_y(Alignment::Center)
            .push(stripe(self.color_of(&e.key.source), 44.0))
            .push(details);
        if !e.event.conference.is_empty() {
            r = r.push(
                button::suggested(fl!("join"))
                    .leading_icon(icon::from_name("camera-video-symbolic").size(16))
                    .on_press(Message::Join(e.event.conference.clone())),
            );
        }
        container(r)
            .padding(sp.space_xs)
            .width(Length::Fill)
            .class(theme::Container::Card)
            .into()
    }

    fn day_section(&self, title: String, day: NaiveDate) -> Element<'_, Message> {
        let sp = theme::spacing();
        let list = agenda::day_list(self.agenda.entries(), day, |s| self.shown(s));
        let tasks = self.tasks_on(day);
        let mut col = column::with_capacity(list.len() + tasks.len() + 2).spacing(sp.space_xxxs);
        // Right after a check-off, Undo takes the place of today's count, so the popup keeps its height.
        let right: Element<'_, Message> = if self.checked.is_some() && day == self.today() {
            button::standard(fl!("applet-undo-check"))
                .on_press(Message::UndoCheck)
                .into()
        } else {
            text::caption(if !list.is_empty() {
                fl!("applet-count", count = list.len())
            } else if tasks.is_empty() {
                fl!("applet-nothing")
            } else {
                String::new()
            })
            .into()
        };
        let mut head = row::with_capacity(2)
            .align_y(Alignment::Center)
            .push(text::caption_heading(title).width(Length::Fill))
            .push(right);
        // Today's row is as high as Undo, so it does not move the list when it comes.
        if day == self.today() {
            head = head.height(Length::Fixed(sp.space_l.into()));
        }
        col = col.push(head);
        if let Some(notice) = self.notice.as_ref().filter(|_| day == self.today()) {
            col = col.push(text::caption(notice.clone()));
        }
        // Events come first; several overdue tasks are one row below today's own.
        let mut tasks = tasks;
        let overdue = fold_carried(&mut tasks, None);
        for e in list {
            col = col.push(self.event_row(e));
        }
        for t in tasks {
            col = col.push(self.task_row(t));
        }
        if overdue > 0 {
            col = col.push(self.overdue_row(day, overdue));
        }
        col.into()
    }

    fn event_row<'a>(&'a self, e: &'a Entry) -> Element<'a, Message> {
        let sp = theme::spacing();
        let past =
            !e.event.all_day && e.end <= self.now || e.event.all_day && e.last < self.today();
        let when = if e.event.all_day {
            fl!("all-day")
        } else {
            time_label(e.start.time(), self.clock24)
        };
        let dim = move |t: &cosmic::Theme| {
            let c: cosmic::iced::Color = t.cosmic().on_bg_color().into();
            cosmic::iced::widget::container::Style {
                text_color: Some(if past { with_alpha(c, 0.55) } else { c }),
                ..Default::default()
            }
        };
        let line = container(
            row::with_capacity(3)
                .spacing(sp.space_xs)
                .align_y(Alignment::Center)
                .push(
                    container(text::body(when))
                        .width(Length::Fixed(TIME_W))
                        .align_x(Alignment::End),
                )
                .push(stripe(self.color_of(&e.key.source), 22.0))
                .push(style::one_line(text::body(title_of(e))).width(Length::Fill)),
        )
        .class(theme::Container::custom(dim));
        let show = Show {
            source: e.key.source.clone(),
            uid: e.key.uid.clone(),
            rid: rid_of(&e.event),
            start: e.event.start_utc(),
        };
        cosmic::applet::menu_button(line)
            .padding([2.0, 0.0])
            .on_press(Message::OpenEvent(show))
            .into()
    }

    /// "6 overdue tasks", which opens the day in Calendar.
    fn overdue_row<'a>(&'a self, day: NaiveDate, count: usize) -> Element<'a, Message> {
        let words =
            text::body(fl!("tasks-overdue", count = count)).class(theme::Text::Custom(|t| {
                cosmic::iced::widget::text::Style {
                    color: Some(t.cosmic().destructive_text_color().into()),
                    ..Default::default()
                }
            }));
        let line = row::with_capacity(2)
            .spacing(theme::spacing().space_xs)
            .push(widget::space::horizontal().width(TIME_W))
            .push(words);
        cosmic::applet::menu_button(line)
            .padding([2.0, 0.0])
            .on_press(Message::OpenDay(day))
            .into()
    }

    /// A task: its time, the check circle, its title and the word "Task".
    fn task_row<'a>(&'a self, item: Item<'a>) -> Element<'a, Message> {
        let sp = theme::spacing();
        let done = item.task.done;
        let when = item
            .time
            .map(|t| time_label(t, self.clock24))
            .unwrap_or_default();
        let writable = self
            .tasks
            .caps(&item.key.source)
            .is_some_and(|c| c.writable);
        let press = writable.then(|| Message::Toggle(item.key.clone()));
        let title = style::one_line(text::body(item.task.title.clone())).width(Length::Fill);
        let title = if done {
            title.class(theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                color: Some(with_alpha(t.cosmic().on_bg_color().into(), 0.55)),
                ..Default::default()
            }))
        } else if item.overdue {
            title.class(theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                color: Some(t.cosmic().destructive_text_color().into()),
                ..Default::default()
            }))
        } else {
            title
        };
        row::with_capacity(4)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .push(
                container(text::body(when))
                    .width(Length::Fixed(TIME_W))
                    .align_x(Alignment::End),
            )
            .push(crate::view::tasks::circle(
                self.color_of(&item.key.source),
                crate::view::tasks::done_look(&self.just_checked, &item.key, done),
                press,
            ))
            .push(title)
            .push(text::caption(fl!("quick-task")))
            .into()
    }

    fn footer(&self) -> Element<'_, Message> {
        let sp = theme::spacing();
        let mut open = button::standard(fl!("applet-open"))
            .on_press(Message::OpenCalendar)
            .width(Length::Fill);
        let mut date_time = button::standard(fl!("applet-date-time"))
            .on_press(Message::OpenSettings)
            .width(Length::Fill);
        // The roomy density's buttons fit beside each other only without their icons.
        if !roomy() {
            open = open.leading_icon(icon::from_name("x-office-calendar-symbolic").size(16));
            date_time = date_time
                .leading_icon(icon::from_name("preferences-system-time-symbolic").size(16));
        }
        row::with_capacity(2)
            .spacing(if roomy() { sp.space_xxs } else { sp.space_xs })
            .push(open)
            .push(date_time)
            .into()
    }
}

/// Whether the density is the one with more room than standard.
fn roomy() -> bool {
    theme::spacing().space_l > 32
}

/// The gap between the popup's parts and the space around them: tighter for the roomy density, where the
/// theme's larger ones would leave the list no height.
fn popup_spacing() -> (u16, u16) {
    let sp = theme::spacing();
    if roomy() {
        (sp.space_xs, sp.space_s)
    } else {
        (sp.space_s, sp.space_m)
    }
}

fn popup_limits() -> Limits {
    Limits::NONE
        .min_height(1.0)
        .min_width(POPUP_W)
        .max_width(POPUP_W)
        .max_height(POPUP_H)
}

fn title_of(e: &Entry) -> String {
    if e.event.summary.trim().is_empty() {
        fl!("untitled")
    } else {
        e.event.summary.clone()
    }
}

/// A round dot in a calendar's color, or the accent.
fn dot<'a>(color: Option<cosmic::iced::Color>, size: f32) -> Element<'a, Message> {
    container(widget::space::horizontal().width(size))
        .height(Length::Fixed(size))
        .class(theme::Container::custom(move |t| {
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Background::Color(
                    color.unwrap_or_else(|| t.cosmic().accent.base.into()),
                )),
                border: cosmic::iced::Border {
                    radius: (size / 2.0).into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

/// The colored bar at the left of an event.
fn stripe<'a>(color: Option<cosmic::iced::Color>, height: f32) -> Element<'a, Message> {
    container(widget::space::horizontal().width(style::STRIPE_W))
        .height(Length::Fixed(height))
        .class(theme::Container::custom(move |t| {
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Background::Color(
                    color.unwrap_or_else(|| t.cosmic().accent.base.into()),
                )),
                border: cosmic::iced::Border {
                    radius: style::radius(t).into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

impl cosmic::Application for Applet {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = APPLET_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, flags: Flags) -> (Self, Task<Message>) {
        crate::fl::init();
        let config = Config::load();
        let zone = eds_calendar::local_zone();
        let frozen = frozen_clock();
        let now = now_in(zone, frozen);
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
        let (task_jobs, written) = crate::task_io::start();
        *WRITTEN.lock().expect("writes lock") = Some(written);
        let mut tasks = TaskBook::default();
        tasks.show = config.show_tasks;
        tasks.show_completed = config.show_completed;
        debug!("applet", "started");
        let applet = Applet {
            core,
            window: flags.window,
            popup: None,
            eds,
            accounts: SignIns::default(),
            _account_watch: account_watch,
            zone,
            clock24: clock::from_env(),
            week_start: locale::week_start(config.week_start),
            hidden: config.hidden,
            colors: config.colors,
            frozen,
            now,
            anchor: now.date(),
            sources: Vec::new(),
            month: Feed::default(),
            agenda: Feed::default(),
            asked: Asked::default(),
            answered: false,
            tasks,
            task_jobs,
            writes: 0,
            checked: None,
            just_checked: None,
            notice: None,
            seq: 0,
            pending: None,
        };
        let mut applet = applet;
        applet.show_copy();
        (applet, Task::none())
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        let replies = Subscription::run_with(4u8, |_| {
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
        let config = self
            .core
            .watch_config::<Config>(crate::APP_ID)
            .map(|u| Message::ConfigChanged(u.config));
        // One tick as each minute begins, so the clock text changes with the panel's own.
        let tick = Subscription::run_with(5u8, |_| {
            futures::stream::unfold((), |()| async {
                tokio::time::sleep(until_next_minute(chrono::Utc::now())).await;
                Some((Message::Tick, ()))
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
        let kept = crate::reminders::watch().map(|()| Message::KeptChanged);
        Subscription::batch([replies, accounts, written, config, tick, kept])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Eds(r) => self.on_reply(r),
            Message::Accounts(list) => {
                if self.accounts.set(list) {
                    debug!("applet", "an account works again");
                    self.eds.send(Request::Sources);
                }
            }
            Message::OpenAccounts => {
                if eds_calendar::open_online_accounts().is_err() {
                    // The window says which package is missing.
                    error!("open-failed", "Online Accounts could not be started");
                    spawn_sibling("cosmic-ext-calendar");
                }
            }
            Message::Tick => self.tick(),
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    self.notice = None;
                    if (self.anchor.year(), self.anchor.month())
                        != (self.today().year(), self.today().month())
                    {
                        self.anchor = self.today();
                        self.read(Fill::Month);
                    }
                }
            }
            Message::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Surface(a));
            }
            Message::Month(dir) => {
                self.anchor = range::add_months(self.anchor, dir);
                self.read(Fill::Month);
            }
            Message::ThisMonth => {
                if self.anchor.month() != self.today().month()
                    || self.anchor.year() != self.today().year()
                {
                    self.anchor = self.today();
                    self.read(Fill::Month);
                }
            }
            Message::OpenCalendar => {
                debug!("applet", "opening Calendar");
                spawn_sibling("cosmic-ext-calendar");
            }
            Message::OpenEvent(show) => {
                let words = show.words();
                let mut args = vec!["--show-event"];
                args.extend(words.iter().map(String::as_str));
                spawn(&sibling("cosmic-ext-calendar"), &args);
            }
            Message::OpenDay(day) => {
                let args = ["--show-day", &day.to_string()];
                spawn(&sibling("cosmic-ext-calendar"), &args);
            }
            Message::OpenSettings => {
                spawn(std::path::Path::new("cosmic-settings"), &["time"]);
            }
            Message::Join(url) => open_url(&url),
            Message::Toggle(key) => return self.toggle(&key),
            Message::UndoCheck => self.undo_check(),
            Message::KeptChanged => report_extras(crate::reminders::take_kept(&mut self.tasks)),
            Message::UndoExpired(n) => {
                if self.checked.as_ref().is_some_and(|c| c.number == n) {
                    self.checked = None;
                }
            }
            Message::TaskWritten(done) => {
                self.tasks.wrote(done.id);
                if let Some(text) = crate::task_ops::failed_text(&done) {
                    self.checked = None;
                    self.notice = Some(text);
                }
                self.read_tasks();
            }
            Message::ConfigChanged(c) => {
                self.week_start = locale::week_start(c.week_start);
                self.hidden = c.hidden;
                if c.colors != self.colors {
                    self.colors = c.colors;
                    self.eds.send(Request::Sources);
                }
                self.tasks.show = c.show_tasks;
                self.tasks.show_completed = c.show_completed;
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        if self.window {
            return container(self.popup_content())
                .max_height(POPUP_H)
                .class(theme::Container::Background)
                .into();
        }
        Element::from(self.core.applet.autosize_window(self.panel_button()))
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Message> {
        widget::space::horizontal().into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        if self.window {
            None
        } else {
            Some(cosmic::applet::style())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_read_never_replaces_a_pending_agenda_read() {
        assert_eq!(merged_fill(Some((3, Fill::Both)), Fill::Month), Fill::Both);
        assert_eq!(merged_fill(Some((3, Fill::Month)), Fill::Both), Fill::Both);
        assert_eq!(
            merged_fill(Some((3, Fill::Month)), Fill::Month),
            Fill::Month
        );
        assert_eq!(merged_fill(None, Fill::Month), Fill::Month);
    }
}
