pub(super) struct AtOnce<T> {
    request: u64,
    before: T,
    target: T,
    accepted: bool,
}

impl<T: PartialEq> AtOnce<T> {
    pub(super) const fn new(request: u64, before: T, target: T) -> Self {
        Self {
            request,
            before,
            target,
            accepted: false,
        }
    }

    pub(super) const fn is(&self, request: u64) -> bool {
        self.request == request
    }

    pub(super) const fn target(&self) -> &T {
        &self.target
    }

    pub(super) const fn is_accepted(&self) -> bool {
        self.accepted
    }

    pub(super) fn accept(&mut self) {
        self.accepted = true;
    }

    pub(super) fn accept_as(&mut self, target: T) {
        self.target = target;
        self.accept();
    }

    pub(super) fn is_shown_by(&self, now: &T) -> bool {
        self.accepted && (*now == self.target || *now != self.before)
    }
}
