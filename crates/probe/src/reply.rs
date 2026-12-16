use serde::{Deserialize, Serialize};

use crate::view::ViewDto;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Health {
    pub ok: bool,
    pub demo: bool,
    pub data_path: String,
    pub data_error: Option<String>,
    pub fixture: FixtureCounts,
    pub selected: Option<SelectedRoom>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FixtureCounts {
    pub rooms: usize,
    pub spaces: usize,
    pub timelines: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SelectedRoom {
    pub room_id: String,
    pub generation: i32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StateReply {
    pub seq: u64,
    pub view: ViewDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Accepted {
    pub accepted: bool,
    pub command: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Refusal {
    pub error: String,
}
