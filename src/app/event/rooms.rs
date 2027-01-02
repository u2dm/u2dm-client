use super::ActionOutcome;
use crate::app::member_list::MembersEvent;
use crate::app::outsiders::Seat;
use crate::app::room_edit::{AddressOutcome, Detail};
use crate::app::room_preview::JoinedRoom;
use crate::app::space_index::{JoinOutcome, PageOutcome};
use crate::app::space_leave::SpaceLeaveOutcome;
use crate::app::upgrade_invites::Turn;
use crate::app::upgrades::{Replaced, UpgradeJoined};
use crate::commands::messages::UserMessage;
use crate::domain::banner::Banner;
use crate::domain::departure::AdminStanding;
use crate::domain::image_pack::PackId;
use crate::domain::invite_people::InviteResult;
use crate::domain::matrix_link::RoomAddress;
use crate::domain::media::PickedAttachment;
use crate::domain::outsiders::Outsider;
use crate::domain::room::RoomId;
use crate::domain::room_addresses::ServerAddresses;
use crate::domain::room_creation::CreateResult;
use crate::domain::room_edit::{RoomPicture, RoomSetting, RoomSettings};
use crate::domain::room_info::RoomAbout;
use crate::domain::room_preview::{PreviewFailure, RoomPreview};
use crate::error::AppError;
use crate::ports::matrix::PackCatalog;

pub(in crate::app) enum PreviewEvent {
    Landed {
        generation: u64,
        outcome: Result<Box<RoomPreview>, PreviewFailure>,
    },
    AvatarsReady {
        generation: u64,
        ready: usize,
    },
    JoinSettled {
        room: RoomAddress,
        name: String,
        outcome: JoinedRoom,
    },
}

impl PreviewEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::Landed { .. } => "RoomPreviewLanded",
            Self::AvatarsReady { .. } => "RoomPreviewAvatarsReady",
            Self::JoinSettled { .. } => "RoomLinkJoinSettled",
        }
    }
}

pub(in crate::app) enum UpgradeEvent {
    JoinSettled(UpgradeJoined),
    Replaced(Box<Replaced>),
    Invited { turn: Turn, outcome: InviteResult },
    InvitesRested(Turn),
}

impl UpgradeEvent {
    pub(in crate::app) const fn label(&self) -> &'static str {
        match self {
            Self::JoinSettled(_) => "UpgradeJoinSettled",
            Self::Replaced(_) => "RoomReplaced",
            Self::Invited { .. } => "UpgradeInviteAnswered",
            Self::InvitesRested(_) => "UpgradeInvitesRested",
        }
    }
}

pub(in crate::app) struct CreationSettled {
    pub(in crate::app) creation: u64,
    pub(in crate::app) outcome: CreateResult,
}

pub(in crate::app) enum PacksEvent {
    CatalogLoaded {
        generation: i32,
        catalog: PackCatalog,
    },
    ImagesReady {
        generation: i32,
        ready: usize,
    },
    GlobalFailed {
        op: u64,
        pack: PackId,
    },
}

impl PacksEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::CatalogLoaded { .. } => "PackCatalogLoaded",
            Self::ImagesReady { .. } => "PackImagesReady",
            Self::GlobalFailed { .. } => "PackGlobalFailed",
        }
    }
}

pub(in crate::app) enum DepartureEvent {
    RemovalForgotten {
        room_id: RoomId,
        name: String,
        outcome: ActionOutcome,
    },
    StandingRead {
        generation: u64,
        standing: Option<AdminStanding>,
    },
    SpaceLeft {
        space_id: RoomId,
        name: String,
        outcome: SpaceLeaveOutcome,
    },
}

impl DepartureEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::RemovalForgotten { .. } => "RemovalForgotten",
            Self::StandingRead { .. } => "SpaceAdminStandingRead",
            Self::SpaceLeft { .. } => "SpaceLeft",
        }
    }
}

pub(in crate::app) enum SpaceIndexEvent {
    Paged {
        generation: u64,
        outcome: PageOutcome,
    },
    AvatarsReady {
        generation: u64,
        ready: usize,
    },
    ChildJoinSettled {
        room_id: RoomId,
        name: String,
        outcome: JoinOutcome,
    },
}

impl SpaceIndexEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::Paged { .. } => "SpaceIndexPaged",
            Self::AvatarsReady { .. } => "SpaceIndexAvatarsReady",
            Self::ChildJoinSettled { .. } => "SpaceChildJoinSettled",
        }
    }
}

pub(in crate::app) enum RoomInfoEvent {
    Members(MembersEvent),
    AboutFetched {
        generation: u64,
        about: Option<RoomAbout>,
    },
}

