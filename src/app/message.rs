//! The window's messages, menu actions and key bindings.

use std::collections::HashMap;

use calendar_core::EventKey;
use calendar_core::show::Show;
use chrono::NaiveDate;
use cosmic::iced::Point;
use cosmic::iced::core::keyboard::{Key, Modifiers, key::Named};
use cosmic::iced::keyboard;
use cosmic::widget::menu::{self, KeyBind};
use cosmic::widget::segmented_button;
use cosmic::widget::toaster::ToastId;
use eds_calendar::Reply;
use eds_calendar::alerts::{Chosen, Service};

use super::ColorMsg;

use cosmic::widget::text_editor;

use crate::editing::{Choice, DateField};

use crate::settings::Config;

/// The command line, as the single-instance hand-over takes it: at most one thing to show.
#[derive(Default)]
pub struct Cli {
    show: Option<(ShowCommand, Vec<String>)>,
}

impl Cli {
    pub fn show_event(show: &Show) -> Cli {
        Cli {
            show: Some((ShowCommand(SHOW_EVENT), show.words().to_vec())),
        }
    }

    /// Calendar files to open, by their full paths.
    pub fn open_files(paths: Vec<String>) -> Cli {
        Cli {
            show: Some((ShowCommand(OPEN_FILES), paths)),
        }
    }

    pub(super) fn files(&self) -> Option<Vec<std::path::PathBuf>> {
        let (command, words) = self.show.as_ref()?;
        (command.0 == OPEN_FILES).then(|| words.iter().map(Into::into).collect())
    }

    pub fn show_day(day: NaiveDate) -> Cli {
        Cli {
            show: Some((ShowCommand(SHOW_DAY), vec![day.to_string()])),
        }
    }

    pub(super) fn event(&self) -> Option<Show> {
        let (command, words) = self.show.as_ref()?;
        Show::parse(words).filter(|_| command.0 == SHOW_EVENT)
    }

    pub(super) fn day(&self) -> Option<NaiveDate> {
        let (command, words) = self.show.as_ref()?;
        words
            .first()?
            .parse()
            .ok()
            .filter(|_| command.0 == SHOW_DAY)
    }
}

pub const SHOW_EVENT: &str = "show-event";
pub const SHOW_DAY: &str = "show-day";
pub const OPEN_FILES: &str = "open-files";

