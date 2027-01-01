use std::collections::HashSet;
use std::sync::Arc;

use super::avatars::spawn_avatar_batches;
use super::event::AppEvent;
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::view::{MemberListView, RosterRow, RosterStatus};
use crate::domain::room::RoomId;
use crate::domain::room_info::{MemberQuery, RosterMember, RosterSection};
use crate::ports::matrix::RoomInfoPort;

const MEMBER_PAGE: usize = 50;

pub(super) type Members = Arc<[Arc<RosterMember>]>;

pub(super) enum RosterOutcome {
    Loaded(Members),
    Failed,
}

pub(super) enum MembersEvent {
    Fetched {
        generation: u64,
        outcome: RosterOutcome,
    },
    AvatarsReady {
        generation: u64,
        ready: usize,
    },
}

impl MembersEvent {
    pub(super) const fn label(&self) -> &'static str {
        match self {
            Self::Fetched { .. } => "RoomRosterFetched",
            Self::AvatarsReady { .. } => "MemberAvatarsReady",
        }
    }

    pub(super) fn arranged(self, arrange: impl FnOnce(Members) -> Members) -> Self {
        match self {
            Self::Fetched {
                generation,
                outcome: RosterOutcome::Loaded(members),
            } => Self::Fetched {
                generation,
                outcome: RosterOutcome::Loaded(arrange(members)),
            },
            other => other,
        }
    }
}

#[derive(Default)]
enum Roster {
    #[default]
    Loading,
    Failed,
    Ready(Members),
}

impl Roster {
    const fn status(&self) -> RosterStatus {
        match self {
            Self::Loading => RosterStatus::Loading,
            Self::Failed => RosterStatus::Failed,
            Self::Ready(_) => RosterStatus::Ready,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Fetch {
    #[default]
    Idle,
    InFlight,
    InFlightThenAgain,
}

pub(super) struct MemberLoader<'a> {
    pub(super) tasks: &'a mut TaskGroup,
    pub(super) events: &'a EventSender,
    pub(super) port: Arc<dyn RoomInfoPort>,
    pub(super) room_id: &'a RoomId,
    pub(super) wrap: fn(MembersEvent) -> AppEvent,
}

impl MemberLoader<'_> {
    fn load_roster(&mut self, generation: u64) {
        let (port, room_id, wrap) = (Arc::clone(&self.port), self.room_id.clone(), self.wrap);
        self.tasks.spawn_reporting(self.events, async move {
            let outcome = match port.roster(&room_id).await {
                Ok(members) => {
                    tracing::debug!(%room_id, members = members.len(), "loaded the member list");
                    RosterOutcome::Loaded(members.into_iter().map(Arc::new).collect())
                }
                Err(e) => {
                    tracing::warn!(%room_id, "failed to load the member list: {e}");
                    RosterOutcome::Failed
                }
            };
            wrap(MembersEvent::Fetched {
                generation,
                outcome,
            })
        });
    }

    fn load_avatars(&mut self, generation: u64, mxcs: Vec<String>) {
        let wrap = self.wrap;
        let port = Arc::clone(&self.port);
        spawn_avatar_batches(self.tasks, self.events, port, mxcs, move |ready| {
            wrap(MembersEvent::AvatarsReady { generation, ready })
        });
    }
}

#[derive(Default)]
pub(super) struct MemberList {
    generation: u64,
    roster: Roster,
    fetch: Fetch,
    query: String,
    shown: usize,
    rows: Arc<[RosterRow]>,
    has_more: bool,
    pages_landed: i32,
    requested: HashSet<String>,
    avatars_ready: usize,
}

impl MemberList {
    pub(super) fn clear(&mut self) {
        *self = Self {
            generation: self.generation.wrapping_add(1),
            shown: MEMBER_PAGE,
            pages_landed: self.pages_landed,
            ..Self::default()
        };
    }

    pub(super) fn start(&mut self, mut loader: MemberLoader<'_>) {
        self.clear();
        self.fetch = Fetch::InFlight;
        loader.load_roster(self.generation);
    }

    pub(super) fn page(&mut self, loader: MemberLoader<'_>) -> bool {
        if !self.has_more {
            return false;
        }
        self.shown = self.shown.saturating_add(MEMBER_PAGE);
        self.reveal(loader);
        true
    }

