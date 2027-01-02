use std::collections::HashSet;
use std::sync::Arc;

use crate::domain::room_info::MemberQuery;

const PAGE: usize = 50;

pub(super) struct Revealed<R> {
    pub(super) rows: Vec<R>,
    pub(super) has_more: bool,
}

pub(super) struct ListWindow<R> {
    at_first: usize,
    query: String,
    shown: usize,
    rows: Arc<[R]>,
    has_more: bool,
    pages_landed: i32,
    requested: HashSet<String>,
    avatars_ready: usize,
}

impl<R> Default for ListWindow<R> {
    fn default() -> Self {
        Self::showing(PAGE)
    }
}

impl<R> ListWindow<R> {
    pub(super) fn showing(at_first: usize) -> Self {
        Self {
            at_first,
            query: String::new(),
            shown: at_first,
            rows: Arc::from([]),
            has_more: false,
            pages_landed: 0,
            requested: HashSet::new(),
            avatars_ready: 0,
        }
    }

    pub(super) fn start_over(&mut self) {
        *self = Self {
            pages_landed: self.pages_landed,
            ..Self::showing(self.at_first)
        };
    }

    pub(super) fn page(&mut self) -> bool {
        if self.has_more {
            self.shown = self.shown.saturating_add(PAGE);
        }
        self.has_more
    }

    pub(super) fn search(&mut self, query: String) -> bool {
        if self.query == query {
            return false;
        }
        self.query = query;
        self.shown = self.at_first;
        true
    }

    pub(super) fn query(&self) -> MemberQuery {
        MemberQuery::new(&self.query)
    }

    pub(super) const fn shown(&self) -> usize {
        self.shown
    }

    pub(super) fn avatars_landed(&mut self, ready: usize) {
        self.avatars_ready = self.avatars_ready.saturating_add(ready);
    }

    pub(super) const fn rows(&self) -> &Arc<[R]> {
        &self.rows
    }

    pub(super) const fn has_more(&self) -> bool {
        self.has_more
    }

    pub(super) const fn pages_landed(&self) -> i32 {
        self.pages_landed
    }

    pub(super) const fn avatars_ready(&self) -> usize {
        self.avatars_ready
    }
}

impl<R: PartialEq> ListWindow<R> {
    pub(super) fn reveal(
        &mut self,
        revealed: Revealed<R>,
        avatar_of: impl Fn(&R) -> Option<&String>,
    ) -> Vec<String> {
        let Revealed { rows, has_more } = revealed;
        if *self.rows != *rows || self.has_more != has_more {
            self.rows = rows.into();
            self.has_more = has_more;
            self.pages_landed = self.pages_landed.wrapping_add(1);
        }
        let Self {
            rows, requested, ..
        } = self;
        rows.iter()
            .filter_map(avatar_of)
            .filter(|mxc| requested.insert((*mxc).clone()))
            .cloned()
            .collect()
    }
}
