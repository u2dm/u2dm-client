use std::sync::Arc;

use super::RoomDirectory;
use crate::domain::room::{Space, UnreadFlags};

impl RoomDirectory {
    pub(super) fn emit_spaces(&self) {
        let spaces: Vec<Space> = self
            .ordered_root_indices()
            .into_iter()
            .filter_map(|i| self.space_with_flags(i))
            .collect();
        let spaces: Arc<[Space]> = spaces.into();
        self.output
            .publish(Box::new(move |view| view.directory.spaces = spaces));
    }

    pub(super) fn emit_rail_flags(&self) {
        let flags = self.direct_flags;
        let invites_pending = !self.invites.is_empty();
        let attention = self.attention;
        self.output.publish(Box::new(move |view| {
            view.directory.direct_flags = flags;
            view.directory.invites_pending = invites_pending;
            view.directory.attention = attention;
        }));
    }

    fn space_with_flags(&self, space_index: usize) -> Option<Space> {
        let space = self.spaces.get(space_index)?;
        let flags = self.flags.get(space_index).copied().unwrap_or_default();
        Some(Space {
            alert: flags.alert,
            mention: flags.mention,
            hint: flags.hint,
            ..space.clone()
        })
    }

    pub(super) fn recompute_flags(&mut self) -> bool {
        let mut next = vec![UnreadFlags::default(); self.spaces.len()];
        let mut direct = UnreadFlags::default();
        for room in self.listable.iter() {
            for &i in self.graph.ancestors_of(room.id.as_ref()) {
                let Some(slot) = next.get_mut(i) else {
                    continue;
                };
                slot.absorb(room);
            }
            if room.is_direct {
                direct.absorb(room);
            }
        }
        for invite in self.invites.iter() {
            for &i in self.graph.ancestors_of(invite.id.as_ref()) {
                if let Some(slot) = next.get_mut(i) {
                    slot.absorb_invite();
                }
            }
            if invite.is_direct() {
                direct.absorb_invite();
            }
        }
        let attention =
            self.listable.iter().filter(|room| room.alert()).count() + self.invites.len();
        let changed =
            next != self.flags || direct != self.direct_flags || attention != self.attention;
        self.flags = next;
        self.direct_flags = direct;
        self.attention = attention;
        changed
    }
}
