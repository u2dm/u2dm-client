use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, NOTIFY, PROFILES};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{plain, room, row};
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::timeline::row::TimelineRowDump;

const BRIDGE: &str = "Discord Bridge";
const MIRA: &str = "260917004821";
const LAST_APPENDED: &str = "demo-profiles-own-plain";
const NOOR: &str = "demo-profiles-encrypted-0";

struct Speaker {
    event_id: &'static str,
    name: &'static str,
    profile_id: &'static str,
    initials: &'static str,
    has_avatar: bool,
}

const BRIDGED: [Speaker; 8] = [
    Speaker {
        event_id: "demo-profiles-bridge-0",
        name: "Mira",
        profile_id: MIRA,
        initials: "M",
        has_avatar: true,
    },
    Speaker {
        event_id: "demo-profiles-bridge-1",
        name: "Mira",
        profile_id: MIRA,
        initials: "M",
        has_avatar: true,
    },
    Speaker {
        event_id: "demo-profiles-bridge-2",
        name: "Sarah Chen",
        profile_id: "260917004822",
        initials: "SC",
        has_avatar: false,
    },
    Speaker {
        event_id: "demo-profiles-bridge-3",
        name: "Tomás",
        profile_id: "260917004823",
        initials: "T",
        has_avatar: true,
    },
    Speaker {
        event_id: "demo-profiles-bridge-4",
        name: "Mira",
        profile_id: MIRA,
        initials: "M",
        has_avatar: true,
    },
    Speaker {
        event_id: "demo-profiles-bridge-5",
        name: "",
        profile_id: "relay",
        initials: "DB",
        has_avatar: true,
    },
    Speaker {
        event_id: NOOR,
        name: "Noor",
        profile_id: "260917004824",
        initials: "N",
        has_avatar: true,
    },
    Speaker {
        event_id: "demo-profiles-encrypted-1",
        name: "Pavel",
        profile_id: "260917004825",
        initials: "P",
        has_avatar: false,
    },
];

fn of<'a>(timeline: &'a TimelineDump, event_id: &str) -> Result<&'a TimelineRowDump, Failure> {
    row(timeline, event_id).ok_or_else(|| Failure::new(format!("no row {event_id}")))
}

fn speaks_as(message: &TimelineRowDump, speaker: &Speaker) {
    let event_id = speaker.event_id;
    assert_eq!(plain(&message.sender), BRIDGE, "{event_id}");
    assert_eq!(plain(&message.profile_name), speaker.name, "{event_id}");
    assert_eq!(message.profile_id, speaker.profile_id, "{event_id}");
    assert_eq!(message.sender_initial, speaker.initials, "{event_id}");
    assert_eq!(message.has_avatar, speaker.has_avatar, "{event_id}");
    let fallback = format!("{}: ", speaker.name);
    assert!(
        !message.body.starts_with(&fallback),
        "{event_id}: {}",
        message.body
    );
}

fn your_profile(message: &TimelineRowDump) -> (String, &str, &str) {
    (
        plain(&message.profile_name),
        message.profile_id.as_str(),
        message.sender_initial.as_str(),
    )
}

#[test]
fn a_bridge_speaks_as_its_people_and_replies_and_your_own_messages_name_their_profile() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(PROFILES, "all")
            .with(NOTIFY, "profile")
            .window(900, 1400),
    )?;
    app.select_room(RUST)?;
    let timeline = app.until_timeline("every profile message and its avatar", |timeline| {
        (row(timeline, LAST_APPENDED).is_some()
            && BRIDGED
                .iter()
                .filter(|speaker| speaker.has_avatar)
                .all(|speaker| {
                    row(timeline, speaker.event_id).is_some_and(|message| message.has_avatar)
                }))
        .then(|| timeline.clone())
    })?;
    for speaker in &BRIDGED {
        speaks_as(of(&timeline, speaker.event_id)?, speaker);
    }
    assert_eq!(
        plain(&of(&timeline, "demo-profiles-bridge-3")?.body),
        "* Tomás waves from the other side of the bridge"
    );
    assert_eq!(
        plain(&of(&timeline, "demo-profiles-quotes-0")?.reply_profile),
        "Mira"
    );
    assert_eq!(
        plain(&of(&timeline, "demo-profiles-quotes-1")?.reply_profile),
        "Sarah Chen"
    );
    let night_shift = ("Night shift".to_owned(), "night-shift", "NS");
    assert_eq!(
        your_profile(of(&timeline, "demo-profiles-own-0")?),
        night_shift
    );
    assert_eq!(
        your_profile(of(&timeline, "demo-profiles-own-1")?),
        night_shift
    );
    assert_eq!(
        your_profile(of(&timeline, LAST_APPENDED)?),
        (String::new(), "", "Y")
    );

    let listed = app.until("Mira's message previewed in the room list", |view| {
        room(view, RUST)
            .filter(|listed| listed.last_message_body == "The release notes are up")
            .cloned()
    })?;
    assert_eq!(listed.last_message_profile.as_deref(), Some("Mira"));
    assert_eq!(
        listed.last_message_sender.as_deref().map(plain).as_deref(),
        Some(BRIDGE)
    );

    app.focus_composer()?;
    app.golden_of("profiles", "TimelineView")
}
