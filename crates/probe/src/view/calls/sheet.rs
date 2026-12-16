use serde::{Deserialize, Serialize};

use crate::view::calls::CallDevicesDto;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct CallSheetDto {
    pub serial: i32,
    pub room_id: String,
    pub room_name: String,
    pub direct: bool,
    pub offer: String,
    pub refusal: Option<String>,
    pub video: bool,
    pub people: usize,
    pub others: Vec<String>,
    pub devices: Option<CallDevicesDto>,
    pub microphone: bool,
    pub camera: bool,
    pub preview: Option<SheetPreviewDto>,
    pub tests: bool,
    pub test: Option<DeviceTestDto>,
    pub leaving: Option<String>,
    pub leaving_name: Option<String>,
    pub ended: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DeviceTestDto {
    pub kind: String,
    pub phase: String,
    pub level: u8,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SheetPreviewDto {
    pub state: String,
    pub feed: Option<String>,
    pub call: Option<String>,
    pub trouble: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallOfferDto {
    pub room_id: String,
    pub offer: String,
    pub refusal: Option<String>,
}
