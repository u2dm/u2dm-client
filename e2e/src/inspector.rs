use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::Agent;

use crate::element::{Element, Handle, WireElement};
use crate::probe;
use crate::zoom::Point;

const BODY_LIMIT: u64 = 256 * 1024 * 1024;
const DEFAULT_ACTION: &str = "Default_";
const DESTROYED: &str = "refers to element that was destroyed";
const BEFORE_THE_FIRST_WINDOW: &str = "Connection refused";

pub(crate) struct Inspector {
    http: Agent,
    url: String,
}

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    result: Option<ToolResult>,
    #[serde(default)]
    error: Option<Value>,
}

#[derive(Deserialize)]
struct ToolResult {
    #[serde(default)]
    content: Vec<Content>,
    #[serde(default, rename = "isError")]
    is_error: bool,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Content {
    Text {
        text: String,
    },
    Image {
        data: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Windows {
    #[serde(default)]
    window_handles: Vec<Handle>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WindowProperties {
    pub(crate) root_element_handle: Handle,
    #[serde(default = "unscaled")]
    pub(crate) scale_factor: f64,
}

#[derive(Deserialize)]
struct Tree {
    #[serde(default)]
    elements: Vec<WireElement>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    #[serde(default)]
    element_handles: Vec<Handle>,
}

pub(crate) enum KeyEvent {
    Tap,
    Down,
    Up,
}

const fn unscaled() -> f64 {
    1.0
}

impl Inspector {
    pub(crate) fn new(port: u16, patience: Duration) -> Self {
        Self {
            http: probe::http_client(patience),
            url: format!("http://127.0.0.1:{port}/mcp"),
        }
    }

    pub(crate) fn windows(&self) -> Result<Vec<Handle>, String> {
        match self.payload::<Windows>("list_windows", &json!({})) {
            Ok(windows) => Ok(windows.window_handles),
            Err(error) if error.contains(BEFORE_THE_FIRST_WINDOW) => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn window(&self, window: &Handle) -> Result<WindowProperties, String> {
        self.payload("get_window_properties", &json!({ "windowHandle": window }))
    }

    pub(crate) fn tree(&self, root: &Handle, most: usize) -> Result<Option<Vec<Element>>, String> {
        let tree: Tree = self.payload(
            "get_element_tree",
            &json!({ "elementHandle": root, "maxElements": most }),
        )?;
        if tree.truncated {
            return Ok(None);
        }
        Ok(Some(
            tree.elements
                .into_iter()
                .filter_map(|element| element.into_element(None))
                .collect(),
        ))
    }

    pub(crate) fn query(&self, root: &Handle, filter: &Value) -> Result<Vec<Handle>, String> {
        let found: Found = self.payload(
            "query_element_descendants",
            &json!({
                "elementHandle": root,
                "findAll": true,
                "queryStack": [{ "matchDescendants": true }, filter],
            }),
        )?;
        let mut unique: Vec<Handle> = Vec::new();
        for handle in found.element_handles {
            if !unique.contains(&handle) {
                unique.push(handle);
            }
        }
        Ok(unique)
    }

    pub(crate) fn by_id(&self, window: &Handle, id: &str) -> Result<Vec<Handle>, String> {
        let found: Found = self.payload(
            "find_elements_by_id",
            &json!({ "windowHandle": window, "elementsId": id }),
        )?;
        Ok(found.element_handles)
    }

    pub(crate) fn element(&self, handle: &Handle) -> Result<Option<Element>, String> {
        match self.payload::<WireElement>(
            "get_element_properties",
            &json!({ "elementHandle": handle }),
        ) {
            Ok(wire) => Ok(wire.into_element(Some(handle.clone()))),
            Err(error) if error.contains(DESTROYED) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn elements(&self, root: &Handle, filter: &Value) -> Result<Vec<Element>, String> {
        let mut elements = Vec::new();
        for handle in self.query(root, filter)? {
            if let Some(element) = self.element(&handle)? {
                elements.push(element);
            }
        }
        Ok(elements)
    }

    pub(crate) fn click(&self, element: &Handle) -> Result<(), String> {
        self.call("click_element", &json!({ "elementHandle": element }))
            .map(drop)
    }

    pub(crate) fn double_click(&self, element: &Handle) -> Result<(), String> {
        self.call(
            "click_element",
            &json!({ "elementHandle": element, "action": "DoubleClick" }),
        )
        .map(drop)
    }

    pub(crate) fn hover(&self, element: &Handle) -> Result<(), String> {
        self.call("hover_element", &json!({ "elementHandle": element }))
            .map(drop)
    }

    pub(crate) fn drag(&self, element: &Handle, x: f64, y: f64) -> Result<(), String> {
        self.call(
            "drag_element",
            &json!({ "elementHandle": element, "target": { "x": x, "y": y } }),
        )
        .map(drop)
    }

    pub(crate) fn scroll(&self, element: &Handle, dx: f64, dy: f64) -> Result<(), String> {
        self.call(
            "scroll_element",
            &json!({ "elementHandle": element, "deltaX": dx, "deltaY": dy }),
        )
        .map(drop)
    }

    pub(crate) fn point(&self, window: &Handle, (x, y): Point) -> Result<(), String> {
        self.call(
            "move_pointer",
            &json!({ "windowHandle": window, "position": { "x": x, "y": y } }),
        )
        .map(drop)
    }

    pub(crate) fn wheel(
        &self,
        window: &Handle,
        (x, y): Point,
        dx: f64,
        dy: f64,
    ) -> Result<(), String> {
        self.call(
            "dispatch_pointer_scroll",
            &json!({
                "windowHandle": window,
                "position": { "x": x, "y": y },
                "deltaX": dx,
                "deltaY": dy,
            }),
        )
        .map(drop)
    }

    pub(crate) fn act(&self, element: &Handle, action: &str) -> Result<(), String> {
        self.call(
            "invoke_accessibility_action",
            &json!({ "elementHandle": element, "action": action }),
        )
        .map(drop)
    }

    pub(crate) fn activate(&self, element: &Handle) -> Result<(), String> {
        self.call(
            "invoke_accessibility_action",
            &json!({ "elementHandle": element, "action": DEFAULT_ACTION }),
        )
        .map(drop)
    }

    pub(crate) fn set_value(&self, element: &Handle, value: &str) -> Result<(), String> {
        self.call(
            "set_element_value",
            &json!({ "elementHandle": element, "value": value }),
        )
        .map(drop)
    }

    pub(crate) fn key(&self, window: &Handle, text: &str, event: &KeyEvent) -> Result<(), String> {
        let event = match event {
            KeyEvent::Tap => "PressAndRelease",
            KeyEvent::Down => "Press",
            KeyEvent::Up => "Release",
        };
        self.call(
            "dispatch_key_event",
            &json!({ "windowHandle": window, "text": text, "eventType": event }),
        )
        .map(drop)
    }

    pub(crate) fn screenshot(&self, window: &Handle) -> Result<Vec<u8>, String> {
        let content = self.call(
            "take_screenshot",
            &json!({ "windowHandle": window, "imageMimeType": "image/png" }),
        )?;
        let data = content
            .into_iter()
            .find_map(|part| match part {
                Content::Image { data } => Some(data),
                Content::Text { .. } | Content::Other => None,
            })
            .ok_or("the inspector sent no image")?;
        STANDARD
            .decode(data)
            .map_err(|e| format!("the inspector's image is not base64: {e}"))
    }

    fn payload<T: DeserializeOwned>(&self, tool: &str, arguments: &Value) -> Result<T, String> {
        let content = self.call(tool, arguments)?;
        let text = content
            .into_iter()
            .find_map(|part| match part {
                Content::Text { text } => Some(text),
                Content::Image { .. } | Content::Other => None,
            })
            .ok_or_else(|| format!("{tool} answered without text"))?;
        serde_json::from_str(&text).map_err(|e| format!("{tool} answered {text}: {e}"))
    }

    fn call(&self, tool: &str, arguments: &Value) -> Result<Vec<Content>, String> {
        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        let mut response = self
            .http
            .post(&self.url)
            .send_json(request)
            .map_err(|e| format!("the inspector did not answer {tool}: {e}"))?;
        let body = response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_string()
            .map_err(|e| format!("the inspector's answer to {tool} was cut: {e}"))?;
        let reply: Reply = serde_json::from_str(&body)
            .map_err(|e| format!("the inspector's answer to {tool} did not parse: {e}"))?;
        if let Some(error) = reply.error {
            return Err(format!("{tool} failed: {error}"));
        }
        let result = reply
            .result
            .ok_or_else(|| format!("{tool} answered without a result"))?;
        if result.is_error {
            let reason = result
                .content
                .into_iter()
                .find_map(|part| match part {
                    Content::Text { text } => Some(text),
                    Content::Image { .. } | Content::Other => None,
                })
                .unwrap_or_default();
            return Err(format!("{tool} failed: {reason}"));
        }
        Ok(result.content)
    }
}
