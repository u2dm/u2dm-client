use std::collections::HashSet;
use std::iter;
use std::sync::Arc;

use super::RoomDirectory;
use crate::app::selection::{RoomFilter, Selection, SpacePath};
use crate::commands::view::{OtherLevels, SpaceHeading, SpaceRow, UnreadRoom};
use crate::domain::room::{RoomId, Space, UnreadFlags};

#[derive(Clone, Copy)]
struct SpacePlace {
    space: usize,
    parent: Option<usize>,
}

impl RoomDirectory {
    pub(in crate::app) fn path_to(&self, sel: &Selection, space: &RoomId) -> Option<SpacePath> {
        sel.path()
            .and_then(|path| self.path_from(path, space))
            .or_else(|| self.route_to(space))
    }

    fn path_from(&self, path: &SpacePath, space: &RoomId) -> Option<SpacePath> {
        let mut path = path.clone();
        if path.back_to(space) {
            return Some(path);
        }
        if !self.nests(path.listed(), space) {
            return None;
        }
        path.open(space.clone());
        Some(path)
    }

    fn route_to(&self, space: &RoomId) -> Option<SpacePath> {
        let target = self.graph.index.get(space.as_ref()).copied()?;
        self.route_through(&self.all_places(), target)
    }

    pub(in crate::app) fn level_holding(
        &self,
        sel: &Selection,
        room_id: &RoomId,
    ) -> Option<SpacePath> {
        let top = self.graph.index.get(sel.path()?.root().as_ref()).copied()?;
        let places = self.places_below(vec![top]);
        let holder = places
            .iter()
            .find(|place| self.graph.lists_room(place.space, room_id.as_ref()))?;
        self.route_through(&places, holder.space)
    }

    pub(super) fn settled_path(&self, path: &SpacePath) -> Option<SpacePath> {
        let mut path = path.clone();
        loop {
            if self.still_leads(&path) {
                return Some(path);
            }
            if let Some(route) = self.route_to(path.listed()) {
                return Some(route);
            }
            if !path.up() {
                return None;
            }
        }
    }

    fn still_leads(&self, path: &SpacePath) -> bool {
        let in_the_rail = self
            .graph
            .index
            .get(path.root().as_ref())
            .is_some_and(|root| self.graph.root_indices.contains(root));
        in_the_rail
            && path
                .levels()
                .zip(path.levels().skip(1))
                .all(|(above, below)| self.nests(above, below))
    }

    fn nests(&self, space: &RoomId, subspace: &RoomId) -> bool {
        self.space(space).is_some_and(|space| {
            space
                .child_space_ids
                .iter()
                .any(|id| id == subspace.as_ref())
        })
    }

    fn all_places(&self) -> Vec<SpacePlace> {
        self.places_below(self.ordered_root_indices())
    }

    fn places_below(&self, tops: Vec<usize>) -> Vec<SpacePlace> {
        let mut claimed: HashSet<usize> = tops.iter().copied().collect();
        let mut places: Vec<SpacePlace> = tops
            .into_iter()
            .map(|space| SpacePlace {
                space,
                parent: None,
            })
            .collect();
        let mut next = 0;
        while let Some(place) = places.get(next).copied() {
            next += 1;
            for child in self.child_space_indices(place.space) {
                if claimed.insert(child) {
                    places.push(SpacePlace {
                        space: child,
                        parent: Some(place.space),
                    });
                }
            }
        }
        places
    }

    fn route_through(&self, places: &[SpacePlace], target: usize) -> Option<SpacePath> {
        let parent_of = |space: &usize| {
            places
                .iter()
                .find(|place| place.space == *space)
                .and_then(|place| place.parent)
        };
        let mut levels: Vec<RoomId> = iter::successors(Some(target), parent_of)
            .filter_map(|space| self.spaces.get(space))
            .map(|space| RoomId::new(space.id.clone()))
            .collect();
        let mut path = SpacePath::at(levels.pop()?);
        while let Some(level) = levels.pop() {
            path.open(level);
        }
        Some(path)
    }