#[derive(Clone, Debug)]
pub struct ShowCommand(&'static str);

impl std::fmt::Display for ShowCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl cosmic::app::CosmicFlags for Cli {
    type SubCommand = ShowCommand;
    type Args = Vec<String>;

    fn action(&self) -> Option<&ShowCommand> {
        self.show.as_ref().map(|(c, _)| c)
    }

    fn args(&self) -> Vec<&str> {
        self.show
            .iter()
            .flat_map(|(_, words)| words.iter().map(String::as_str))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuAction {
    Accounts,
    CloseWindow,
    Quit,
    Today,
    Previous,
    Next,
    Refresh,
    NewEvent,
    OpenFile,
    FocusNext,
    FocusPrevious,
    OpenFocused,
    EditSelected,
    DeleteSelected,
    Undo,
    ToggleSidebar,
    Day,
    Week,
    Month,
    Year,
    Find,
    Shortcuts,
    About,
    SecondZone,
    ShowTasks,
    ShowCompleted,
    CursorLeft,
    CursorRight,
    CursorUp,
    CursorDown,
    Settings,
}

impl MenuAction {
    /// True for the keys that still work while a dialog is open; the others would change what is under it.
    pub fn works_behind_dialog(self) -> bool {
        matches!(self, MenuAction::CloseWindow | MenuAction::Quit)
    }
}

impl menu::Action for MenuAction {
    type Message = Message;

    fn message(&self) -> Message {
        Message::Menu(*self)
    }
}

/// The keys as the menus name them: one for each action, arrows as arrows. Only for showing: the toolkit writes a
/// named key by its name in the code.
pub fn menu_keybinds() -> HashMap<KeyBind, MenuAction> {
    let mut m = keybinds();
    m.retain(|k, a| match a {
        MenuAction::Shortcuts | MenuAction::Previous | MenuAction::Next => k.modifiers.len() == 1,
        _ => true,
    });
    m.into_iter()
        .map(|(mut bind, action)| {
            let arrow = match &bind.key {
                Key::Named(Named::ArrowLeft) => Some("←"),
                Key::Named(Named::ArrowRight) => Some("→"),
                Key::Named(Named::ArrowUp) => Some("↑"),
                Key::Named(Named::ArrowDown) => Some("↓"),
                _ => None,
            };
            if let Some(arrow) = arrow {
                bind.key = Key::Character(arrow.into());
            }
            (bind, action)
        })
        .collect()
}

/// Every key the window answers, each also reachable from a menu.
pub fn keybinds() -> HashMap<KeyBind, MenuAction> {
    use menu::key_bind::Modifier::{Ctrl, Shift};
    let named = |n: Named| Key::Named(n);
    let ch = |c: &str| Key::Character(c.into());
    let mut m = HashMap::new();
    let mut bind = |mods: Vec<menu::key_bind::Modifier>, key: Key, a: MenuAction| {
        m.insert(
            KeyBind {
                modifiers: mods,
                key,
            },
            a,
        );
    };
    bind(vec![Ctrl], ch("t"), MenuAction::Today);
    bind(vec![Ctrl], ch("1"), MenuAction::Day);
    bind(vec![Ctrl], ch("2"), MenuAction::Week);
    bind(vec![Ctrl], ch("3"), MenuAction::Month);
    bind(vec![Ctrl], ch("4"), MenuAction::Year);
    bind(vec![Ctrl], ch("f"), MenuAction::Find);
    bind(vec![], named(Named::ArrowLeft), MenuAction::CursorLeft);
    bind(vec![], named(Named::ArrowRight), MenuAction::CursorRight);
    bind(vec![], named(Named::ArrowUp), MenuAction::CursorUp);
    bind(vec![], named(Named::ArrowDown), MenuAction::CursorDown);
    bind(vec![], named(Named::PageUp), MenuAction::Previous);
    bind(vec![], named(Named::PageDown), MenuAction::Next);
    bind(vec![Ctrl], named(Named::ArrowLeft), MenuAction::Previous);
    bind(vec![Ctrl], named(Named::ArrowRight), MenuAction::Next);
    bind(vec![Ctrl], ch("r"), MenuAction::Refresh);
    bind(vec![Ctrl], ch("n"), MenuAction::NewEvent);
    bind(vec![Ctrl], ch("o"), MenuAction::OpenFile);
    bind(vec![Ctrl], ch("e"), MenuAction::EditSelected);
    bind(vec![Ctrl], named(Named::ArrowDown), MenuAction::FocusNext);
    bind(vec![Ctrl], named(Named::ArrowUp), MenuAction::FocusPrevious);
    bind(vec![], named(Named::Enter), MenuAction::OpenFocused);
    bind(vec![], named(Named::Delete), MenuAction::DeleteSelected);
    bind(vec![Ctrl], ch("z"), MenuAction::Undo);
    bind(vec![], named(Named::F9), MenuAction::ToggleSidebar);
    bind(vec![Ctrl], ch(","), MenuAction::Settings);
    // "?" is Shift and "/" on many layouts, and the key arrives as either.
    bind(vec![Ctrl], ch("?"), MenuAction::Shortcuts);
    bind(vec![Ctrl, Shift], ch("/"), MenuAction::Shortcuts);
    bind(vec![Ctrl], ch("w"), MenuAction::CloseWindow);
    bind(vec![Ctrl], ch("q"), MenuAction::Quit);
    m
}

#[derive(Clone, Debug)]
pub enum Message {
    Eds(Reply),
    Accounts(Vec<eds_calendar::health::Account>),
    /// Closes the sign-in bar of the account with this UID, for this run.
    CloseSignIn(String),
    Tick,
    /// Reading has lasted long enough to say so.
    SignDue,
    Menu(MenuAction),
    /// Escape that a text field has taken for itself.
    Escape,
    /// An open list took the Escape that is on its way.
    ListClosed,
    Key {
        key: Key,
        physical: keyboard::key::Physical,
        modifiers: Modifiers,
    },
    ViewEntity(segmented_button::Entity),
    Go(i32),
    Today,
    OpenDay(NaiveDate),
    /// The Month view of the month holding this day.
    OpenMonth(NaiveDate),
    PickDay(NaiveDate),
    ToggleCalendar(String),
    Select(Option<EventKey>),
    /// A press on an event: a click selects it, a drag moves it.
    Press(EventKey),
    /// A press on an event's bottom edge: a drag changes its end.
    ResizePress(EventKey),
    NewEvent,
    /// The quick add box.
    Quick(super::QuickMsg),
    TaskWritten(crate::task_io::Done),
    Task(super::TaskMsg),
    /// The file of task fields kept here has been written, by this app or another.
    KeptChanged,
    EditSelected,
    DeleteSelected,
    PointerMoved(Point),
    PointerReleased,
    /// The dragged event has been read, to be given out.
    GiveRead(EventKey, cosmic_ext_parts::transfer::Load),
    /// The dragged event has left the window and is on the pointer.
    GaveOut,
    /// Something was dropped on a day.
    Dropped(super::DropAt, cosmic_ext_parts::transfer::Given),
    /// A calendar file and the question about it.
    Import(super::ImportMsg),
    /// How far down the hour grid is, and how high it is.
    Scrolled(f32, f32),
    FormTitle(String),
    FormLocation(String),
    FormCalendar(usize),
    SwitchPressed,
    Google(Vec<crate::google::Answer>),
    /// Settings switches asking Google about an account's tasks on or off.
    SwitchGoogle(String, bool),
    FormAllDay(bool),
    FormStartTime(String),
    /// The start time field has lost the keyboard.
    FormStartTimeLeft,
    /// A press on the empty part of a day in Month.
    NewOnDay(chrono::NaiveDate),
    /// The row picked in the settings for the alert of new events.
    SetNewAlert(usize),
    FormEndTime(String),
    FormRepeat(usize),
    FormCustom(super::CustomMsg),
    FormAlert(super::AlertMsg),
    SaveForm,
    CancelEdit,
    ScopePick(Choice),
    ScopeChosen(Choice),
    /// Puts text on the clipboard and says so on the button.
    Copy(String),
    CopiedDone,
    /// Puts the keyboard on the main button of the question that is up.
    FocusDialog,
    /// Closes the undo bar.
    UndoHide,
    /// Opens or closes the right-click menu of an event.
    EventMenu(Option<EventKey>),
    DuplicateSelected,
    /// Goes to the day of what was just added.
    ShowAdded(chrono::NaiveDate),
    /// Go on with a drag whose guests are told.
    TellGuests,
    /// The date field to pick from, or close the picker when it is open on that field.
    PickDate(DateField),
    PickerSelect(NaiveDate),
    /// The picker's cursor this many months on.
    PickerStep(i32),
    PickerKey(mini_month::Action),
    /// Something done in the notes' text area.
    FormNotes(text_editor::Action),
    /// A press on an empty quarter hour of a day column.
    SlotPress {
        day: NaiveDate,
        quarter: u32,
    },
    /// A press on an empty day of the all-day row.
    AllDayPress(NaiveDate),
    /// Undo the change that waits in the bar at the bottom.
    Undo,
    /// The undo bar of change number `n` has run out of time.
    UndoExpired(u64),
    CloseRequested,
    QuitNow,
    ConfirmDelete,
    CancelPending,
    /// The yes to an undo that mails someone.
    UndoAndTell,
    DismissError,
    /// Restore, in the bar of an event that was not saved.
    PutBack,
    OpenUrl(String),
    OpenAccounts,
    CloseDialog,
    Scroll(f32),
    SetWeekStart(usize),
    CloseDrawer,
    /// Read the calendars again after one could not be read.
    TryAgain,
    SearchText(String),
    SearchFound(crate::search::Answer),
    /// Events with guests from today on, as the worker read them.
    InvitationsFound(Vec<calendar_core::Entry>),
    ShowInvitations,
    OpenInvitation(calendar_core::EventKey),
    /// Go to the match at this place in the list.
    SearchOpen(usize),
    SearchClose,
    /// Opens or closes the city search of the settings.
    ZoneOpen(bool),
    ZoneQuery(String),
    ZonePicked(String),
    ShowSecondZone(bool),
    /// Put the first-run screen away for good.
    UseThisComputer,
    ConfigChanged(Config),
    /// Accept, maybe or decline the invitation.
    Answer(EventKey, eds_calendar::Answer),
    FormGuests(String),
    /// Whether a local calendar holds any event.
    LocalEvents(bool),
    AlertsStarted(eds_calendar::alerts::Service),
    /// The place in the dropdown: COSMIC, then Evolution.
    SetAlerter(usize),
    /// Closes the line that says that alerts are off.
    CloseAlertsOff,
    CloseAlertsMissing,
    /// Whether Evolution's notifier is on the bus.
    AlertsChecked(Service, bool),
    /// A choice of who alerts has been carried out.
    AlerterChosen(Result<Chosen, std::io::ErrorKind>),
    Color(ColorMsg),
    /// How much of the open color menu is below the sidebar's end.
    RevealBy(f32),
    ToastClose(ToastId),
    /// Takes back "Use this computer only".
    UndoLocalOnly(ToastId),
    Surface(cosmic::surface::Action<Message>),
    Resized(f32, f32),
}
