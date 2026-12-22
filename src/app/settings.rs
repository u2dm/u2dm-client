mod change;
mod ignored;
mod profiles;
mod rules;

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::watch;

use self::ignored::IgnoredUsers;
use self::profiles::SavedProfiles;
use self::rules::NotificationRules;
use super::event::{ActionOutcome, AppEvent, RuleSlot, SettingsEvent};
use super::input::EventSender;
use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::ui::{ProfileCommand, RuleCommand};
use crate::commands::view::{
    DownloadedMedia, SettingsDialog, SettingsLayout, SettingsPage, SettingsView, Toast,
};
use crate::domain::call::devices::DeviceChoices;
use crate::domain::media::{MediaUsage, PickedAttachment};
use crate::domain::member_name::MemberName;
use crate::domain::profile_book::ProfileBook;
use crate::domain::server_rules::ServerRules;
use crate::domain::settings::quick_reactions::QuickReactionChange;
use crate::domain::settings::{SettingChange, SettingFlag, Settings};
use crate::domain::shortcut::ShortcutChange;
use crate::domain::user_info::UserId;
use crate::ports::matrix::{MediaPort, ProfilePort, ServerRulesPort, UserInfoPort};
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;
use crate::ports::settings::SettingsPort;

pub(super) struct PagePorts {
    pub(super) media: Option<Arc<dyn MediaPort>>,
    pub(super) rules: Option<Arc<dyn ServerRulesPort>>,
    pub(super) people: Option<Arc<dyn UserInfoPort>>,
}

pub(super) struct SettingsController {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    values: Settings,
    unsaved: bool,
    lane: Option<watch::Sender<Settings>>,
    saves: TaskGroup,
    storage: TaskGroup,
    dialog: Option<SettingsDialog>,
    last_page: SettingsPage,
    media_cleared: u64,
    rules: NotificationRules,
    ignored: IgnoredUsers,
    profiles: SavedProfiles,
}

impl SettingsController {
    pub(super) fn new(
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
        port: Arc<dyn SettingsPort>,
        loaded: Settings,
        files: Arc<dyn MediaFilePort>,
    ) -> Self {
        let (lane, changes) = watch::channel(loaded.clone());
        let mut saves = TaskGroup::new("settings-saves");
        saves.spawn(save_newest(port, events.clone(), changes));
        Self {
            output,
            rules: NotificationRules::new(events.clone()),
            ignored: IgnoredUsers::new(events.clone()),
            profiles: SavedProfiles::new(events.clone(), files),
            events,
            values: loaded,
            unsaved: false,
            lane: Some(lane),
            saves,
            storage: TaskGroup::new("settings-storage"),
            dialog: None,
            last_page: SettingsPage::default(),
            media_cleared: 0,
        }
    }

    pub(super) const fn values(&self) -> &Settings {
        &self.values
    }

    pub(super) fn shows(&self, page: SettingsPage) -> bool {
        self.dialog.is_some_and(|dialog| dialog.shows(page))
    }

    pub(super) fn open(&mut self, at: Option<SettingsPage>, ports: PagePorts) {
        if self.dialog.is_some() {
            if let Some(page) = at {
                self.show_page(page, ports);
            }
            return;
        }
        let page = at.unwrap_or(self.last_page);
        tracing::debug!(?page, listing = at.is_none(), "opening the settings dialog");
        self.dialog = Some(SettingsDialog {
            page,
            listing: at.is_none(),
            ..SettingsDialog::default()
        });
        if at.is_some() {
            self.last_page = page;
            self.enter(page, ports);
        }
        self.publish();
    }

    pub(super) fn close(&mut self) {
        if self.dialog.take().is_none() {
            return;
        }
        tracing::debug!("closing the settings dialog");
        self.rules.stop();
        self.ignored.stop();
        self.profiles.leave_page();
        self.publish();
    }

