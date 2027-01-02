use std::collections::{HashMap, HashSet};
use std::future::pending;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::data;
use super::pace::sleep;
use crate::domain::message::{MessageBody, ReplyInfo, RichText, TimelineMessage};
use crate::domain::thread::{LatestReply, ThreadSummaries, ThreadSummary};

const ENV_VAR: &str = "U2DM_DEMO_THREADS";
const SHAPING: &str = "demo mode: shaping how threads load";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes how a room's threads are learnt and how an opened one loads",
    combinable: true,
    flags: &[
        Flag {
            value: "long",
            effect: "every thread holds its replies twelve times over and opens with the newest 20",
            note: "the older ones load as you scroll back to the first message",
        },
        Flag {
            value: "slow",
            effect: "the summaries arrive ~1.5s after the room opens, and a thread takes as long to open",
            note: "",
        },
        Flag {
            value: "fails",
            effect: "nothing of a thread can be loaded the first time it is opened",
            note: "Retry opens it",
        },
        Flag {
            value: "outdated",
            effect: "a thread opens without its newest reply the first time, as it does when the homeserver does not answer",
            note: "Retry brings it",
        },
        Flag {
            value: "arrives",
            effect: "somebody replies ~1s after a room or a thread opens: in the open thread, else in the room's newest one",
            note: "",
        },
        Flag {
            value: "unlisted",
            effect: "the homeserver lists no threads, so a first message shows the summary that came with it",
            note: "",
        },
    ],
    notes: &[
        "the fixture's threads are in !ohio:demo.local: a message names its thread's first message under `thread`",
        "until the room hides them, its timeline shows thread replies too, each quoting the one before unless it has a quote of its own",
    ],
};
const SLOW_ANSWER: Duration = Duration::from_millis(1500);
const ARRIVAL_DELAY: Duration = Duration::from_secs(1);
const REPLY_COPIES: usize = 12;
pub const NEWEST_REPLIES: usize = 20;

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub are_long: bool,
    pub answer_slowly: bool,
    pub first_opening_fails: bool,
    pub first_opening_is_outdated: bool,
    pub reply_arrives: bool,
    pub are_unlisted: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "long" => scenario.are_long = true,
        "slow" => scenario.answer_slowly = true,
        "fails" => scenario.first_opening_fails = true,
        "outdated" => scenario.first_opening_is_outdated = true,
        "arrives" => scenario.reply_arrives = true,
        "unlisted" => scenario.are_unlisted = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn pause() {
    if scenario().answer_slowly {
        sleep(SLOW_ANSWER).await;
    }
}

pub async fn next_arrival() {
    if !scenario().reply_arrives {
        pending::<()>().await;
    }
    sleep(ARRIVAL_DELAY).await;
}

static OPENED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub fn opens_for_the_first_time(root: &str) -> bool {
    OPENED
        .lock()
        .is_ok_and(|mut opened| opened.insert(root.to_owned()))
}

pub fn apply_scenario(messages: &mut Vec<TimelineMessage>) {
    if !scenario().are_long {
        return;
    }
    for root in threads_by_newest_reply(messages) {
        lengthen(messages, &root);
    }
}

fn lengthen(messages: &mut Vec<TimelineMessage>, root: &str) {
    let replies: Vec<TimelineMessage> = messages
        .iter()
        .filter(|message| message.thread_root.as_deref() == Some(root))
        .cloned()
        .collect();
    let copies = (2..=REPLY_COPIES).flat_map(|copy| {
        replies
            .iter()
            .map(move |reply| copied(reply, copy))
            .collect::<Vec<_>>()
    });
    let end = messages
        .iter()
        .rposition(|message| message.thread_root.as_deref() == Some(root))
        .map_or(messages.len(), |newest| newest.saturating_add(1));
    drop(messages.splice(end..end, copies));
}

fn copied(reply: &TimelineMessage, copy: usize) -> TimelineMessage {
    let named = |id: &String| format!("{id}-again-{copy}");
    let body = match &reply.body {
        MessageBody::Text(text) if text.html().is_none() => {
            MessageBody::Text(RichText::plain(format!("{} ({copy})", text.plain)))
        }
        other => other.clone(),
    };
    TimelineMessage {
        unique_id: named(&reply.unique_id),
        event_id: reply.event_id.as_ref().map(named),
        body,
        reactions: Vec::new(),
        ..reply.clone()
    }
}

fn threads_by_newest_reply(messages: &[TimelineMessage]) -> Vec<String> {
    let mut roots: Vec<String> = Vec::new();
    for root in messages
        .iter()
        .rev()
        .filter_map(|message| message.thread_root.as_ref())
    {
        if !roots.contains(root) {
            roots.push(root.clone());
        }
    }
    roots
}

pub fn newest_thread(messages: &[TimelineMessage]) -> Option<String> {
    threads_by_newest_reply(messages).into_iter().next()
}

pub fn in_thread(mut history: Vec<TimelineMessage>, root: &str) -> Vec<TimelineMessage> {
    history.retain(|message| {
        message.event_id.as_deref() == Some(root) || message.thread_root.as_deref() == Some(root)
    });
    for message in &mut history {
        message.is_first_unread = false;
    }
    history
}

pub fn in_room(mut history: Vec<TimelineMessage>) -> Vec<TimelineMessage> {
    quote_the_one_before(&mut history);
    if scenario().are_unlisted {
        let summaries = summaries(&history);
        for message in &mut history {
            let summary = message
                .event_id
                .as_ref()
                .and_then(|event_id| summaries.get(event_id));
            message.thread = summary.cloned();
        }
    }
    history
}

fn quote_the_one_before(history: &mut [TimelineMessage]) {
    let roots: HashSet<String> = history
        .iter()
        .filter_map(|message| message.thread_root.clone())
        .collect();
    let mut newest: HashMap<String, ReplyInfo> = HashMap::new();
    for message in history {
        if message.reply.is_none()
            && let Some(root) = &message.thread_root
        {
            message.reply = newest.get(root).cloned();
        }
        let Some(event_id) = message.event_id.clone() else {
            continue;
        };
        let thread = message
            .thread_root
            .clone()
            .unwrap_or_else(|| event_id.clone());
        if roots.contains(&thread) {
            newest.insert(thread, data::quote_of(event_id, message));
        }
    }
}

pub fn listed(history: &[TimelineMessage]) -> ThreadSummaries {
    if scenario().are_unlisted {
        return ThreadSummaries::new();
    }
    summaries(history)
}

fn summaries(history: &[TimelineMessage]) -> ThreadSummaries {
    let mut summaries = ThreadSummaries::new();
    for message in history {
        let (Some(root), Some(event_id)) = (&message.thread_root, &message.event_id) else {
            continue;
        };
        let summary = summaries.entry(root.clone()).or_insert(ThreadSummary {
            replies: 0,
            latest: None,
        });
        summary.replies = summary.replies.saturating_add(1);
        summary.latest = Some(latest_reply(event_id, message));
    }
    summaries
}

fn latest_reply(event_id: &str, message: &TimelineMessage) -> LatestReply {
    let ReplyInfo {
        event_id,
        sender,
        profile,
        kind,
        body,
    } = data::quote_of(event_id.to_owned(), message);
    LatestReply {
        event_id,
        sender,
        profile,
        is_own: message.is_own,
        kind,
        body,
    }
}
