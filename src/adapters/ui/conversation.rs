use crate::domain::room::RoomId;
use crate::domain::thread::Conversation;

const THREAD_MARK: &str = "thread ";

pub fn key_of(conversation: &Conversation) -> String {
    let Conversation { room_id, thread } = conversation;
    match thread {
        None => room_id.to_string(),
        Some(root) => format!("{THREAD_MARK}{root} {room_id}"),
    }
}

pub fn conversation_of(key: String) -> Option<Conversation> {
    let in_a_thread = key
        .strip_prefix(THREAD_MARK)
        .and_then(|thread| thread.split_once(' '));
    match in_a_thread {
        Some((root, room_id)) => Some(Conversation {
            room_id: RoomId::new(room_id),
            thread: Some(root.to_owned()),
        }),
        None => (!key.is_empty()).then(|| Conversation::of_room(RoomId::new(key))),
    }
}
