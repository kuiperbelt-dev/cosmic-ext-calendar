//! The shared alert service: starting it, the choice of who alerts, and whether Evolution's notifier runs.

use std::path::PathBuf;
use std::time::Duration;

use cosmic::app::Task;
use eds_calendar::alerts::{self, Alerter, Chosen, Files, Service, Status};

use super::{App, Message, log};
use crate::fl;

/// How long Evolution's notifier may take to appear on the bus.
pub(super) const START_WAIT: Duration = Duration::from_secs(10);

/// What the window knows about the alert service.
pub struct Alerts {
    /// None until the bus has answered.
    pub service: Option<Service>,
    pub alerter: Alerter,
    /// None until the bus has said whether Evolution's notifier runs.
    pub status: Option<Status>,
    /// Evolution's notifier is being started.
    pub starting: bool,
    /// What the last choice in Settings could not do.
    pub note: Option<String>,
    /// The line that nothing alerts has been shown.
    told_off: bool,
    /// The line that says so, until it is closed or something alerts again.
    pub off_line: bool,
    /// What the window's error line was given by a choice, to take back when a later one works.
    said: Option<String>,
    /// The line that the package which shows alerts is missing, after an event was saved with one.
    pub missing_line: bool,
    files: Option<Files>,
}

impl Alerts {
    pub fn load() -> Alerts {
        let files = Files::from_env();
        Alerts {
            service: None,
            alerter: files.as_ref().map(Files::alerter).unwrap_or_default(),
            status: None,
            starting: false,
            note: None,
            told_off: false,
            off_line: false,
            said: None,
            missing_line: false,
            files,
        }
    }
}

/// True when an event or task with an alert is saved and nothing is there to show it.
fn unheard(service: Option<Service>, alerter: Alerter, has_alert: bool) -> bool {
    has_alert && service == Some(Service::Missing) && alerter == Alerter::Cosmic
}

/// Evolution's notifier; `CALENDAR_EVOLUTION_NOTIFY` names a stand-in for the check scripts.
fn program() -> PathBuf {
    std::env::var_os("CALENDAR_EVOLUTION_NOTIFY")
        .map(PathBuf::from)
        .unwrap_or_else(|| alerts::EVOLUTION_PROGRAM.into())
}

/// Starts the service off the window's thread; does nothing outside COSMIC.
pub(super) fn start() -> Task<Message> {
    cosmic::task::future(async {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let service = tokio::task::spawn_blocking(move || alerts::start(None, desktop.as_deref()))
            .await
            .unwrap_or(Service::Missing);
        Message::AlertsStarted(service)
    })
}

/// Clears the window's error line when it still says `said`.
fn take_back(error: &mut Option<String>, said: Option<String>) {
    if said.is_some() && *error == said {
        *error = None;
    }
}

impl App {
    pub(super) fn alerts_started(&mut self, service: Service) -> Task<Message> {
        log(&format!("alert service: {service:?}"));
        self.alerts.service = Some(service);
        self.check_alerts()
    }

    /// [`Self::check_alerts`] on the clock's tick, when the shared rule asks for it.
    pub(super) fn check_alerts_again(&self, settings_shown: bool) -> Task<Message> {
        let due = (self.alerts.files.as_ref())
            .is_some_and(|f| f.keeps_checking(settings_shown, self.alerts.status));
        match due {
            true => self.check_alerts(),
            false => Task::none(),
        }
    }

    /// Says that alerts are not shown, when something `has_alert` and is being saved.
    pub(super) fn say_unheard(&mut self, has_alert: bool) {
        if unheard(self.alerts.service, self.alerts.alerter, has_alert) {
            log("an alert was saved that nothing shows");
            self.alerts.missing_line = true;
        }
    }

    /// Asks, off the window's thread, whether alerts work: that the service is on the bus, starting it if
    /// it is not, and whether Evolution's notifier runs.
    pub(super) fn check_alerts(&self) -> Task<Message> {
        if matches!(self.alerts.service, None | Some(Service::NotCosmic)) {
            return Task::none();
        }
        cosmic::task::future(async {
            let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
            let (service, running) = tokio::task::spawn_blocking(move || {
                (
                    alerts::start(None, desktop.as_deref()),
                    alerts::evolution_running(None),
                )
            })
            .await
            .unwrap_or((Service::Missing, false));
            Message::AlertsChecked(service, running)
        })
    }

