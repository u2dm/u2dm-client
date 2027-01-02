use std::sync::Arc;

use super::avatars::spawn_avatar_batches;
use super::event::AppEvent;
use super::input::EventSender;
use super::list_window::{ListWindow, Revealed};
use super::task_group::TaskGroup;
use crate::commands::view::{MemberListView, RosterRow, RosterStatus};
use crate::domain::room::RoomId;
use crate::domain::room_info::{MemberQuery, RosterMember, RosterSection};
use crate::ports::matrix::RoomInfoPort;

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
    window: ListWindow<RosterRow>,
}

impl MemberList {
    pub(super) fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.roster = Roster::Loading;
        self.fetch = Fetch::Idle;
        self.window.start_over();
    }

    pub(super) fn start(&mut self, mut loader: MemberLoader<'_>) {
        self.clear();
        self.fetch = Fetch::InFlight;
        loader.load_roster(self.generation);
    }

    pub(super) fn page(&mut self, loader: MemberLoader<'_>) -> bool {
        let paged = self.window.page();
        if paged {
            self.reveal(loader);
        }
        paged
    }

    pub(super) fn filter(&mut self, loader: MemberLoader<'_>, query: String) -> bool {
        let searched = self.window.search(query);
        if searched {
            self.reveal(loader);
        }
        searched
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
                self.window.avatars_landed(ready);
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
            rows: Arc::clone(self.window.rows()),
            has_more: self.window.has_more(),
            pages_landed: self.window.pages_landed(),
            avatars_ready: self.window.avatars_ready(),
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
        let revealed = derive_rows(&self.roster, &self.window.query(), self.window.shown());
        let wanted = self.window.reveal(revealed, |row| match row {
            RosterRow::Member(member) => member.avatar_mxc.as_ref(),
            RosterRow::InvitedHeading => None,
        });
        loader.load_avatars(self.generation, wanted);
    }
}

fn derive_rows(roster: &Roster, query: &MemberQuery, shown: usize) -> Revealed<RosterRow> {
    let members = match roster {
        Roster::Ready(members) => members.as_ref(),
        Roster::Loading | Roster::Failed => &[],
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
    Revealed {
        has_more: matching.next().is_some(),
        rows,
    }
}
