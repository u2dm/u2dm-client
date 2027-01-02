use std::time::{Duration, Instant};

use crate::app::App;
use crate::element::Element;
use crate::failure::{Failure, Outcome};
use crate::image::{Picture, Rect};

const A_WHOLE_BLINK: Duration = Duration::from_millis(1100);

impl App {
    pub fn until_caret_in(&self, input: &Element) -> Outcome {
        self.until_inspected("a caret in the field", |app| {
            Ok(app.blinks(input)?.then_some(()))
        })
    }

    pub fn until_no_caret_in(&self, input: &Element) -> Outcome {
        self.until_inspected("no caret in the field", |app| {
            Ok((!app.blinks(input)?).then_some(()))
        })
    }

    fn blinks(&self, input: &Element) -> Result<bool, Failure> {
        let scale = self.window_properties()?.1.scale_factor;
        let area = Rect::from_logical(input.x, input.y, input.width, input.height, scale);
        let first = self.picture_of(area)?;
        let started = Instant::now();
        while started.elapsed() < A_WHOLE_BLINK {
            if self.picture_of(area)? != first {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn picture_of(&self, area: Rect) -> Result<Picture, Failure> {
        Picture::decode(&self.screenshot()?)
            .map_err(|e| self.failure(e))?
            .crop(area)
            .ok_or_else(|| self.failure("the field lies outside the window"))
    }
}
