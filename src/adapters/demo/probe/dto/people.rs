use u2dm_probe::view::people::{
    MentionDto, MentionsDto, PartnerPresenceDto, PersonPresenceDto, PresenceDto, ReaderDto,
    ReadersDto, TypingDto, TypistDto, UserDeviceDto, UserInfoDto,
};

use super::message;
use super::rooms::shown_banner;
use crate::adapters::demo::probe::names;
use crate::commands::view::{
    CardStatus, MentionsView, PresenceView, ReadersView, TypingView, UserCard, UserInfoView,
};
use crate::domain::presence::PresenceLine;
use crate::domain::room_info::Reader;
use crate::domain::room_roles::PowerLevel;
use crate::domain::user_info::{Moderation, Pronouns};

pub(super) fn typing(source: &TypingView) -> TypingDto {
    TypingDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        typists: source
            .typists
            .users()
            .iter()
            .map(|user| TypistDto {
                user_id: user.user_id.clone(),
                shown: user.shown(),
            })
            .collect(),
    }
}

pub(super) fn presence(source: &PresenceView) -> PresenceDto {
    PresenceDto {
        partner: source.partner.as_ref().map(|partner| PartnerPresenceDto {
            room_id: partner.room_id.to_string(),
            user_id: partner.user_id.to_string(),
            line: names::presence_line(partner.line).to_owned(),
            minutes: minutes_seen(partner.line),
        }),
        person: source.person.as_ref().map(|person| PersonPresenceDto {
            user_id: person.user_id.to_string(),
            line: names::presence_line(person.line).to_owned(),
            minutes: minutes_seen(person.line),
            status: person.status.clone(),
        }),
    }
}

const fn minutes_seen(line: PresenceLine) -> Option<u32> {
    match line {
        PresenceLine::LastSeen { minutes } => Some(minutes),
        PresenceLine::Hidden | PresenceLine::Online | PresenceLine::Away => None,
    }
}

pub(super) fn mentions(source: &MentionsView) -> MentionsDto {
    MentionsDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        offers_room: source.offers_room,
        avatars_ready: source.avatars_ready,
        rows: source
            .rows
            .iter()
            .map(|member| MentionDto {
                user_id: member.user_id.clone(),
                name: member.name.shown(&member.user_id),
            })
            .collect(),
    }
}

pub(super) fn readers(source: &ReadersView) -> ReadersDto {
    ReadersDto {
        status: names::readers_status(source.status).to_owned(),
        event_id: source
            .message
            .as_ref()
            .and_then(|message| message.event_id.clone()),
        sender: source
            .message
            .as_ref()
            .map(|message| message.sender.clone()),
        kind: source
            .message
            .as_ref()
            .map(|message| names::preview_kind(message.body.preview_kind()).to_owned()),
        total: source.total,
        has_more: source.has_more,
        pages_landed: source.pages_landed,
        avatars_ready: source.avatars_ready,
        rows: source
            .rows
            .iter()
            .map(|reader| reader_row(reader))
            .collect(),
    }
}

fn reader_row(source: &Reader) -> ReaderDto {
    ReaderDto {
        user_id: source.user_id.clone(),
        name: source.name.shown(&source.user_id),
        role: names::member_role(source.role).to_owned(),
        has_avatar_mxc: source.avatar_mxc.is_some(),
    }
}

pub(super) fn user_info(source: &UserInfoView) -> UserInfoDto {
    let card = source.card.as_ref();
    let profile = card.map(|card| &card.profile);
    let level = card.and_then(UserCard::level);
    UserInfoDto {
        open: card.is_some(),
        status: card.map(|card| card_status(card.status).to_owned()),
        room_id: card
            .and_then(|card| card.room_id.as_ref())
            .map(ToString::to_string),
        user_id: profile.map(|profile| profile.user_id.to_string()),
        name: profile.and_then(|profile| profile.name.set().map(str::to_owned)),
        has_avatar_mxc: profile.is_some_and(|profile| profile.avatar_mxc.is_some()),
        pronouns: profile.and_then(|profile| match &profile.pronouns {
            Pronouns::Known(pronouns) => Some(pronouns.clone()),
            Pronouns::Unknown => None,
        }),
        role: level.map(|level| names::member_role(level.role()).to_owned()),
        custom_role: level.and_then(PowerLevel::custom),
        role_standing: card
            .map(UserCard::role_standing)
            .map(|standing| names::role_standing(standing).to_owned()),
        membership: profile.map(|profile| names::room_membership(profile.membership).to_owned()),
        identity: profile
            .map_or("unverified", |profile| names::identity_trust(profile.trust))
            .to_owned(),
        is_self: profile.is_some_and(|profile| profile.is_self),
        link: profile.map(|profile| profile.link.clone()),
        direct_room: profile
            .and_then(|profile| profile.direct_room.as_ref().map(ToString::to_string)),
        direct: names::direct_chat(source.direct).to_owned(),
        verify: names::verify_offer(source.verify).to_owned(),
        sessions: source.sessions.as_ref().map(|devices| {
            devices
                .iter()
                .map(|device| UserDeviceDto {
                    device_id: device.device_id.clone(),
                    name: device.name.clone(),
                    trust: names::device_trust(device.trust).to_owned(),
                })
                .collect()
        }),
        ignored: profile.is_some_and(|profile| profile.ignored),
        ignore_busy: source.ignore_busy,
        may_kick: card.is_some_and(|card| card.offers(Moderation::Kick)),
        may_ban: card.is_some_and(|card| card.offers(Moderation::Ban)),
        may_unban: card.is_some_and(|card| card.offers(Moderation::Unban)),
        moderating: names::pending_moderation(source.moderating).to_owned(),
        avatars_ready: source.avatars_ready,
        banner: shown_banner(&source.banner),
        banner_busy: source.banner_busy,
        may_change_banner: source.may_change_banner,
        error: message(&source.error),
    }
}

fn card_status(status: CardStatus) -> &'static str {
    match status {
        CardStatus::Loaded => "loaded",
        CardStatus::ReadFailed => "read-failed",
        CardStatus::Retrying => "retrying",
    }
}
