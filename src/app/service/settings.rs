use super::AppService;
use crate::app::event::{ActionOutcome, SettingsEvent};
use crate::app::settings::PagePorts;
use crate::commands::ui::SettingsCommand;
use crate::commands::view::SettingsPage;
use crate::domain::settings::{
    Appearance, MediaPreferences, Messaging, ReactionPreferences, Settings,
};
use crate::domain::user_info::IgnoreChange;
use crate::ports::background::{BackgroundGrant, BackgroundRefusal};

impl AppService {
    pub(super) fn spread_settings(&mut self) {
        let Settings {
            appearance:
                Appearance {
                    theme: _,
                    motion: _,
                    clock: _,
                },
            messaging:
                Messaging {
                    send_key: _,
                    receipts,
                    typing_notices,
                    share_presence,
                },
            timeline,
            reactions:
                ReactionPreferences {
                    quick: _,
                    skin_tone: _,
                },
            alerts,
            calls,
            remembered_devices: _,
            media:
                MediaPreferences {
                    auto_load: _,
                    play_animations: _,
                    voice_in_a_row,
                },
            background,
            shortcuts: _,
        } = *self.settings.values();
        self.active_timeline.set_receipts(receipts);
        self.room_info.set_receipts(receipts);
        self.typing.set_notices(typing_notices);
        self.presence.set_sharing(share_presence);
        self.notifications.set_alerts(alerts);
        self.calls.set_alerts(alerts, &self.room_directory);
        self.calls.set_preferences(calls);
        self.active_timeline.set_row_filter(timeline);
        self.audio.set_in_a_row(voice_in_a_row);
        self.standby.set_preferences(background);
        self.tell_session_media_loading();
    }

    pub(super) fn tell_session_media_loading(&self) {
        if let Some(session) = self.held_session.running() {
            session
                .media
                .set_auto_load(self.settings.values().media.auto_load);
        }
    }

    fn page_ports(&self) -> PagePorts {
        PagePorts {
            media: self.port(|session| &session.media),
            rules: self.port(|session| &session.server_rules),
            people: self.port(|session| &session.user_info),
        }
    }

    pub(super) fn handle_settings_command(&mut self, command: SettingsCommand) {
        match command {
            SettingsCommand::Open(page) => {
                let keyring_needs_you = self.keyring.has_unsaved_session();
                let page = page.or_else(|| keyring_needs_you.then_some(SettingsPage::Privacy));
                let ports = self.page_ports();
                self.settings.open(page, ports);
            }
            SettingsCommand::CloseSettings => self.settings.close(),
            SettingsCommand::ShowPage(page) => {
                let ports = self.page_ports();
                self.settings.show_page(page, ports);
            }
            SettingsCommand::ShowList => self.settings.show_list(),
            SettingsCommand::Layout(layout) => {
                let ports = self.page_ports();
                self.settings.set_layout(layout, ports);
            }
            SettingsCommand::Rule(command) => {
                if let Some(port) = self.port(|session| &session.server_rules) {
                    self.settings.change_rule(port, command);
                }
            }
            SettingsCommand::Profile(command) => self.settings.change_profile(command),
            SettingsCommand::StopIgnoring(user_id) => {
                if let Some(port) = self.port(|session| &session.user_info) {
                    self.settings.stop_ignoring(port, user_id);
                }
            }
            SettingsCommand::ClearDownloadedMedia => {
                let media = self.port(|session| &session.media);
                let playing = [self.audio.playing_file(), self.viewer.viewed_file()];
                self.settings
                    .clear_media(media, playing.into_iter().flatten().collect());
            }
            SettingsCommand::QuickReactions(change) => {
                self.settings.change_quick_reactions(&change);
            }
            SettingsCommand::Shortcut(change) => self.settings.change_shortcut(change),
            SettingsCommand::Change(change) => {
                let loaded_automatically = self.settings.values().media.auto_load;
                self.settings.change(change);
                self.spread_settings();
                if self.settings.values().media.auto_load != loaded_automatically {
                    self.active_timeline.recheck_media();
                }
            }
        }
        self.leave_unsaved_session_to_settings();
    }

    pub(super) fn settle_background(
        &mut self,
        asked: bool,
        answer: Result<BackgroundGrant, BackgroundRefusal>,
    ) {
        if let Some(unchanged) = self.standby.answered(asked, answer) {
            self.settings
                .start_stays(unchanged.starts_at_login, unchanged.why);
            self.spread_settings();
        }
    }

    pub(super) fn handle_settings_event(&mut self, event: SettingsEvent) {
        match event {
            SettingsEvent::SaveFailed => self.settings.save_failed(),
            SettingsEvent::SaveRecovered => self.settings.save_recovered(),
            SettingsEvent::DevicesChosen(devices) => self.settings.remember_devices(*devices),
            SettingsEvent::MediaMeasured(usage) => self.settings.media_measured(usage),
            SettingsEvent::RulesChanged(rules) => self.settings.rules_followed(*rules),
            SettingsEvent::RuleWritten {
                request,
                slot,
                outcome,
            } => self.settings.rule_written(request, &slot, outcome),
            SettingsEvent::IgnoredListed(listed) => self.settings.ignored_listed(listed),
            SettingsEvent::IgnoredNamed {
                generation,
                user_id,
                name,
            } => self.settings.ignored_named(generation, user_id, name),
            SettingsEvent::Unignored {
                request,
                user_id,
                outcome,
            } => {
                self.settings.unignored(request, &user_id, outcome);
                if outcome == ActionOutcome::Done {
                    self.user_info
                        .ignore_changed_elsewhere(&user_id, IgnoreChange::Unignore);
                }
            }
            SettingsEvent::ProfilesFollowed { generation, book } => {
                self.settings.profiles_followed(generation, *book);
                if let Some(book) = self.settings.profile_book() {
                    self.sending_profiles.global_followed(book);
                }
            }
            SettingsEvent::RoomProfilesFollowed { watch, book } => {
                self.sending_profiles.room_followed(watch, *book);
            }
            SettingsEvent::RoomDefaultWritten { request, outcome } => {
                self.sending_profiles.default_written(request, outcome);
            }
            SettingsEvent::ProfileWritten {
                generation,
                request,
                outcome,
                avatar,
            } => self
                .settings
                .profile_written(generation, request, outcome, avatar),
            SettingsEvent::ProfileAvatarPicked { generation, picked } => {
                self.settings.profile_avatar_picked(generation, picked);
            }
            SettingsEvent::ProfileAvatarsLanded { generation } => {
                self.settings.profile_avatars_landed(generation);
                self.sending_profiles.avatars_landed();
            }
            SettingsEvent::RoomProfileAvatarsLanded => self.sending_profiles.avatars_landed(),
            SettingsEvent::MediaCleared(outcome) => {
                let media = self.port(|session| &session.media);
                self.settings.media_cleared(outcome, media);
                self.active_timeline.recheck_media();
            }
        }
    }
}
