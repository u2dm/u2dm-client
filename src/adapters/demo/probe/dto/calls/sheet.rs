use u2dm_probe::view::calls::sheet::{CallSheetDto, DeviceTestDto, SheetPreviewDto};

use super::call_devices;
use crate::adapters::demo::probe::names;
use crate::commands::view::{
    CallSheetView, JoinOffer, JoinRefusal, PreviewTrouble, SheetPreview, TestPhase,
};
use crate::domain::member_name::NamedUser;

pub(super) fn call_sheet(sheet: &CallSheetView) -> CallSheetDto {
    CallSheetDto {
        serial: sheet.serial,
        room_id: sheet.room_id.to_string(),
        room_name: sheet.room_name.clone(),
        direct: sheet.direct,
        offer: offer_word(sheet.offer).to_owned(),
        refusal: offer_refusal(sheet.offer).map(str::to_owned),
        video: sheet.video,
        people: sheet.people,
        others: sheet.others.iter().map(NamedUser::shown).collect(),
        devices: sheet.devices.as_ref().map(call_devices),
        microphone: sheet.proposed.microphone,
        camera: sheet.proposed.camera,
        preview: sheet.preview.as_ref().map(sheet_preview),
        tests: sheet.tests.offered(),
        test: sheet.tests.running().map(|test| DeviceTestDto {
            kind: names::call_device_kind(test.kind).to_owned(),
            phase: match test.phase {
                TestPhase::Starting => "starting",
                TestPhase::Running => "running",
                TestPhase::Failed => "failed",
                TestPhase::Lost => "lost",
            }
            .to_owned(),
            level: test.level,
        }),
        leaving: sheet
            .leaving
            .as_ref()
            .map(|leaving| leaving.room_id.to_string()),
        leaving_name: sheet
            .leaving
            .as_ref()
            .map(|leaving| leaving.room_name.clone()),
        ended: sheet.ended,
    }
}

fn sheet_preview(preview: &SheetPreview) -> SheetPreviewDto {
    let (state, call, trouble) = match preview {
        SheetPreview::Starting => ("starting", None, None),
        SheetPreview::Local(_) => ("local", None, None),
        SheetPreview::InCall { room_name, .. } => ("in-call", Some(room_name.clone()), None),
        SheetPreview::Elsewhere { room_name } => ("elsewhere", Some(room_name.clone()), None),
        SheetPreview::Failed(trouble) => ("failed", None, Some(preview_trouble_word(*trouble))),
    };
    SheetPreviewDto {
        state: state.to_owned(),
        feed: preview.feed().map(ToString::to_string),
        call,
        trouble: trouble.map(str::to_owned),
    }
}

const fn preview_trouble_word(trouble: PreviewTrouble) -> &'static str {
    match trouble {
        PreviewTrouble::NoCamera => "no-camera",
        PreviewTrouble::NotStarted => "not-started",
        PreviewTrouble::Stopped => "stopped",
    }
}

pub(super) const fn offer_refusal(offer: JoinOffer) -> Option<&'static str> {
    match offer {
        JoinOffer::Refused(refusal) => Some(refusal_word(refusal)),
        JoinOffer::Start | JoinOffer::Join | JoinOffer::InCall => None,
    }
}

pub(super) const fn offer_word(offer: JoinOffer) -> &'static str {
    match offer {
        JoinOffer::Start => "start",
        JoinOffer::Join => "join",
        JoinOffer::InCall => "in-call",
        JoinOffer::Refused(_) => "refused",
    }
}

pub(super) const fn refusal_word(refusal: JoinRefusal) -> &'static str {
    match refusal {
        JoinRefusal::NotBuilt => "not-built",
        JoinRefusal::MediaBroken => "media-broken",
        JoinRefusal::NoServer => "no-server",
        JoinRefusal::ServerRefused => "server-refused",
        JoinRefusal::NotAllowed => "not-allowed",
        JoinRefusal::SessionUnverified => "session-unverified",
    }
}