    fn child_space_indices(&self, space_index: usize) -> impl Iterator<Item = usize> + '_ {
        self.spaces
            .get(space_index)
            .into_iter()
            .flat_map(|space| space.child_space_ids.iter())
            .filter_map(|id| self.graph.index.get(id).copied())
    }

    pub(super) fn space_rows(&self, sel: &Selection) -> Arc<[SpaceRow]> {
        let rows = match &sel.filter {
            RoomFilter::All if !self.query.is_empty() => self.matching_spaces(),
            RoomFilter::Space(path) => self.subspaces_in(path),
            RoomFilter::All | RoomFilter::Direct => Vec::new(),
        };
        rows.into()
    }

    fn matching_spaces(&self) -> Vec<SpaceRow> {
        let places = self.all_places();
        places
            .iter()
            .filter(|place| {
                self.spaces
                    .get(place.space)
                    .is_some_and(|space| self.query.matches(&space.name))
            })
            .filter_map(|place| {
                let path = self.route_through(&places, place.space)?;
                let parent = path.parent().and_then(|id| self.space_name(id));
                self.space_row(place.space, &path, parent)
            })
            .collect()
    }

    fn subspaces_in(&self, path: &SpacePath) -> Vec<SpaceRow> {
        self.subspaces_beyond(path)
            .filter_map(|(index, space)| {
                let mut opened = path.clone();
                opened.open(RoomId::new(space.id.clone()));
                self.space_row(index, &opened, None)
            })
            .collect()
    }

    fn subspaces_beyond<'a>(
        &'a self,
        path: &'a SpacePath,
    ) -> impl Iterator<Item = (usize, &'a Space)> + 'a {
        self.graph
            .index
            .get(path.listed().as_ref())
            .into_iter()
            .flat_map(|&listed| self.child_space_indices(listed))
            .filter_map(|index| Some((index, self.spaces.get(index)?)))
            .filter(|(_, space)| !path.crosses(&space.id))
    }

    fn space_row(
        &self,
        space_index: usize,
        path: &SpacePath,
        parent: Option<&str>,
    ) -> Option<SpaceRow> {
        let space = self.spaces.get(space_index)?;
        Some(SpaceRow {
            id: space.id.clone(),
            name: space.name.clone(),
            avatar_mxc: space.avatar_mxc.clone(),
            parent: parent.map(str::to_owned),
            rooms: self
                .listable
                .iter()
                .filter(|room| self.graph.lists_room(space_index, room.id.as_ref()))
                .count(),
            subspaces: self.subspaces_beyond(path).count(),
            flags: self.flags.get(space_index).copied().unwrap_or_default(),
        })
    }

    pub(super) fn heading(&self, sel: &Selection) -> SpaceHeading {
        let Some(path) = sel.path() else {
            return SpaceHeading::default();
        };
        let Some(space) = self.space(path.listed()) else {
            return SpaceHeading::default();
        };
        SpaceHeading {
            id: space.id.clone(),
            name: space.name.clone(),
            member_count: space.member_count,
            may_invite: space.powers.invite,
            may_add_children: space.powers.add_children,
            may_change_banner: space.powers.change_banner,
            parent: path
                .parent()
                .and_then(|id| self.space_name(id))
                .map(str::to_owned),
            depth: path.depth(),
        }
    }

    pub(super) fn other_levels(&self, sel: &Selection) -> OtherLevels {
        let index_of = |id: &RoomId| self.graph.index.get(id.as_ref()).copied();
        let Some((root, listed)) = sel
            .path()
            .and_then(|path| Some((index_of(path.root())?, index_of(path.listed())?)))
        else {
            return OtherLevels::default();
        };
        let behind = |id: &RoomId| {
            self.graph.contains_room(root, id.as_ref())
                && !self.graph.contains_room(listed, id.as_ref())
        };
        let mut flags = UnreadFlags::default();
        for room in self.listable.iter().filter(|room| behind(&room.id)) {
            flags.absorb(room);
        }
        if self.invites.iter().any(|invite| behind(&invite.id)) {
            flags.absorb_invite();
        }
        let unread_room = self
            .listable
            .iter()
            .filter(|room| self.graph.contains_room(root, room.id.as_ref()))
            .filter(|room| !self.graph.lists_room(listed, room.id.as_ref()))
            .find(|room| room.wants_reading())
            .map(|room| UnreadRoom {
                id: room.id.clone(),
                name: room.display_name.clone(),
            });
        OtherLevels {
            behind: flags,
            unread_room,
        }
    }
}
