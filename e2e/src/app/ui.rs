use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::app::App;
use crate::element::{Element, Handle};
use crate::failure::{Failure, Outcome};
use crate::inspector::{KeyEvent, WindowProperties};
use crate::scroll::Scroll;
use crate::volatile::TEXT;
use crate::zoom::Point;

const WINDOW_WAIT: Duration = Duration::from_secs(10);
const SCROLL_PROBE: &str = "TimelineContent::probe-scroll";
const SWIPE_PROBE: &str = "ChatScreen::probe-swipe";
const SWIPING: &str = "swiping=1";
const VIEWER_SCROLL_PROBE: &str = "ViewerStage::probe-scroll";
const VIEWER_SCROLLING: &str = "scrolling=1";
const VIEWER_OPENING: &str = "opening=1";
const COMPOSER: &str = "ComposerField";
const COMPOSER_INPUT: &str = "ComposerField::text-input";
const FOCUS_RING: &str = "FocusRing";
const CLICK_AGAIN_AFTER: Duration = Duration::from_secs(1);
const WINDOW_POLL: Duration = Duration::from_millis(100);
const INCREMENT: &str = "Increment";
const DECREMENT: &str = "Decrement";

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

    pub fn descendants(&self, element: &Element, type_name: &str) -> Result<Vec<Element>, Failure> {
        self.inspector
            .elements(
                &element.handle,
                &json!({ "matchElementTypeNameOrBase": type_name }),
            )
            .map_err(|e| self.failure(e))
    }

    pub fn reaching_past(
        &self,
        holder: &Element,
        type_names: &[&str],
    ) -> Result<Vec<Element>, Failure> {
        let mut past = Vec::new();
        for type_name in type_names {
            let parts = self.descendants(holder, type_name)?;
            past.extend(
                parts
                    .into_iter()
                    .filter(|part| part.shown() && !part.inside(holder)),
            );
        }
        Ok(past)
    }

    pub fn holding_inside(&self, holder: &str, type_names: &[&str]) -> Result<Element, Failure> {
        self.until_shown(holder)?;
        let holder = self.element(holder)?;
        let past = self.reaching_past(&holder, type_names)?;
        if past.is_empty() {
            return Ok(holder);
        }
        Err(self.failure(format!("past {holder:?}: {past:#?}")))
    }

    pub fn reread(&self, element: &Element) -> Result<Element, Failure> {
        self.inspector
            .element(&element.handle)
            .map_err(|e| self.failure(e))?
            .ok_or_else(|| self.failure("an element the inspector listed is gone"))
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

    pub fn hover(&self, element: &Element) -> Outcome {
        self.inspector
            .hover(&element.handle)
            .map_err(|e| self.failure(e))
    }

    pub fn activate(&self, element: &Element) -> Outcome {
        self.inspector
            .activate(&element.handle)
            .map_err(|e| self.failure(e))
    }

    pub fn drag(&self, element: &Element, dx: f64, dy: f64) -> Outcome {
        let (x, y) = element.centre();
        self.inspector
            .drag(&element.handle, x + dx, y + dy)
            .map_err(|e| self.failure(e))
    }

    pub fn scroll_over(&self, element: &Element, dx: f64, dy: f64) -> Outcome {
        self.inspector
            .scroll(&element.handle, dx, dy)
            .map_err(|e| self.failure(e))
    }

    pub fn double_click(&self, element: &Element) -> Outcome {
        self.inspector
            .double_click(&element.handle)
            .map_err(|e| self.failure(e))
    }

    pub fn point_at(&self, at: Point) -> Outcome {
        let window = self.main_window()?;
        self.inspector
            .point(&window, at)
            .map_err(|e| self.failure(e))
    }

    pub fn wheel_at(&self, at: Point, dx: f64, dy: f64) -> Outcome {
        let window = self.main_window()?;
        self.inspector
            .wheel(&window, at, dx, dy)
            .map_err(|e| self.failure(e))
    }

    pub fn increment(&self, element: &Element) -> Outcome {
        self.inspector
            .act(&element.handle, INCREMENT)
            .map_err(|e| self.failure(e))
    }

    pub fn decrement(&self, element: &Element) -> Outcome {
        self.inspector
            .act(&element.handle, DECREMENT)
            .map_err(|e| self.failure(e))
    }

    pub fn window_count(&self) -> Result<usize, Failure> {
        self.inspector
            .windows()
            .map(|windows| windows.len())
            .map_err(|e| self.failure(e))
    }

    pub fn focus_composer(&self) -> Outcome {
        let mut clicked: Option<Instant> = None;
        self.until_inspected("the composer's focus ring", |app| {
            if app.composer_focused()? {
                return Ok(Some(()));
            }
            if clicked.is_none_or(|at| at.elapsed() > CLICK_AGAIN_AFTER) {
                app.click_element(&app.by_id(COMPOSER_INPUT)?)?;
                clicked = Some(Instant::now());
            }
            Ok(None)
        })
    }

    pub fn composer_focused(&self) -> Result<bool, Failure> {
        let field = self.element(COMPOSER)?;
        Ok(self
            .elements(FOCUS_RING)?
            .iter()
            .any(|ring| ring.shown() && ring.covers(&field)))
    }

    pub fn by_id(&self, id: &str) -> Result<Element, Failure> {
        let window = self.main_window()?;
        let handles = self
            .inspector
            .by_id(&window, id)
            .map_err(|e| self.failure(e))?;
        let Some(handle) = handles.first() else {
            return Err(self.failure(format!("nothing has the id {id}")));
        };
        self.inspector
            .element(handle)
            .map_err(|e| self.failure(e))?
            .ok_or_else(|| self.failure(format!("{id} is gone")))
    }

    pub fn set_text(&self, label: &str, text: &str) -> Outcome {
        let target = self.control(label)?;
        self.fill(&target, text)
    }

    pub fn fill(&self, element: &Element, text: &str) -> Outcome {
        self.inspector
            .set_value(&element.handle, text)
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

    pub fn call_swiping(&self) -> Result<bool, Failure> {
        let probe = self.by_id(SWIPE_PROBE)?;
        Ok(probe.description.as_deref() == Some(SWIPING))
    }

    pub fn viewer_scrolling(&self) -> Result<bool, Failure> {
        self.viewer_says(VIEWER_SCROLLING)
    }

    pub fn viewer_opening(&self) -> Result<bool, Failure> {
        self.viewer_says(VIEWER_OPENING)
    }

    fn viewer_says(&self, state: &str) -> Result<bool, Failure> {
        let probe = self.by_id(VIEWER_SCROLL_PROBE)?;
        Ok(probe
            .description
            .is_some_and(|states| states.split(';').any(|said| said == state)))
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
        self.until_inspected(&format!("something labelled {label:?} shown"), |app| {
            let shown: Vec<Element> = app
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
                [one] => Ok(Some((*one).clone())),
                [] => Ok(None),
                many => Err(app.failure(format!(
                    "{} shown elements are labelled {label:?}: {}",
                    many.len(),
                    many.iter()
                        .map(|element| element.types.join("/"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ))),
            }
        })
    }
}