    pub(super) fn show_page(&mut self, page: SettingsPage, ports: PagePorts) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        if dialog.shows(page) {
            return;
        }
        tracing::debug!(?page, "showing a settings page");
        let left = (!dialog.listing).then_some(dialog.page);
        dialog.page = page;
        dialog.listing = false;
        dialog.forget_failures();
        self.last_page = page;
        if let Some(left) = left {
            self.leave(left);
        }
        self.enter(page, ports);
        self.publish();
    }

    pub(super) fn show_list(&mut self) {
        let Some(dialog) = self
            .dialog
            .as_mut()
            .filter(|dialog| !dialog.listing && dialog.layout == SettingsLayout::Stacked)
        else {
            return;
        };
        tracing::debug!("showing the list of settings pages");
        dialog.listing = true;
        dialog.forget_failures();
        let left = dialog.page;
        self.leave(left);
        self.publish();
    }

    pub(super) fn set_layout(&mut self, layout: SettingsLayout, ports: PagePorts) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        if dialog.layout == layout {
            return;
        }
        tracing::debug!(?layout, "the settings dialog changed its layout");
        dialog.layout = layout;
        let entered = (layout == SettingsLayout::SideBySide && dialog.listing).then(|| {
            dialog.listing = false;
            dialog.page
        });
        if let Some(page) = entered {
            self.enter(page, ports);
        }
        self.publish();
    }

    fn enter(&mut self, page: SettingsPage, ports: PagePorts) {
        match (page, ports) {
            (SettingsPage::Media, PagePorts { media, .. }) => self.measure_media(media),
            (
                SettingsPage::Notifications,
                PagePorts {
                    rules: Some(port), ..
                },
            ) => self.rules.start(port),
            (
                SettingsPage::Privacy,
                PagePorts {
                    people: Some(port), ..
                },
            ) => self.ignored.start(port),
            _ => {}
        }
    }

    fn leave(&mut self, page: SettingsPage) {
        match page {
            SettingsPage::Notifications => self.rules.stop(),
            SettingsPage::Privacy => self.ignored.stop(),
            SettingsPage::Profiles => self.profiles.leave_page(),
            _ => {}
        }
    }

    pub(super) fn begin_profiles(&mut self, port: Arc<dyn ProfilePort>) {
        self.profiles.begin(port);
        self.publish();
    }

    pub(super) fn change_profile(&mut self, command: ProfileCommand) {
        match command {
            ProfileCommand::Save(edit) => self.profiles.save(edit),
            ProfileCommand::Remove(id) => self.profiles.remove(id),
            ProfileCommand::PickAvatar => self.profiles.pick_avatar(),
            ProfileCommand::DropPickedAvatar => self.profiles.drop_picked_avatar(),
        }
        self.publish();
    }

    pub(super) fn profiles_followed(&mut self, generation: u64, book: ProfileBook) {
        self.profiles.followed(generation, book);
        self.publish();
    }

    pub(super) fn profile_book(&self) -> Option<&ProfileBook> {
        self.profiles.book()
    }

    pub(super) fn profile_written(
        &mut self,
        generation: u64,
        request: u64,
        outcome: ActionOutcome,
        avatar: Option<String>,
    ) {
        let shown = self.shows(SettingsPage::Profiles);
        if let Some(failure) = self
            .profiles
            .written(generation, request, outcome, avatar, shown)
        {
            show_toast(
                self.output.as_ref(),
                Toast::Error(UserMessage::new(failure)),
            );
        }
        self.publish();
    }

    pub(super) fn profile_avatar_picked(
        &mut self,
        generation: u64,
        picked: Option<Box<PickedAttachment>>,
    ) {
        self.profiles.avatar_picked(generation, picked);
        self.publish();
    }

    pub(super) fn profile_avatars_landed(&mut self, generation: u64) {
        self.profiles.avatars_landed(generation);
        self.publish();
    }

    pub(super) fn stop_ignoring(&mut self, port: Arc<dyn UserInfoPort>, user_id: UserId) {
        self.ignored.stop_ignoring(port, user_id);
        self.publish();
    }

    pub(super) fn ignored_listed(&mut self, listed: Vec<UserId>) {
        self.ignored.listed(listed);
        self.publish();
    }

    pub(super) fn ignored_named(&mut self, generation: u64, user_id: UserId, name: MemberName) {
        self.ignored.named(generation, user_id, name);
        self.publish();
    }

    pub(super) fn unignored(&mut self, request: u64, user_id: &UserId, outcome: ActionOutcome) {
        self.ignored.unignored(request, user_id, outcome);
        if outcome == ActionOutcome::Failed && !self.ignored.show_failure(user_id) {
            show_toast(
                self.output.as_ref(),
                Toast::Error(UserMessage::about(
                    UserMessageKind::UnignoreFailed,
                    &self.ignored.shown_name(user_id),
                )),
            );
        }
        self.publish();
    }

    pub(super) fn change_rule(&mut self, port: Arc<dyn ServerRulesPort>, command: RuleCommand) {
        match command {
            RuleCommand::SetAccountNotifications(on) => self.rules.set_account(port, on),
            RuleCommand::SetRoomDefault(rooms, mode) => {
                self.rules.set_room_default(port, rooms, mode);
            }
            RuleCommand::AddKeyword(keyword) => self.rules.add_keyword(port, keyword),
            RuleCommand::RemoveKeyword(keyword) => self.rules.remove_keyword(port, keyword),
        }
        self.publish();
    }

    pub(super) fn rules_followed(&mut self, rules: ServerRules) {
        self.rules.followed(rules);
        self.publish();
    }

    pub(super) fn rule_written(&mut self, request: u64, slot: &RuleSlot, outcome: ActionOutcome) {
        self.rules.written(request, slot, outcome);
        if outcome == ActionOutcome::Failed && !self.rules.show_failure() {
            show_toast(
                self.output.as_ref(),
                Toast::Error(UserMessage::new(
                    UserMessageKind::NotificationRulesNotChanged,
                )),
            );
        }
        self.publish();
    }

    fn measure_media(&mut self, media: Option<Arc<dyn MediaPort>>) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        if matches!(dialog.storage, DownloadedMedia::Clearing(_)) {
            return;
        }
        let Some(media) = media else {
            dialog.storage = DownloadedMedia::Unknown;
            return;
        };
        self.storage.spawn_reporting(&self.events, async move {
            let usage = match media.cache_usage().await {
                Ok(usage) => Some(usage),
                Err(e) => {
                    tracing::warn!("the downloaded media could not be measured: {e}");
                    None
                }
            };
            AppEvent::Settings(SettingsEvent::MediaMeasured(usage))
        });
    }

    pub(super) fn media_measured(&mut self, usage: Option<MediaUsage>) {
        let Some(dialog) = self
            .dialog
            .as_mut()
            .filter(|dialog| !matches!(dialog.storage, DownloadedMedia::Clearing(_)))
        else {
            return;
        };
        dialog.storage = usage.map_or(DownloadedMedia::Unknown, DownloadedMedia::Measured);
        self.publish();
    }

    pub(super) fn clear_media(&mut self, media: Option<Arc<dyn MediaPort>>, keep: Vec<PathBuf>) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        let (DownloadedMedia::Measured(usage), Some(media)) = (dialog.storage, media) else {
            tracing::debug!("not clearing downloaded media that is not measured");
            return;
        };
        tracing::info!(keeping = keep.len(), "clearing downloaded media");
        dialog.storage = DownloadedMedia::Clearing(usage);
        dialog.clear_failed = false;
        self.storage.spawn_reporting(&self.events, async move {
            let outcome = media.clear_cache(keep).await.map_err(|e| {
                tracing::warn!("the downloaded media could not be cleared: {e}");
                UserMessageKind::DownloadedMediaNotCleared
            });
            AppEvent::Settings(SettingsEvent::MediaCleared(outcome))
        });
        self.publish();
    }

    pub(super) fn media_cleared(
        &mut self,
        outcome: Result<MediaUsage, UserMessageKind>,
        media: Option<Arc<dyn MediaPort>>,
    ) {
        self.media_cleared = self.media_cleared.wrapping_add(1);
        let clearing = self
            .dialog
            .as_mut()
            .filter(|dialog| matches!(dialog.storage, DownloadedMedia::Clearing(_)));
        match outcome {
            Ok(usage) => {
                if let Some(dialog) = clearing {
                    dialog.storage = DownloadedMedia::Measured(usage);
                }
            }
            Err(kind) => {
                if let Some(dialog) = clearing {
                    dialog.storage = DownloadedMedia::Measuring;
                }
                if !self.show_clear_failure() {
                    show_toast(self.output.as_ref(), Toast::Error(UserMessage::new(kind)));
                }
                self.measure_media(media);
            }
        }
        self.publish();
    }

    fn show_clear_failure(&mut self) -> bool {
        let Some(dialog) = self
            .dialog
            .as_mut()
            .filter(|dialog| dialog.shows(SettingsPage::Media))
        else {
            return false;
        };
        dialog.clear_failed = true;
        true
    }

    pub(super) fn change(&mut self, change: SettingChange) {
        if !self.values.apply(change) {
            return;
        }
        tracing::info!(?change, "a setting changed");
        if matches!(change, SettingChange::Flag(SettingFlag::StartAtLogin, _))
            && let Some(dialog) = self.dialog.as_mut()
        {
            dialog.start_problem = UserMessageKind::None;
        }
        self.save_and_publish();
    }

    pub(super) fn start_stays(&mut self, starts_at_login: bool, why: UserMessageKind) {
        self.change(SettingChange::Flag(
            SettingFlag::StartAtLogin,
            starts_at_login,
        ));
        let showing = self
            .dialog
            .as_mut()
            .filter(|dialog| dialog.shows(SettingsPage::Notifications));
        if let Some(dialog) = showing {
            dialog.start_problem = why;
        } else {
            show_toast(self.output.as_ref(), Toast::Error(UserMessage::new(why)));
        }
        self.publish();
    }

    pub(super) fn change_quick_reactions(&mut self, change: &QuickReactionChange) {
        if !self.values.change_quick_reactions(change.clone()) {
            return;
        }
        tracing::info!(?change, "the quick reactions changed");
        self.save_and_publish();
    }

    pub(super) fn change_shortcut(&mut self, change: ShortcutChange) {
        match self.values.change_shortcut(change) {
            Ok(false) => {}
            Ok(true) => {
                tracing::info!(?change, "a shortcut changed");
                self.save_and_publish();
            }
            Err(refusal) => tracing::warn!(?change, ?refusal, "not changing a shortcut"),
        }
    }

    pub(super) fn remember_devices(&mut self, devices: DeviceChoices) {
        if self.values.remember_devices(devices) {
            tracing::debug!("remembering the call devices you chose");
            self.save_and_publish();
        }
    }

    pub(super) fn save_failed(&mut self) {
        self.unsaved = true;
        if self.dialog.is_none() {
            show_toast(
                self.output.as_ref(),
                Toast::Error(UserMessage::new(UserMessageKind::SettingsNotSaved)),
            );
        }
        self.publish();
    }

    pub(super) fn save_recovered(&mut self) {
        tracing::info!("the settings are saved again");
        self.unsaved = false;
        self.publish();
    }

    pub(super) fn close_with_session(&mut self) -> SettingsView {
        self.storage.cancel_and_detach();
        self.rules.forget_session();
        self.ignored.forget_session();
        self.profiles.forget_session();
        self.dialog = None;
        self.last_page = SettingsPage::default();
        self.view()
    }

    pub(super) async fn shutdown(&mut self) {
        self.lane = None;
        self.saves.drain().await;
        self.storage.shutdown().await;
        self.rules.shutdown().await;
        self.ignored.shutdown().await;
        self.profiles.shutdown().await;
    }

    fn save_and_publish(&self) {
        if let Some(lane) = &self.lane {
            lane.send_replace(self.values.clone());
        }
        self.publish();
    }

    fn view(&self) -> SettingsView {
        SettingsView {
            values: self.values.clone(),
            unsaved: self.unsaved,
            dialog: self.dialog,
            media_cleared: self.media_cleared,
            rules: self.rules.view(),
            ignored: self.ignored.view(),
            profiles: self.profiles.view(),
        }
    }

    fn publish(&self) {
        let shown = self.view();
        self.output
            .publish(Box::new(move |view| view.settings = shown));
    }
}

async fn save_newest(
    port: Arc<dyn SettingsPort>,
    events: EventSender,
    mut changes: watch::Receiver<Settings>,
) {
    let mut failing = false;
    while changes.changed().await.is_ok() {
        let newest = changes.borrow_and_update().clone();
        let heard = match port.save(&newest).await {
            Ok(()) => failing.then_some(SettingsEvent::SaveRecovered),
            Err(e) => {
                tracing::warn!("the settings could not be saved: {e}");
                Some(SettingsEvent::SaveFailed)
            }
        };
        failing = matches!(heard, Some(SettingsEvent::SaveFailed));
        if let Some(event) = heard
            && events.send(AppEvent::Settings(event)).is_err()
        {
            tracing::debug!("the app stopped before hearing how the settings were saved");
        }
    }
}
