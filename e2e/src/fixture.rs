use std::fs;

use serde_json::{Value, json};

use crate::failure::{Failure, Outcome};
use crate::run_dir;

const DEMO_DATA: &str = "assets/demo/data.json";
const SYLLABLE: &str = "hug";
const SYLLABLES_PAST_A_LINE: usize = 40;

pub const RUST: &str = "!rust:demo.local";
pub const STICKER_SPAM: &str = "!stickers:demo.local";
pub const MATRIX_HQ: &str = "!matrixhq:demo.local";
pub const SARAH_DM: &str = "!sarah:demo.local";
pub const LINUX: &str = "!linux:demo.local";
pub const DESIGN: &str = "!design:demo.local";
pub const TRIP: &str = "!trip:demo.local";
pub const CATS: &str = "!cats:demo.local";
pub const OHIO: &str = "!ohio:demo.local";
pub const FRONTEND: &str = "!frontend:demo.local";
pub const PRIYA_DM: &str = "!priya:demo.local";
pub const NINA_DM: &str = "!nina:demo.local";
pub const GYM: &str = "!gym:demo.local";
pub const JOBS: &str = "!jobs:demo.local";
pub const BOOK: &str = "!book:demo.local";
pub const SQUARE: &str = "!square:demo.local";
pub const MUSIC: &str = "!music:demo.local";
pub const DEVOPS: &str = "!devops:demo.local";
pub const RETRO: &str = "!retro:demo.local";

pub const SPACE_RUST: &str = "!space-rust:demo.local";
pub const SPACE_RUST_WEB: &str = "!space-rust-web:demo.local";
pub const SPACE_RUST_WEB_A11Y: &str = "!space-rust-web-a11y:demo.local";
pub const SPACE_RUST_WEB_A11Y_READERS: &str = "!space-rust-web-a11y-readers:demo.local";
pub const SPACE_RUST_INFRA: &str = "!space-rust-infra:demo.local";
pub const SPACE_MATRIX: &str = "!space-matrix:demo.local";
pub const SPACE_DESIGN: &str = "!space-design:demo.local";
pub const SPACE_SOCIAL: &str = "!space-social:demo.local";

pub const SARAH: &str = "@sarah:matrix.org";
pub const NADIA: &str = "@nadia:matrix.org";
pub const KAI: &str = "@kai:matrix.org";
pub const ALEX: &str = "@alex:matrix.org";
pub const MARCUS: &str = "@marcus:matrix.org";
pub const LEO: &str = "@leo:matrix.org";
pub const VERA: &str = "@vera:matrix.org";
pub const NINA: &str = "@nina:matrix.org";
pub const PRIYA: &str = "@priya:matrix.org";
pub const JORDAN: &str = "@jordan:matrix.org";

pub fn demo_data() -> Result<Value, Failure> {
    let file = run_dir::repo_root().join(DEMO_DATA);
    let text = fs::read_to_string(&file)
        .map_err(|e| Failure::new(format!("cannot read {}: {e}", file.display())))?;
    serde_json::from_str(&text)
        .map_err(|e| Failure::new(format!("{} is not JSON: {e}", file.display())))
}

pub fn demo_data_with(room: &str, messages: &[Value]) -> Result<Value, Failure> {
    let mut data = demo_data()?;
    let timeline = data
        .get_mut("timelines")
        .and_then(|timelines| timelines.get_mut(room))
        .ok_or_else(|| Failure::new(format!("the demo data gives {room} no messages")))?;
    *timeline = json!(messages);
    Ok(data)
}

pub fn demo_data_naming(user_id: &str, name: &str) -> Result<Value, Failure> {
    let mut data = demo_data()?;
    let messages = data
        .get_mut("timelines")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Failure::new("the demo data has no timelines"))?
        .values_mut()
        .filter_map(Value::as_array_mut)
        .flatten();
    rename(messages, "sender", user_id, name)?;
    Ok(data)
}

pub fn demo_data_naming_room(room: &str, name: &str) -> Result<Value, Failure> {
    let mut data = demo_data()?;
    rename(rooms_in(&mut data)?, "id", room, name)?;
    Ok(data)
}

pub fn demo_data_admitting(room: &str, access: &Value) -> Result<Value, Failure> {
    let mut data = demo_data()?;
    write_in(rooms_in(&mut data)?, "id", room, "access", access)?;
    Ok(data)
}

pub fn demo_data_ranking(room: &str, roles: &Value, permissions: &Value) -> Result<Value, Failure> {
    let mut data = demo_data()?;
    for (key, value) in [("roles", roles), ("permissions", permissions)] {
        write_in(rooms_in(&mut data)?, "id", room, key, value)?;
    }
    Ok(data)
}

fn rooms_in(data: &mut Value) -> Result<&mut Vec<Value>, Failure> {
    data.get_mut("rooms")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| Failure::new("the demo data lists no rooms"))
}

fn rename<'a>(
    entries: impl IntoIterator<Item = &'a mut Value>,
    id_key: &str,
    id: &str,
    name: &str,
) -> Outcome {
    write_in(entries, id_key, id, "name", &json!(name))
}

fn write_in<'a>(
    entries: impl IntoIterator<Item = &'a mut Value>,
    id_key: &str,
    id: &str,
    key: &str,
    value: &Value,
) -> Outcome {
    let mut written = false;
    for entry in entries {
        if entry.get(id_key).and_then(Value::as_str) == Some(id)
            && let Some(fields) = entry.as_object_mut()
        {
            fields.insert(key.to_owned(), value.clone());
            written = true;
        }
    }
    if written {
        Ok(())
    } else {
        Err(Failure::new(format!("the demo data has no {id}")))
    }
}

pub fn word_longer_than_a_line() -> String {
    SYLLABLE.repeat(SYLLABLES_PAST_A_LINE)
}
