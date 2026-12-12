use std::mem;
use std::sync::Arc;

use super::event::AppEvent;
use super::input::EventSender;
use super::lifecycle::AppPhase;
use super::task_group::TaskGroup;
use crate::commands::messages::UserMessageKind;
use crate::commands::view::{StandbyView, WithoutWindow};
use crate::domain::settings::BackgroundPreferences;
use crate::ports::background::{
    BackgroundGrant, BackgroundPort, BackgroundRefusal, BackgroundRule,
};
use crate::ports::output::AppOutputPort;

type Answer = Result<BackgroundGrant, BackgroundRefusal>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Permission {
    Unasked,
    Granted,
    Denied,
}

impl Permission {
    const fn before_asking(rule: BackgroundRule) -> Self {
        match rule {
            BackgroundRule::Free => Self::Granted,
            BackgroundRule::NeedsPermission => Self::Unasked,
            BackgroundRule::Unsupported => Self::Denied,
        }
    }

    const fn after(answer: Answer) -> Self {
        match answer {
            Ok(BackgroundGrant { runs: false, .. }) | Err(BackgroundRefusal::Denied) => {
                Self::Denied
            }
            Ok(_)
            | Err(
                BackgroundRefusal::NoPortal
                | BackgroundRefusal::NotInstalled
                | BackgroundRefusal::Failed,
            ) => Self::Granted,
        }
    }
}

pub(super) struct StartUnchanged {
    pub(super) starts_at_login: bool,
    pub(super) why: UserMessageKind,
}

pub(super) struct Standby {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    port: Arc<dyn BackgroundPort>,
    requests: TaskGroup,
    rule: BackgroundRule,
    permission: Permission,
    preferences: BackgroundPreferences,
    starts_at_login: bool,
    asking: bool,
    shown: StandbyView,
}

impl Standby {
    pub(super) fn new(
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
        port: Arc<dyn BackgroundPort>,
        preferences: BackgroundPreferences,
    ) -> Self {
        let rule = port.rule();
        let mut standby = Self {
            output,
            events,
            port,
            requests: TaskGroup::new("background-requests"),
            rule,
            permission: Permission::before_asking(rule),
            preferences,
            starts_at_login: preferences.start_at_login,
            asking: false,
            shown: StandbyView::default(),
        };
        standby.ask_for_what_is_missing();
        standby
    }

    pub(super) const fn view(&self) -> StandbyView {
        self.shown
    }

    pub(super) fn follow(&mut self, phase: AppPhase) {
        let view = self.view_in(phase);
        if self.shown == view {
            return;
        }
        tracing::debug!(?phase, without_window = ?view.without_window, "what closing the window does changed");
        self.shown = view;
        self.output
            .publish(Box::new(move |state| state.standby = view));
    }

    fn view_in(&self, phase: AppPhase) -> StandbyView {
        let denied = self.permission == Permission::Denied;
        let without_window = if denied || !self.preferences.keep_running {
            WithoutWindow::Quits
        } else if phase.runs_unattended() {
            WithoutWindow::Runs
        } else {
            WithoutWindow::NeedsWindow
        };
        let offered = self.rule != BackgroundRule::Unsupported;
        StandbyView {
            without_window,
            offered,
            denied: offered && denied && self.preferences.keep_running,
        }
    }

    pub(super) fn set_preferences(&mut self, preferences: BackgroundPreferences) {
        let before = mem::replace(&mut self.preferences, preferences);
        if before == preferences {
            return;
        }
        if preferences.keep_running && !before.keep_running {
            self.permission = Permission::before_asking(self.rule);
        }
        self.ask_for_what_is_missing();
    }

    fn ask_for_what_is_missing(&mut self) {
        let wants_to_stay = self.preferences.keep_running && self.permission == Permission::Unasked;
        let start_at_login = self.preferences.start_at_login;
        if self.asking || !(wants_to_stay || start_at_login != self.starts_at_login) {
            return;
        }
        self.asking = true;
        let port = Arc::clone(&self.port);
        self.requests.spawn_reporting(&self.events, async move {
            AppEvent::BackgroundAnswered {
                start_at_login,
                answer: port.request(start_at_login).await,
            }
        });
    }

    pub(super) fn answered(&mut self, asked: bool, answer: Answer) -> Option<StartUnchanged> {
        self.asking = false;
        if let Ok(grant) = answer {
            self.starts_at_login = grant.starts_at_login;
        }
        if self.rule == BackgroundRule::NeedsPermission {
            self.permission = Permission::after(answer);
            tracing::info!(permission = ?self.permission, "the desktop settled whether U2DM runs in the background");
        }
        if self.preferences.start_at_login != asked {
            self.ask_for_what_is_missing();
            return None;
        }
        (self.starts_at_login != asked).then(|| StartUnchanged {
            starts_at_login: self.starts_at_login,
            why: why_unchanged(answer),
        })
    }

    pub(super) async fn shutdown(&mut self) {
        self.requests.shutdown().await;
    }
}

const fn why_unchanged(answer: Answer) -> UserMessageKind {
    match answer {
        Err(BackgroundRefusal::NoPortal) => UserMessageKind::StartAtLoginNoPortal,
        Err(BackgroundRefusal::NotInstalled) => UserMessageKind::StartAtLoginNotInstalled,
        Err(BackgroundRefusal::Denied) => UserMessageKind::BackgroundNotAllowed,
        Ok(_) | Err(BackgroundRefusal::Failed) => UserMessageKind::StartAtLoginFailed,
    }
}
