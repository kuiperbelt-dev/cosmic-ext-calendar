//! What each message does.

use super::*;
use cosmic_ext_log::debug;

impl App {
    pub(super) fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            // Drawing again is all it asks.
            Message::SignDue => {}
            Message::Eds(r) => return self.on_reply(r),
            Message::Tick => {
                // The clock format may have been changed in COSMIC Settings since.
                self.clock24 = clock::from_env();
                let alerts = self.check_alerts_again(self.drawer == Some(Drawer::Settings));
                self.ask_google(false);
                // A change of the computer's zone moves the clock, places new events there and
                // reads the days again.
                let zone = eds_calendar::local_zone();
                if self.model.set_zone(zone, now_in(zone, self.frozen_now)) {
                    self.read(true);
                    self.read_tasks();
                } else {
                    let today = self.model.today;
                    let now = now_in(self.zone(), self.frozen_now);
                    self.model.tick(now);
                    if self.model.today != today {
                        self.load_invitations();
                    }
                }
                return alerts;
            }
            Message::Menu(a) => return self.on_menu(a),
            Message::Color(m) => return self.on_color(m),
            Message::RevealBy(y) => return view::reveal::scroll(y),
            Message::ToastClose(id) => self.toasts.remove(id),
            Message::UndoLocalOnly(id) => {
                self.toasts.remove(id);
                return self.undo_local_only();
            }
            Message::ListClosed => self.escape_used = true,
            Message::Escape if std::mem::take(&mut self.escape_used) => {}
            Message::Escape => return self.escape(true),
            Message::Key {
                key,
                physical,
                modifiers,
            } => {
                if let Some(task) = self.dialog_key(&key, modifiers) {
                    return task;
                }
                if let Some(a) = self
                    .keybinds
                    .iter()
                    .find(|(kb, _)| kb.matches(modifiers, &key, Some(&physical)))
                    .map(|(_, a)| *a)
                    .filter(|a| !self.blocked() || a.works_behind_dialog())
                {
                    return self.on_menu(a);
                }
            }
            Message::ViewEntity(e) => {
                if let Some(kind) = self.view_model.data::<ViewKind>(e).copied() {
                    return self.set_view(kind);
                }
            }
            Message::Go(dir) => {
                self.navigate(|m| m.go(dir));
                return Task::none();
            }
            Message::Today => {
                self.navigate(Model::go_today);
                return self.scroll_to_hours();
            }
            Message::OpenDay(d) => {
                self.model.view = ViewKind::Day;
                self.view_model = view_model(ViewKind::Day);
                self.config.view = ViewKind::Day;
                self.navigate(|m| m.go_to(d));
                return self.scroll_to_hours();
            }
            Message::OpenMonth(d) => {
                self.navigate(|m| m.go_to(d));
                return self.set_view(ViewKind::Month);
            }
            Message::PickDay(d) => {
                // Over the calendar, the sidebar took the hour grid's place, and a new grid starts at midnight.
                let covered = self.narrow() && std::mem::replace(&mut self.narrow_sidebar, false);
                self.navigate(|m| m.go_to(d));
                if covered {
                    return self.scroll_to_hours();
                }
            }
            Message::ToggleCalendar(uid) => self.toggle_calendar(uid),
            Message::Select(key) => {
                self.event_menu = None;
                self.task_focus = None;
                self.task_selected = None;
                self.task_menu = None;
                if key.is_some() {
                    self.focus = key.clone();
                }
                self.model.selected = key;
            }
            Message::Press(key) => {
                self.event_menu = None;
                self.task_focus = None;
                self.task_selected = None;
                self.task_menu = None;
                self.press(key);
            }
            Message::ResizePress(key) => self.press_resize(key),
            Message::PointerMoved(p) => {
                let mut started = false;
                if let Some(d) = &mut self.drag {
                    let o = *d.origin.get_or_insert(p);
                    d.at = p;
                    if (p.x - o.x).hypot(p.y - o.y) >= calendar_core::edit::DRAG_THRESHOLD {
                        started = !d.active;
                        d.active = true;
                    }
                }
                if let Some(c) = &mut self.creating {
                    let o = *c.origin.get_or_insert(p);
                    c.at = p;
                    if (p.x - o.x).hypot(p.y - o.y) >= calendar_core::edit::DRAG_THRESHOLD {
                        c.active = true;
                    }
                }
                if started {
                    return self.read_for_drag();
                }
            }
            Message::GiveRead(key, load) => self.given = Some((key, load)),
            // The drag inside the window is over: the event stays where it is.
            Message::GaveOut => {
                self.drag = None;
                self.given = None;
            }
            Message::Dropped(at, given) => return self.dropped(at, given),
            Message::Import(m) => return self.on_import(m),
            Message::PointerReleased => {
                if self.creating.is_some() {
                    return self.release_creating();
                }
                return self.release();
            }
            Message::Scrolled(y, height) => {
                self.scroll_h = height;
                return self.scrolled(y);
            }
            Message::NewEvent => return self.open_quick(),
            Message::Quick(m) => return self.on_quick(m),
            Message::TaskWritten(done) => return self.on_task_written(done),
            Message::Task(m) => return self.on_task(m),
            Message::KeptChanged => self.take_kept(),
            Message::EventMenu(key) => {
                if let Some(key) = &key {
                    self.model.selected = None;
                    self.task_focus = None;
                    self.task_selected = None;
                    self.task_menu = None;
                    self.focus = Some(key.clone());
                }
                self.event_menu = key;
            }
            Message::DuplicateSelected => {
                self.event_menu = None;
                return self.duplicate();
            }
            Message::EditSelected => {
                self.event_menu = None;
                if let Some(e) = self.acting_entry()
                    && !self.blocked()
                    && !self.model.is_read_only(&e.key.source)
                {
                    let form = Form::from_entry(&e, self.clock24);
                    return self.open_editor(form, Some(e));
                }
            }
            Message::DeleteSelected => {
                self.event_menu = None;
                // A task in hand goes before an event left selected under it.
                if let Some((key, _)) = self.task_focus.clone() {
                    return self.delete_task(&key);
                }
                return self.ask_delete();
            }
            Message::FormTitle(v) => self.form_edit(|f| f.title = v),
            Message::FormLocation(v) => self.form_edit(|f| f.location = v),
            Message::FormNotes(action) => self.notes_action(action),
            Message::FormCalendar(i) => {
                if let Some(ed) = &mut self.editor
                    && let Some((uid, _)) = ed.calendars.get(i)
                {
                    ed.form.calendar = uid.clone();
                }
            }
            Message::Google(answers) => return self.on_google(answers),
            Message::SwitchGoogle(account, on) => {
                if std::mem::take(&mut self.switch_pressed) {
                    self.switch_google(account, on);
                }
            }
            Message::SwitchPressed => self.switch_pressed = true,
            Message::FormAllDay(on) => {
                if std::mem::take(&mut self.switch_pressed) {
                    self.form_edit(|f| f.set_all_day(on));
                }
            }
            Message::FormStartTime(v) => {
                if let Some(ed) = &mut self.editor {
                    ed.type_start(v);
                }
            }
            Message::FormStartTimeLeft => {
                if let Some(ed) = &mut self.editor {
                    ed.settle_start();
                }
            }
            Message::FormEndTime(v) => self.form_edit(|f| f.end_time = v),
            Message::SetNewAlert(i) => {
                let before = alert_choices().get(i).copied().flatten();
                let minutes = before.and_then(|d| u32::try_from(d.num_minutes()).ok());
                self.change_settings(|c| c.new_alert = minutes);
            }
            Message::FormRepeat(i) => self.repeat_chosen(i),
            Message::FormCustom(m) => self.on_custom(m),
            Message::FormAlert(m) => self.on_alert(m),
            Message::SaveForm => return self.save_form(),
            Message::CancelEdit => return self.dismiss_editor(),
            Message::ScopePick(choice) => self.scope_pick(choice),
            Message::ScopeChosen(choice) => return self.scope_chosen(choice),
            Message::Copy(text) => return self.copy(text),
            Message::CopiedDone => self.copied = self.copied.saturating_sub(1),
            Message::FocusDialog => return widget::button::focus(dialogs::DIALOG_PRIMARY.clone()),
            Message::TellGuests => return self.tell_guests(),
            Message::PickDate(field) => return self.pick_date(field),
            Message::PickerSelect(day) => return self.picker_select(day),
            Message::PickerStep(months) => self.picker_step(months),
            Message::PickerKey(action) => return self.picker_key(action),
            Message::SlotPress { day, quarter } => self.press_slot(day, quarter),
            Message::AllDayPress(day) => return self.press_all_day(day),
            Message::NewOnDay(day) => return self.new_on_day(day),
            Message::Undo => return self.undo_change(),
            Message::UndoHide => self.hide_undo(),
            Message::ShowAdded(day) => return self.show_added(day),
            Message::UndoExpired(n) => self.undo_expired(n),
            Message::CloseRequested => return self.quit(),
            Message::QuitNow => delete::leave(),
            Message::ConfirmDelete => {
                if let Some(Pending::ConfirmDelete(entry)) = self.pending.take() {
                    return self.stage_delete(entry, Choice::This, None);
                }
            }
            Message::CancelPending => return self.cancel_pending(),
            Message::UndoAndTell => return self.undo_and_tell(),
            Message::DismissError => self.error = None,
            Message::PutBack => self.put_back(),
            Message::OpenUrl(url) => open_url(&url),
            Message::OpenAccounts => {
                if eds_calendar::online_accounts_installed() {
                    if eds_calendar::open_online_accounts().is_err() {
                        self.dialog_open = true;
                    }
                } else {
                    self.dialog_open = true;
                }
            }
            Message::CloseDialog => self.dialog_open = false,
            Message::Scroll(y) => return self.scroll_grid(y),
            Message::SetWeekStart(i) => {
                let v = match i {
                    1 => WeekStart::Sunday,
                    2 => WeekStart::Monday,
                    3 => WeekStart::Saturday,
                    _ => WeekStart::Locale,
                };
                self.change_settings(|c| c.week_start = v);
                self.apply_config(self.config.clone());
            }
            Message::SearchText(t) => self.search_text(t),
            Message::SearchFound(a) => self.search_answer(a),
            Message::InvitationsFound(found) => self.invitations = found,
            Message::ShowInvitations => return self.show_invitations(),
            Message::OpenInvitation(key) => return self.open_invitation(&key),
            Message::SearchOpen(i) => return self.search_open(i),
            Message::SearchClose => {
                self.close_search();
                return self.restore_scroll();
            }
            Message::ZoneOpen(open) => return self.open_zone_search(open),
            Message::ZoneQuery(q) => self.zone_query = q,
            // An empty name is "None".
            Message::ZonePicked(name) => {
                self.zone_query.clear();
                self.zone_open = false;
                self.change_settings(|c| {
                    c.show_second_zone = !name.is_empty();
                    c.second_zone = name;
                });
            }
            Message::ShowSecondZone(on) => self.show_second_zone(on),
            Message::UseThisComputer => return self.use_this_computer(),
            Message::CloseDrawer => self.drawer = None,
            Message::TryAgain => self.read_again(),
            Message::Accounts(list) => {
                if self.accounts.set(list) {
                    debug!("window", "an account works again");
                    self.read_everything();
                    self.ask_google(true);
                }
            }
            Message::CloseSignIn(uid) => self.accounts.close(&uid),
            // The saved view is for the next start: the one on show stays, also when a day was opened
            // without saving Day as the view.
            Message::ConfigChanged(c) => self.apply_config(c),
            Message::LocalEvents(found) => return self.local_events_answered(found),
            Message::Answer(key, answer) => self.answer(&key, answer),
            Message::FormGuests(v) => {
                if let Some(ed) = &mut self.editor {
                    ed.guests = v;
                }
            }
            Message::AlertsStarted(service) => return self.alerts_started(service),
            Message::AlertsChecked(service, running) => self.alerts_checked(service, running),
            Message::AlerterChosen(chosen) => return self.alerter_chosen(chosen),
            Message::CloseAlertsOff => self.alerts.off_line = false,
            Message::CloseAlertsMissing => self.alerts.missing_line = false,
            Message::SetAlerter(i) => {
                use eds_calendar::alerts::Alerter;
                return self.choose_alerter(if i == 1 {
                    Alerter::Evolution
                } else {
                    Alerter::Cosmic
                });
            }
            Message::Surface(a) => self.menus.send(a),
            Message::Resized(w, h) => self.window = (w, h),
        }
        Task::none()
    }
}
