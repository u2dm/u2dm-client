use slint::Model;
use slint_interpreter::{Struct, Value};

use super::names::{key_chord, profile_save_request, profile_trigger, shortcut_edit_request};
use super::values::{flag_of, int_of, model_of, strings_of, text_of, variant_of};
use crate::domain::profile_book::Trigger;
use crate::domain::shortcut::Modifiers;

pub(super) struct ShortcutEditArgs {
    pub(super) command: String,
    pub(super) edit: String,
    pub(super) key: String,
    pub(super) held: Modifiers,
    pub(super) asked: Value,
}

pub(super) struct ProfileFormArgs {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) avatar: String,
    pub(super) triggers: Vec<Trigger>,
    pub(super) by_default: bool,
}

pub(super) fn string_arg(args: &[Value], index: usize) -> String {
    text_of(args.get(index)).to_owned()
}

pub(super) fn bool_arg(args: &[Value], index: usize) -> bool {
    flag_of(args.get(index))
}

pub(super) fn usize_arg(args: &[Value], index: usize) -> Option<usize> {
    match args.get(index) {
        Some(Value::Number(n))
            if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= u32::MAX.into() =>
        {
            n.to_string().parse().ok()
        }
        _ => None,
    }
}

pub(super) fn int_arg(args: &[Value], index: usize) -> Option<i32> {
    match args.get(index) {
        Some(Value::Number(n))
            if n.is_finite()
                && n.fract() == 0.0
                && *n >= i32::MIN.into()
                && *n <= i32::MAX.into() =>
        {
            n.to_string().parse().ok()
        }
        _ => None,
    }
}

pub(super) fn struct_arg(args: &[Value], index: usize) -> Option<&Struct> {
    match args.get(index) {
        Some(Value::Struct(s)) => Some(s),
        _ => None,
    }
}

pub(super) fn flag(s: &Struct, name: &str) -> bool {
    flag_of(s.get_field(name))
}

pub(super) fn strings(s: &Struct, name: &str) -> Vec<String> {
    strings_of(s.get_field(name))
        .into_iter()
        .map(String::from)
        .collect()
}

pub(super) fn field(s: &Struct, name: &str) -> String {
    text_of(s.get_field(name)).to_owned()
}

pub(super) fn number(s: &Struct, name: &str) -> i32 {
    int_of(s.get_field(name))
}

pub(super) fn seen_args(args: &[Value]) -> (String, i32, i32, bool) {
    (
        string_arg(args, 0),
        int_arg(args, 1).unwrap_or_default(),
        int_arg(args, 2).unwrap_or_default(),
        bool_arg(args, 3),
    )
}

pub(super) fn shortcut_edit_args(args: &[Value]) -> ShortcutEditArgs {
    let request = struct_arg(args, 0);
    let asked = request.and_then(|request| request.get_field(shortcut_edit_request::COMMAND));
    let edit = request.and_then(|request| request.get_field(shortcut_edit_request::EDIT));
    let keys = match request.and_then(|request| request.get_field(shortcut_edit_request::KEYS)) {
        Some(Value::Struct(keys)) => Some(keys),
        _ => None,
    };
    let held = |name: &str| flag_of(keys.and_then(|keys| keys.get_field(name)));
    ShortcutEditArgs {
        command: variant_of(asked).to_owned(),
        edit: variant_of(edit).to_owned(),
        key: text_of(keys.and_then(|keys| keys.get_field(key_chord::KEY))).to_owned(),
        held: Modifiers {
            control: held(key_chord::CONTROL),
            alt: held(key_chord::ALT),
            shift: held(key_chord::SHIFT),
            meta: held(key_chord::META),
        },
        asked: asked.cloned().unwrap_or_default(),
    }
}

pub(super) fn profile_form_args(args: &[Value]) -> ProfileFormArgs {
    let request = struct_arg(args, 0);
    let entry = |name: &str| request.and_then(|request| request.get_field(name));
    ProfileFormArgs {
        id: text_of(entry(profile_save_request::ID)).to_owned(),
        name: text_of(entry(profile_save_request::NAME)).to_owned(),
        avatar: variant_of(entry(profile_save_request::AVATAR)).to_owned(),
        triggers: model_of(entry(profile_save_request::TRIGGERS))
            .iter()
            .filter_map(|trigger| match trigger {
                Value::Struct(trigger) => Trigger::new(
                    &field(&trigger, profile_trigger::PREFIX),
                    &field(&trigger, profile_trigger::SUFFIX),
                    flag(&trigger, profile_trigger::KEEP),
                ),
                _ => None,
            })
            .collect(),
        by_default: flag_of(entry(profile_save_request::BY_DEFAULT)),
    }
}
