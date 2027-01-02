use std::iter;

use crate::commands::view::RoomScope;
use crate::domain::room::RoomId;
use crate::domain::thread::Conversation;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SpacePath {
    root: RoomId,
    opened: Vec<RoomId>,
}

impl SpacePath {
    pub(super) fn at(root: RoomId) -> Self {
        Self {
            root,
            opened: Vec::new(),
        }
    }

    pub(super) fn root(&self) -> &RoomId {
        &self.root
    }

    pub(super) fn listed(&self) -> &RoomId {
        self.opened.last().unwrap_or(&self.root)
    }

    pub(super) fn parent(&self) -> Option<&RoomId> {
        let (_, above) = self.opened.split_last()?;
        Some(above.last().unwrap_or(&self.root))
    }

    pub(super) fn depth(&self) -> usize {
        self.opened.len()
    }

    pub(super) fn levels(&self) -> impl Iterator<Item = &RoomId> {
        iter::once(&self.root).chain(&self.opened)
    }

    pub(super) fn crosses(&self, space: &str) -> bool {
        self.levels().any(|level| level.as_ref() == space)
    }

    pub(super) fn open(&mut self, subspace: RoomId) {
        self.opened.push(subspace);
    }

    pub(super) fn up(&mut self) -> bool {
        self.opened.pop().is_some()
    }

    pub(super) fn back_to(&mut self, space: &RoomId) -> bool {
        let Some(depth) = self.levels().position(|level| level == space) else {
            return false;
        };
        self.opened.truncate(depth);
        true
    }
}

#[derive(Default)]
pub(super) enum RoomFilter {
    #[default]
    All,
    Direct,
    Space(SpacePath),
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) filter: RoomFilter,
    pub(super) conversation: Option<Conversation>,
    pub(super) generation: i32,
}

impl Selection {
    pub(super) fn room(&self) -> Option<&RoomId> {
        self.conversation
            .as_ref()
            .map(|conversation| &conversation.room_id)
    }

    pub(super) fn thread(&self) -> Option<&str> {
        self.conversation.as_ref()?.thread.as_deref()
    }

    pub(super) fn next_generation(&mut self) -> i32 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    pub(super) fn set_space(&mut self, space: Option<RoomId>) {
        self.filter = space
            .filter(|id| !id.is_empty())
            .map_or(RoomFilter::All, |space| {
                RoomFilter::Space(SpacePath::at(space))
            });
    }

    pub(super) fn set_direct(&mut self) {
        self.filter = RoomFilter::Direct;
    }

    pub(super) fn set_path(&mut self, path: SpacePath) {
        self.filter = RoomFilter::Space(path);
    }

    pub(super) fn leave_level(&mut self) -> bool {
        match &mut self.filter {
            RoomFilter::Space(path) => path.up(),
            RoomFilter::All | RoomFilter::Direct => false,
        }
    }

    pub(super) fn path(&self) -> Option<&SpacePath> {
        match &self.filter {
            RoomFilter::Space(path) => Some(path),
            RoomFilter::All | RoomFilter::Direct => None,
        }
    }

    pub(super) fn listed_space(&self) -> Option<&RoomId> {
        self.path().map(SpacePath::listed)
    }

    pub(super) fn scope(&self) -> RoomScope {
        match self.filter {
            RoomFilter::All => RoomScope::All,
            RoomFilter::Direct => RoomScope::Direct,
            RoomFilter::Space(_) => RoomScope::Space,
        }
    }

    pub(super) fn space_id_str(&self) -> String {
        self.path()
            .map(|path| path.root().to_string())
            .unwrap_or_default()
    }
}
