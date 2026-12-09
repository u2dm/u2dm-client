use std::sync::OnceLock;
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};

const ENV_VAR: &str = "U2DM_DEMO_TIMELINE";
const SHAPING: &str = "demo mode: reproducing real-account timeline timing";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "reproduces real-homeserver timeline delivery timing",
    combinable: true,
    flags: &[
        Flag {
            value: "deep",
            effect: "six copies of history with 60% unread",
            note: "include in ANY anchor or unread test; without it the unread run fits on screen and every other flag looks like it passes",
        },
        Flag {
            value: "slow",
            effect: "the Reset lands 1.5s after SelectedRoom",
            note: "",
        },
        Flag {
            value: "batch",
            effect: "the Reset arrives nested in a Batch",
            note: "",
        },
        Flag {
            value: "late-reset",
            effect: "a second Reset follows the first and replaces every row",
            note: "",
        },
        Flag {
            value: "drop-anchor",
            effect: "that second Reset arrives too short to hold the anchor",
            note: "deliberately excluded from `all`; asserts the timeline stays put rather than jumping to the end",
        },
        Flag {
            value: "churn",
            effect: "rows keep resizing for another second",
            note: "",
        },
        Flag {
            value: "append",
            effect: "somebody posts while the timeline is still settling",
            note: "lands above your sends still pending at the bottom, as the SDK inserts it; reopen a room holding a send-fails send to see that",
        },
        Flag {
            value: "append-mention",
            effect: "as append, and the message that lands mentions you",
            note: "excluded from `all`; combine with `deep`, so the message lands below the screen and the mention button counts it",
        },
        Flag {
            value: "prepend",
            effect: "back-pagination returns history, so every row index shifts",
            note: "",
        },
        Flag {
            value: "sync",
            effect: "the room list updates every 400ms, re-emitting SelectedRoom mid-flight",
            note: "",
        },
        Flag {
            value: "all-unread",
            effect: "every loaded message is unread, so the anchor is the top row",
            note: "excluded from `all`",
        },
        Flag {
            value: "unread-resolving",
            effect: "holds the \"Loading unread messages...\" pill while the read position is placed",
            note: "excluded from `all`",
        },
        Flag {
            value: "unread-unresolved",
            effect: "the read position cannot be placed in the loaded window, so opening the room sends no receipt",
            note: "excluded from `all`; the evidence is the `withholding the read receipt until the unread boundary resolves` line",
        },
        Flag {
            value: "unread-far",
            effect: "the first unread message is further back than the search goes, so the room opens in a window around it",
            note: "excluded from `all`; combine with `deep`, whose history is longer than the window",
        },
        Flag {
            value: "jump-far",
            effect: "the live window holds only the newest few messages, forcing a focused /context jump",
            note: "excluded from `all`",
        },
        Flag {
            value: "send-fails",
            effect: "every message sent is wedged in the queue, so the retry and discard row renders",
            note: "excluded from `all`",
        },
        Flag {
            value: "send-refused",
            effect: "every text message is refused before the send queue holds it, so the composer offers it back",
            note: "excluded from `all`",
        },
        Flag {
            value: "edit-refused",
            effect: "every edit is refused before the send queue holds it, so the composer offers the edited text back",
            note: "excluded from `all`",
        },
        Flag {
            value: "edit-fails",
            effect: "every edit of a sent message shows, then the queue wedges on it a second later: the row reverts and the composer offers the edited text back",
            note: "excluded from `all`; an edit of a message still waiting in the queue replaces it and cannot fail this way",
        },
        Flag {
            value: "all",
            effect: "slow, batch, late-reset, churn, sync, append, prepend and deep",
            note: "excludes drop-anchor, append-mention, all-unread, unread-resolving, unread-unresolved, unread-far, jump-far, send-fails, send-refused, edit-refused and edit-fails",
        },
    ],
    notes: &["unknown flags warn and are ignored, never rejected"],
};

pub const SLOW_RESET_DELAY: Duration = Duration::from_millis(1500);
pub const REPEATED_RESET_DELAY: Duration = Duration::from_millis(700);
pub const FAR_LOOKBACK: Duration = Duration::from_millis(1500);
pub const RESIZE_INTERVAL: Duration = Duration::from_millis(150);
pub const RESIZE_ROUNDS: usize = 8;
pub const ROOM_LIST_INTERVAL: Duration = Duration::from_millis(400);
pub const LATE_MESSAGE_DELAY: Duration = Duration::from_millis(300);
pub const HISTORY_PAGE: usize = 12;
pub const NEWER_PAGE: usize = 12;
pub const FOCUS_CONTEXT: usize = 15;
pub const SHORT_WINDOW: usize = 8;
pub const HISTORY_COPIES: usize = 6;
pub const UNREAD_PORTION_NUMERATOR: usize = 3;
pub const UNREAD_PORTION_DENOMINATOR: usize = 5;
pub const EDIT_REFUSAL_DELAY: Duration = Duration::from_secs(1);

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub reset_is_slow: bool,
    pub reset_is_batched: bool,
    pub reset_repeats: bool,
    pub repeat_drops_anchor: bool,
    pub rows_keep_resizing: bool,
    pub room_list_keeps_updating: bool,
    pub message_arrives_late: bool,
    pub late_message_mentions_you: bool,
    pub pagination_returns_history: bool,
    pub history_is_long: bool,
    pub read_position_precedes_history: bool,
    pub resolving_unread: bool,
    pub unread_boundary_is_unresolved: bool,
    pub first_unread_is_far: bool,
    pub window_is_short: bool,
    pub sends_fail: bool,
    pub sends_are_refused: bool,
    pub edits_are_refused: bool,
    pub edits_fail: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.reset_is_slow = true,
        "batch" => scenario.reset_is_batched = true,
        "late-reset" => scenario.reset_repeats = true,
        "drop-anchor" => {
            scenario.reset_repeats = true;
            scenario.repeat_drops_anchor = true;
        }
        "churn" => scenario.rows_keep_resizing = true,
        "append" => scenario.message_arrives_late = true,
        "append-mention" => {
            scenario.message_arrives_late = true;
            scenario.late_message_mentions_you = true;
        }
        "prepend" => scenario.pagination_returns_history = true,
        "sync" => scenario.room_list_keeps_updating = true,
        "deep" => scenario.history_is_long = true,
        "all-unread" => scenario.read_position_precedes_history = true,
        "unread-resolving" => scenario.resolving_unread = true,
        "unread-unresolved" => scenario.unread_boundary_is_unresolved = true,
        "unread-far" => scenario.first_unread_is_far = true,
        "jump-far" => scenario.window_is_short = true,
        "send-fails" => scenario.sends_fail = true,
        "send-refused" => scenario.sends_are_refused = true,
        "edit-refused" => scenario.edits_are_refused = true,
        "edit-fails" => scenario.edits_fail = true,
        "all" => {
            *scenario = Scenario {
                reset_is_slow: true,
                reset_is_batched: true,
                reset_repeats: true,
                repeat_drops_anchor: false,
                rows_keep_resizing: true,
                room_list_keeps_updating: true,
                message_arrives_late: true,
                late_message_mentions_you: false,
                pagination_returns_history: true,
                history_is_long: true,
                read_position_precedes_history: false,
                resolving_unread: false,
                unread_boundary_is_unresolved: false,
                first_unread_is_far: false,
                window_is_short: false,
                sends_fail: false,
                sends_are_refused: false,
                edits_are_refused: false,
                edits_fail: false,
            };
        }
        other => tracing::warn!(flag = other, "demo mode: unknown timeline scenario flag"),
    }
}
