use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::app::App;
use crate::element::{Element, Handle};
use crate::failure::{Failure, Outcome};
use crate::inspector::{KeyEvent, WindowProperties};
use crate::scroll::Scroll;
use crate::volatile::TEXT;

const WINDOW_WAIT: Duration = Duration::from_secs(10);
const SCROLL_PROBE: &str = "TimelineContent::probe-scroll";
const COMPOSER: &str = "ComposerField";
const FOCUS_RING: &str = "FocusRing";
const WINDOW_POLL: Duration = Duration::from_millis(100);

impl App {
    pub fn elements(&self, type_name: &str) -> Result<Vec<Element>, Failure> {
        self.found(&json!({ "matchElementTypeNameOrBase": type_name }))
    }

    pub fn labelled(&self, label: &str) -> Result<Vec<Element>, Failure> {
        self.found(&json!({ "matchElementAccessibleLabel": label }))
    }

    pub fn element(&self, type_name: &str) -> Result<Element, Failure> {
        let shown: Vec<Element> = self
            .elements(type_name)?
            .into_iter()
            .filter(Element::shown)
            .collect();
        match shown.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err(self.failure(format!("no {type_name} is shown"))),
            many => Err(self.failure(format!(
                "{} elements of type {type_name} are shown, not one",
                many.len()
            ))),
        }
    }

    pub fn click(&self, label: &str) -> Outcome {
        let target = self.control(label)?;
        self.click_element(&target)
    }

    pub fn click_element(&self, element: &Element) -> Outcome {
        self.inspector
            .click(&element.handle)
            .map_err(|e| self.failure(e))
    }

    pub fn activate(&self, element: &Element) -> Outcome {
        self.inspector
            .activate(&element.handle)
            .map_err(|e| self.failure(e))
    }

    pub fn focus_composer(&self) -> Outcome {
        let field = self.element(COMPOSER)?;
        self.click_element(&field)?;
        self.until_shown(FOCUS_RING).map(drop)
    }

    pub fn set_text(&self, label: &str, text: &str) -> Outcome {
        let target = self.control(label)?;
        self.inspector
            .set_value(&target.handle, text)
            .map_err(|e| self.failure(e))
    }

    pub fn key(&self, key: &str) -> Outcome {
        let window = self.main_window()?;
        self.inspector
            .key(&window, key, &KeyEvent::Tap)
            .map_err(|e| self.failure(e))
    }

    pub fn chord(&self, modifiers: &[&str], key: &str) -> Outcome {
        let window = self.main_window()?;
        let send = |text: &str, event: KeyEvent| {
            self.inspector
                .key(&window, text, &event)
                .map_err(|e| self.failure(e))
        };
        for modifier in modifiers {
            send(modifier, KeyEvent::Down)?;
        }
        send(key, KeyEvent::Tap)?;
        for modifier in modifiers.iter().rev() {
            send(modifier, KeyEvent::Up)?;
        }
        Ok(())
    }

    pub fn type_text(&self, text: &str) -> Outcome {
        let mut buffer = [0; 4];
        for c in text.chars() {
            self.key(c.encode_utf8(&mut buffer))?;
        }
        Ok(())
    }

    pub fn scroll(&self) -> Result<Scroll, Failure> {
        let window = self.main_window()?;
        let probes = self
            .inspector
            .by_id(&window, SCROLL_PROBE)
            .map_err(|e| self.failure(e))?;
        let Some(probe) = probes.first() else {
            return Err(self.failure("the timeline's scroll probe is not shown: is a room open?"));
        };
        let description = self
            .inspector
            .element(probe)
            .map_err(|e| self.failure(e))?
            .and_then(|element| element.description)
            .ok_or_else(|| self.failure("the scroll probe has no description"))?;
        Ok(Scroll::parse(&description))
    }

    pub fn screenshot(&self) -> Result<Vec<u8>, Failure> {
        let window = self.main_window()?;
        self.inspector
            .screenshot(&window)
            .map_err(|e| self.failure(e))
    }

    pub(crate) fn main_window(&self) -> Result<Handle, Failure> {
        let deadline = Instant::now() + WINDOW_WAIT;
        loop {
            let windows = self.inspector.windows().map_err(|e| self.failure(e))?;
            if let Some(first) = windows.into_iter().next() {
                return Ok(first);
            }
            if Instant::now() > deadline {
                return Err(self.failure("the inspector lists no window"));
            }
            thread::sleep(WINDOW_POLL);
        }
    }

    pub(crate) fn window_properties(&self) -> Result<(Handle, WindowProperties), Failure> {
        let window = self.main_window()?;
        let properties = self
            .inspector
            .window(&window)
            .map_err(|e| self.failure(e))?;
        Ok((window, properties))
    }

    fn found(&self, filter: &Value) -> Result<Vec<Element>, Failure> {
        let (_, properties) = self.window_properties()?;
        self.inspector
            .elements(&properties.root_element_handle, filter)
            .map_err(|e| self.failure(e))
    }

    fn control(&self, label: &str) -> Result<Element, Failure> {
        let shown: Vec<Element> = self
            .labelled(label)?
            .into_iter()
            .filter(Element::shown)
            .collect();
        let controls: Vec<&Element> = shown
            .iter()
            .filter(|element| !element.is_plain(TEXT))
            .collect();
        let chosen: Vec<&Element> = if controls.is_empty() {
            shown.iter().collect()
        } else {
            controls
        };
        match chosen.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(self.failure(format!("nothing labelled {label:?} is shown"))),
            many => Err(self.failure(format!(
                "{} shown elements are labelled {label:?}: {}",
                many.len(),
                many.iter()
                    .map(|element| element.types.join("/"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }
}