impl RoomInfoEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::Members(event) => event.label(),
            Self::AboutFetched { .. } => "RoomAboutFetched",
        }
    }
}

pub(in crate::app) enum RoomBannerEvent {
    Followed {
        watch: u64,
        banner: Option<Banner>,
    },
    Fetched {
        watch: u64,
        banner: Banner,
        landed: bool,
    },
}

impl RoomBannerEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::Followed { .. } => "RoomBannerFollowed",
            Self::Fetched { .. } => "RoomBannerFetched",
        }
    }
}

pub(in crate::app) enum RoomEditEvent {
    Followed {
        form: i32,
        settings: RoomSettings,
    },
    Picked {
        form: i32,
        picture: RoomPicture,
        picked: Option<Box<PickedAttachment>>,
    },
    Written {
        request: u64,
        room_id: RoomId,
        outcome: Result<Detail, UserMessage>,
    },
    ChangedAtOnce {
        form: i32,
        request: u64,
        setting: RoomSetting,
        outcome: Result<(), UserMessage>,
    },
    AddressesFound {
        form: i32,
        request: u64,
        found: Option<ServerAddresses>,
    },
    AddressChanged {
        form: i32,
        request: u64,
        outcome: AddressOutcome,
    },
    ListingChanged {
        form: i32,
        request: u64,
        outcome: Result<(), UserMessage>,
    },
    Members(MembersEvent),
    DefaultVersionRead(Option<String>),
}

impl RoomEditEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::Followed { .. } => "RoomSettingsFollowed",
            Self::Picked { .. } => "RoomPicturePicked",
            Self::Written { .. } => "RoomSettingWritten",
            Self::ChangedAtOnce { .. } => "RoomChangedAtOnce",
            Self::AddressesFound { .. } => "RoomAddressesFound",
            Self::AddressChanged { .. } => "RoomAddressChanged",
            Self::ListingChanged { .. } => "RoomListingChanged",
            Self::Members(event) => event.label(),
            Self::DefaultVersionRead(_) => "DefaultRoomVersionRead",
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::app) enum RoleEvent {
    Answered {
        request: u64,
        outcome: ActionOutcome,
    },
    StandingRead {
        generation: u64,
        standing: Option<AdminStanding>,
    },
}

impl RoleEvent {
    pub(in crate::app) const fn label(self) -> &'static str {
        match self {
            Self::Answered { .. } => "RoleChangeAnswered",
            Self::StandingRead { .. } => "RoomAdminStandingRead",
        }
    }
}

pub(in crate::app) enum OutsiderEvent {
    Listed {
        watch: u64,
        listed: Result<Vec<Outsider>, AppError>,
    },
    AvatarsReady {
        watch: u64,
        ready: usize,
    },
    Decided {
        seat: Seat,
        request: u64,
        outcome: InviteResult,
    },
}

impl OutsiderEvent {
    pub(in crate::app) const fn label(&self) -> &'static str {
        match self {
            Self::Listed { .. } => "OutsidersListed",
            Self::AvatarsReady { .. } => "OutsiderAvatarsReady",
            Self::Decided { .. } => "OutsiderDecided",
        }
    }
}

pub(in crate::app) enum RoomActionEvent {
    NotifySettled {
        request: u64,
        room_id: RoomId,
        name: String,
        outcome: ActionOutcome,
    },
    LeaveSettled {
        room_id: RoomId,
        name: String,
        outcome: ActionOutcome,
    },
    ReadSettled {
        room_id: RoomId,
        name: String,
        outcome: ActionOutcome,
    },
    LinkResolved {
        request: i32,
        name: String,
        link: Option<String>,
    },
}

impl RoomActionEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::NotifySettled { .. } => "RoomNotifySettled",
            Self::LeaveSettled { .. } => "RoomLeaveSettled",
            Self::ReadSettled { .. } => "RoomReadSettled",
            Self::LinkResolved { .. } => "RoomLinkResolved",
        }
    }
}

pub(in crate::app) enum MessageActionEvent {
    LinkResolved {
        request: i32,
        link: Option<String>,
    },
    PinSettled {
        request: u64,
        event_id: String,
        outcome: ActionOutcome,
    },
    DeletionSettled {
        event_id: String,
        outcome: ActionOutcome,
    },
}

impl MessageActionEvent {
    pub(in crate::app) fn label(&self) -> &'static str {
        match self {
            Self::LinkResolved { .. } => "MessageLinkResolved",
            Self::PinSettled { .. } => "PinChangeSettled",
            Self::DeletionSettled { .. } => "DeletionSettled",
        }
    }
}
