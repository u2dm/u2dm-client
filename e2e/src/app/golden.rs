use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs, thread};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::app::App;
use crate::element::{Element, Handle};
use crate::failure::{Failure, Outcome};
use crate::image::{Picture, Rect};
use crate::run_dir;
use crate::volatile::{self, IMAGE, TEXT, TEXT_INPUT, TYPES};

pub(crate) const BLESS_VAR: &str = "U2DM_E2E_BLESS";
const GOLDENS: &str = "e2e/goldens";
const MASK: [u8; 4] = [255, 0, 255, 255];
const MOST_ELEMENTS: usize = 1000;
const SETTLE_TRIES: usize = 50;
const SAME_FRAMES: usize = 3;
const SETTLE_STEP: Duration = Duration::from_millis(100);

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct Masks {
    width: u32,
    height: u32,
    rects: Vec<Rect>,
}

struct Frame {
    window: Handle,
    root: Handle,
    area: Option<Rect>,
    scale: f64,
}

impl App {
    pub fn golden(&self, name: &str) -> Outcome {
        let (window, properties) = self.window_properties()?;
        let frame = Frame {
            window,
            root: properties.root_element_handle,
            area: None,
            scale: properties.scale_factor,
        };
        self.compare(name, &frame)
    }

    pub fn golden_of(&self, name: &str, type_name: &str) -> Outcome {
        self.golden_cropped(name, type_name, Rect::from_logical)
    }

    pub fn golden_inside(&self, name: &str, type_name: &str) -> Outcome {
        self.golden_cropped(name, type_name, Rect::whole_pixels_of)
    }

    fn golden_cropped(
        &self,
        name: &str,
        type_name: &str,
        pixels: impl Fn(f64, f64, f64, f64, f64) -> Rect,
    ) -> Outcome {
        let (window, properties) = self.window_properties()?;
        let element = self.element(type_name)?;
        let frame = Frame {
            window,
            area: Some(pixels(
                element.x,
                element.y,
                element.width,
                element.height,
                properties.scale_factor,
            )),
            root: element.handle,
            scale: properties.scale_factor,
        };
        self.compare(name, &frame)
    }

