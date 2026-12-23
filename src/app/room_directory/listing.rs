use std::sync::Arc;

use super::RoomDirectory;
use crate::app::selection::{RoomFilter, Selection};
use crate::domain::departure::Removal;
use crate::domain::invite::Invite;
use crate::domain::room::{Room, RoomId};

impl RoomDirectory {
    pub(super) fn listed<T: Listed>(&self, all: &Arc<[Arc<T>]>, sel: &Selection) -> Arc<[Arc<T>]> {
        match &sel.filter {
            RoomFilter::All if self.query.is_empty() => Arc::clone(all),
            RoomFilter::All => kept(all, |item| self.query.matches(item.title())),
            RoomFilter::Direct => kept(all, |item| {
                item.is_direct() && self.query.matches(item.title())
            }),
            RoomFilter::Space(path) => {
                match self.graph.index.get(path.listed().as_ref()).copied() {
                    Some(listed) => kept(all, |item| {
                        self.graph.lists_room(listed, item.id().as_ref())
                    }),
                    None => Arc::from(Vec::new()),
                }
            }
        }
    }

    pub(in crate::app) fn lists(&self, sel: &Selection, room_id: &RoomId) -> bool {
        self.listed(&self.listable, sel)
            .iter()
            .any(|room| room.id == *room_id)
    }
}

pub(super) trait Listed {
    fn id(&self) -> &RoomId;
    fn title(&self) -> &str;
    fn is_direct(&self) -> bool;
}

impl Listed for Room {
    fn id(&self) -> &RoomId {
        &self.id
    }

    fn title(&self) -> &str {
        &self.display_name
    }

    fn is_direct(&self) -> bool {
        self.is_direct
    }
}

impl Listed for Invite {
    fn id(&self) -> &RoomId {
        &self.id
    }

    fn title(&self) -> &str {
        &self.name
    }

    fn is_direct(&self) -> bool {
        Invite::is_direct(self)
    }
}

impl Listed for Removal {
    fn id(&self) -> &RoomId {
        &self.id
    }

    fn title(&self) -> &str {
        &self.name
    }

    fn is_direct(&self) -> bool {
        self.is_direct
    }
}

pub(super) fn kept<T>(all: &[Arc<T>], keep: impl Fn(&T) -> bool) -> Arc<[Arc<T>]> {
    all.iter()
        .filter(|item| keep(item))
        .map(Arc::clone)
        .collect::<Vec<Arc<T>>>()
        .into()
}