    pub(super) fn alerts_checked(&mut self, service: Service, running: bool) {
        let Some(files) = &self.alerts.files else {
            return;
        };
        if self.alerts.starting {
            return;
        }
        self.alerts.service = Some(service);
        self.alerts.missing_line &= service == Service::Missing;
        let status = alerts::status(files, running);
        self.alerts.alerter = files.alerter();
        if self.alerts.status != Some(status) {
            log(&format!("alerts: {status:?}"));
        }
        self.alerts.status = Some(status);
        if status == Status::EvolutionOff && !self.alerts.told_off {
            self.alerts.told_off = true;
            self.alerts.off_line = true;
        }
        self.alerts.off_line &= status == Status::EvolutionOff;
    }

    fn say_alerts(&mut self, line: String) {
        self.alerts.said = Some(line.clone());
        self.error = Some(line);
    }

    pub(super) fn choose_alerter(&mut self, alerter: Alerter) -> Task<Message> {
        let Some(files) = self.alerts.files.clone() else {
            return Task::none();
        };
        if self.alerts.starting {
            return Task::none();
        }
        self.alerts.starting = true;
        self.alerts.off_line = false;
        self.alerts.note = None;
        self.alerts.alerter = alerter;
        cosmic::task::future(async move {
            let chosen = tokio::task::spawn_blocking(move || {
                alerts::choose(&files, alerter, || {
                    alerts::start_evolution(None, &program(), START_WAIT)
                })
                .map_err(|e| e.kind())
            })
            .await
            .unwrap_or(Err(std::io::ErrorKind::Other));
            Message::AlerterChosen(chosen)
        })
    }

    /// What the choice came to. Settings shows the choice and who alerts; this adds what went wrong.
    pub(super) fn alerter_chosen(
        &mut self,
        chosen: Result<Chosen, std::io::ErrorKind>,
    ) -> Task<Message> {
        self.alerts.starting = false;
        if let Some(f) = &self.alerts.files {
            self.alerts.alerter = f.alerter();
        }
        match chosen {
            Err(e) => {
                log(&format!("alert choice not saved: {e:?}"));
                self.say_alerts(fl!("write-failed"));
            }
            Ok(Chosen::NotStarted { kept }) => {
                log("Evolution's notifier did not start");
                match kept {
                    Alerter::Cosmic => self.alerts.note = Some(fl!("alerts-not-started")),
                    Alerter::Evolution => {
                        let line = fl!("alerts-not-started-off");
                        self.alerts.note = Some(line.clone());
                        self.say_alerts(line);
                    }
                }
            }
            Ok(Chosen::Saved) => take_back(&mut self.error, self.alerts.said.take()),
        }
        self.leave_if_settled();
        self.check_alerts()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_that_works_clears_its_own_line_and_no_other() {
        let line = |s: &str| Some(s.to_string());
        for (error, said, left) in [
            (line("not started"), line("not started"), None),
            (line("not saved"), line("not started"), line("not saved")),
            (line("not saved"), None, line("not saved")),
            (None, line("not started"), None),
        ] {
            let mut shown = error.clone();
            take_back(&mut shown, said);
            assert_eq!(shown, left, "{error:?}");
        }
    }

    #[test]
    fn a_saved_alert_nothing_will_show_is_noticed() {
        let missing = Some(Service::Missing);
        assert!(unheard(missing, Alerter::Cosmic, true));
        assert!(!unheard(missing, Alerter::Cosmic, false));
        assert!(!unheard(missing, Alerter::Evolution, true));
        assert!(!unheard(Some(Service::Running), Alerter::Cosmic, true));
        assert!(!unheard(Some(Service::NotCosmic), Alerter::Cosmic, true));
        assert!(!unheard(None, Alerter::Cosmic, true));
    }
}