    pub(super) fn filter(&mut self, loader: MemberLoader<'_>, query: String) -> bool {
        if self.query == query {
            return false;
        }
        self.query = query;
        self.shown = MEMBER_PAGE;
        self.reveal(loader);
        true
    }

    pub(super) fn retry(&mut self, mut loader: MemberLoader<'_>) -> bool {
        if !matches!(self.roster, Roster::Failed) || self.fetch != Fetch::Idle {
            return false;
        }
        self.roster = Roster::Loading;
        self.fetch = Fetch::InFlight;
        loader.load_roster(self.generation);
        true
    }

    pub(super) fn refetch(&mut self, mut loader: MemberLoader<'_>) {
        if self.fetch != Fetch::Idle {
            self.fetch = Fetch::InFlightThenAgain;
            return;
        }
        self.fetch = Fetch::InFlight;
        loader.load_roster(self.generation);
    }

    pub(super) fn landed(&mut self, mut loader: MemberLoader<'_>, event: MembersEvent) -> bool {
        match event {
            MembersEvent::AvatarsReady { generation, ready } => {
                if generation != self.generation {
                    return false;
                }
                self.avatars_ready = self.avatars_ready.saturating_add(ready);
            }
            MembersEvent::Fetched {
                generation,
                outcome,
            } => {
                if generation != self.generation || self.fetch == Fetch::Idle {
                    tracing::debug!(generation, "dropping a superseded member list");
                    return false;
                }
                self.adopt(outcome);
                if self.fetch == Fetch::InFlightThenAgain {
                    self.fetch = Fetch::InFlight;
                    loader.load_roster(self.generation);
                } else {
                    self.fetch = Fetch::Idle;
                }
                self.reveal(loader);
            }
        }
        true
    }

    pub(super) fn replace(&mut self, loader: MemberLoader<'_>, members: Members) {
        if matches!(self.roster, Roster::Ready(_)) {
            self.roster = Roster::Ready(members);
            self.reveal(loader);
        }
    }

    pub(super) fn view(&self) -> MemberListView {
        MemberListView {
            status: self.roster.status(),
            rows: Arc::clone(&self.rows),
            has_more: self.has_more,
            pages_landed: self.pages_landed,
            avatars_ready: self.avatars_ready,
        }
    }

    fn adopt(&mut self, outcome: RosterOutcome) {
        match outcome {
            RosterOutcome::Loaded(members) => self.roster = Roster::Ready(members),
            RosterOutcome::Failed if matches!(self.roster, Roster::Ready(_)) => {
                tracing::debug!("keeping the member list a refresh failed to replace");
            }
            RosterOutcome::Failed => self.roster = Roster::Failed,
        }
    }

    fn reveal(&mut self, mut loader: MemberLoader<'_>) {
        let (rows, has_more) =
            derive_rows(&self.roster, &MemberQuery::new(&self.query), self.shown);
        if *self.rows != *rows || self.has_more != has_more {
            self.rows = rows.into();
            self.has_more = has_more;
            self.pages_landed = self.pages_landed.wrapping_add(1);
        }
        let wanted = self.unrequested_avatars();
        loader.load_avatars(self.generation, wanted);
    }

    fn unrequested_avatars(&mut self) -> Vec<String> {
        let Self {
            rows, requested, ..
        } = self;
        rows.iter()
            .filter_map(|row| match row {
                RosterRow::Member(member) => member.avatar_mxc.clone(),
                RosterRow::InvitedHeading => None,
            })
            .filter(|mxc| requested.insert(mxc.clone()))
            .collect()
    }
}

fn derive_rows(roster: &Roster, query: &MemberQuery, shown: usize) -> (Vec<RosterRow>, bool) {
    let Roster::Ready(members) = roster else {
        return (Vec::new(), false);
    };
    let mut matching = members.iter().filter(|member| member.matches(query));
    let mut rows = Vec::new();
    let mut invited_heading_placed = false;
    for member in matching.by_ref().take(shown) {
        if member.section == RosterSection::Invited && !invited_heading_placed {
            rows.push(RosterRow::InvitedHeading);
            invited_heading_placed = true;
        }
        rows.push(RosterRow::Member(Arc::clone(member)));
    }
    let has_more = matching.next().is_some();
    (rows, has_more)
}
