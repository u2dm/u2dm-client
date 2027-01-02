use super::backend::UiBackend;
use super::session::{ActiveBackend, with_session};

type Draft = <ActiveBackend as UiBackend>::Draft;

pub fn keep(conversation: String, draft: Draft) {
    with_session(|session| session.drafts.insert(conversation, draft));
}

pub fn take(conversation: &str) -> Option<Draft> {
    with_session(|session| session.drafts.remove(conversation))
}
