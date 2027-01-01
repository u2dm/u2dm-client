use serde::{Deserialize, Serialize};
use serde_json::Value;

const SAME_PLACE: f64 = 0.5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Handle(Value);

#[derive(Clone, Debug)]
pub struct Element {
    pub(crate) handle: Handle,
    pub types: Vec<String>,
    pub ids: Vec<String>,
    pub label: Option<String>,
    pub role: Option<String>,
    pub description: Option<String>,
    pub value: Option<String>,
    pub read_only: bool,
    pub enabled: bool,
    pub checked: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub opacity: f64,
}

impl Element {
    pub fn is(&self, type_name: &str) -> bool {
        self.types.iter().any(|known| known == type_name)
    }

    pub fn is_plain(&self, type_name: &str) -> bool {
        self.types.first().is_some_and(|known| known == type_name)
    }

    pub fn shown(&self) -> bool {
        self.opacity > 0.0 && self.width > 0.0 && self.height > 0.0
    }

    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn covers(&self, other: &Self) -> bool {
        let same = |mine: f64, theirs: f64| (mine - theirs).abs() < SAME_PLACE;
        same(self.x, other.x)
            && same(self.y, other.y)
            && same(self.width, other.width)
            && same(self.height, other.height)
    }

    pub fn inside(&self, outer: &Self) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.x + self.width <= outer.x + outer.width
            && self.y + self.height <= outer.y + outer.height
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireElement {
    #[serde(default)]
    handle: Option<Handle>,
    #[serde(default)]
    type_names_and_ids: Vec<TypeAndId>,
    #[serde(default)]
    accessible_label: Option<String>,
    #[serde(default)]
    accessible_role: Option<String>,
    #[serde(default)]
    accessible_description: Option<String>,
    #[serde(default)]
    accessible_value: Option<String>,
    #[serde(default)]
    accessible_read_only: bool,
    #[serde(default)]
    accessible_enabled: bool,
    #[serde(default)]
    accessible_checked: bool,
    #[serde(default)]
    absolute_position: Point,
    #[serde(default)]
    size: Extent,
    #[serde(default)]
    computed_opacity: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypeAndId {
    #[serde(default)]
    type_name: Option<String>,
    #[serde(default)]
    id: Option<String>,
}

#[derive(Deserialize, Default)]
struct Point {
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
}

#[derive(Deserialize, Default)]
struct Extent {
    #[serde(default)]
    width: f64,
    #[serde(default)]
    height: f64,
}

impl WireElement {
    pub(crate) fn into_element(self, known: Option<Handle>) -> Option<Element> {
        let handle = self.handle.or(known)?;
        Some(Element {
            handle,
            types: self
                .type_names_and_ids
                .iter()
                .filter_map(|entry| entry.type_name.clone())
                .collect(),
            ids: self
                .type_names_and_ids
                .iter()
                .filter_map(|entry| entry.id.clone())
                .collect(),
            label: self.accessible_label,
            role: self.accessible_role,
            description: self.accessible_description,
            value: self.accessible_value,
            read_only: self.accessible_read_only,
            enabled: self.accessible_enabled,
            checked: self.accessible_checked,
            x: self.absolute_position.x,
            y: self.absolute_position.y,
            width: self.size.width,
            height: self.size.height,
            opacity: self.computed_opacity,
        })
    }
}