    fn compare(&self, name: &str, frame: &Frame) -> Outcome {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
            return Err(Failure::new(format!(
                "a golden's name is lowercase words joined by hyphens, not {name:?}"
            )));
        }
        let (picture, masks) = self.settled(frame)?;
        let golden = golden_dir().join(format!("{name}.png"));
        let golden_masks = golden_dir().join(format!("{name}.masks.json"));
        if env::var_os(BLESS_VAR).is_some() {
            return self.bless(&golden, &golden_masks, &picture, &masks);
        }
        let Ok(recorded) = fs::read(&golden) else {
            self.keep(name, "actual", &picture);
            return Err(self.failure(format!(
                "there is no golden {}: record it with `just e2e-bless {}`",
                golden.display(),
                test_filter()
            )));
        };
        let recorded = Picture::decode(&recorded)
            .map_err(|e| self.failure(format!("{}: {e}", golden.display())))?;
        let recorded_masks: Masks = fs::read_to_string(&golden_masks)
            .map_err(|e| e.to_string())
            .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
            .map_err(|e| self.failure(format!("{}: {e}", golden_masks.display())))?;
        if (recorded.width, recorded.height) != (picture.width, picture.height) {
            self.keep(name, "actual", &picture);
            return Err(self.failure(format!(
                "the golden {} is {}x{} and the app now shows {}x{}",
                golden.display(),
                recorded.width,
                recorded.height,
                picture.width,
                picture.height
            )));
        }
        let mut mine = picture;
        let mut theirs = recorded;
        for mask in masks.rects.iter().chain(&recorded_masks.rects) {
            mine.paint(*mask, MASK);
            theirs.paint(*mask, MASK);
        }
        let Some(difference) = mine.difference(&theirs) else {
            return Ok(());
        };
        self.keep(name, "actual", &mine);
        self.keep(name, "diff", &difference.picture);
        let bounds = difference.bounds;
        let pixels = match difference.pixels {
            1 => "1 pixel differs".to_owned(),
            many => format!("{many} pixels differ"),
        };
        Err(self.failure(format!(
            "{pixels} from the golden {} within {}x{} at ({}, {}); {name}.actual.png and \
             {name}.diff.png are in the run directory; if the change is meant, re-record it with \
             `just e2e-bless {}`",
            golden.display(),
            bounds.width,
            bounds.height,
            bounds.x,
            bounds.y,
            test_filter()
        )))
    }

    fn settled(&self, frame: &Frame) -> Result<(Picture, Masks), Failure> {
        let mut masks = self.masks(frame)?;
        let mut previous: Option<Picture> = None;
        let mut same = 0;
        for _ in 0..SETTLE_TRIES {
            let shot = self.masked_shot(frame, &masks)?;
            if previous.as_ref() == Some(&shot) {
                same += 1;
            } else {
                same = 1;
            }
            if same == SAME_FRAMES {
                let again = self.masks(frame)?;
                if again == masks {
                    return Ok((shot, masks));
                }
                masks = again;
                previous = None;
                same = 0;
                continue;
            }
            previous = Some(shot);
            thread::sleep(SETTLE_STEP);
        }
        Err(self.failure(format!(
            "the window did not show the same picture {SAME_FRAMES} times in a row within \
             {SETTLE_TRIES} tries"
        )))
    }

    fn masked_shot(&self, frame: &Frame, masks: &Masks) -> Result<Picture, Failure> {
        let png = self
            .inspector
            .screenshot(&frame.window)
            .map_err(|e| self.failure(e))?;
        let whole = Picture::decode(&png).map_err(|e| self.failure(e))?;
        let mut picture = match frame.area {
            None => whole,
            Some(area) => whole
                .crop(area)
                .ok_or_else(|| self.failure("the element to compare lies outside the window"))?,
        };
        for mask in &masks.rects {
            picture.paint(*mask, MASK);
        }
        Ok(picture)
    }

    fn masks(&self, frame: &Frame) -> Result<Masks, Failure> {
        let png = self
            .inspector
            .screenshot(&frame.window)
            .map_err(|e| self.failure(e))?;
        let whole = Picture::decode(&png).map_err(|e| self.failure(e))?;
        let area = frame.area.unwrap_or_else(|| whole.whole());
        let mut rects: Vec<Rect> = self
            .moving_elements(&frame.root)?
            .iter()
            .filter(|element| element.shown())
            .filter_map(|element| {
                Rect::from_logical(
                    element.x,
                    element.y,
                    element.width,
                    element.height,
                    frame.scale,
                )
                .within(area)
            })
            .collect();
        rects.sort_unstable();
        rects.dedup();
        Ok(Masks {
            width: area.width,
            height: area.height,
            rects,
        })
    }

    fn moving_elements(&self, root: &Handle) -> Result<Vec<Element>, Failure> {
        let tree = self
            .inspector
            .tree(root, MOST_ELEMENTS)
            .map_err(|e| self.failure(e))?;
        let elements = if let Some(elements) = tree {
            elements
        } else {
            let mut elements = Vec::new();
            for type_name in TYPES.iter().chain(&[TEXT, TEXT_INPUT, IMAGE]) {
                let found = self
                    .inspector
                    .elements(root, &json!({ "matchElementTypeNameOrBase": type_name }))
                    .map_err(|e| self.failure(e))?;
                elements.extend(found);
            }
            elements
        };
        Ok(elements
            .into_iter()
            .filter(volatile::changes_by_itself)
            .collect())
    }

    fn bless(
        &self,
        golden: &Path,
        golden_masks: &Path,
        picture: &Picture,
        masks: &Masks,
    ) -> Outcome {
        let png = picture.encode().map_err(|e| self.failure(e))?;
        let text = serde_json::to_string_pretty(masks).map_err(|e| self.failure(e.to_string()))?;
        if let Some(parent) = golden.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| self.failure(format!("{}: {e}", parent.display())))?;
        }
        fs::write(golden, png).map_err(|e| self.failure(format!("{}: {e}", golden.display())))?;
        fs::write(golden_masks, text)
            .map_err(|e| self.failure(format!("{}: {e}", golden_masks.display())))?;
        let note = format!("recorded {}\n", golden.display());
        drop(io::stderr().write_all(note.as_bytes()));
        Ok(())
    }

    fn keep(&self, name: &str, kind: &str, picture: &Picture) {
        if let Ok(png) = picture.encode() {
            drop(fs::write(self.dir.join(format!("{name}.{kind}.png")), png));
        }
    }
}

fn golden_dir() -> PathBuf {
    run_dir::repo_root()
        .join(GOLDENS)
        .join(run_dir::test_path())
}

fn test_filter() -> String {
    thread::current().name().unwrap_or("").to_owned()
}
