use crate::element::Element;

const SAME_PLACE: f64 = 1.5;
const MIDDLE: (f64, f64) = (0.5, 0.5);

pub type Point = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    #[must_use]
    pub fn of(element: &Element) -> Self {
        Self {
            x: element.x,
            y: element.y,
            width: element.width,
            height: element.height,
        }
    }

    #[must_use]
    pub fn at(&self, across: f64, down: f64) -> Point {
        (
            across.mul_add(self.width, self.x),
            down.mul_add(self.height, self.y),
        )
    }

    #[must_use]
    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..*self
        }
    }

    #[must_use]
    pub fn grown(&self, outset: f64) -> Self {
        Self {
            x: self.x - outset,
            y: self.y - outset,
            width: 2.0_f64.mul_add(outset, self.width),
            height: 2.0_f64.mul_add(outset, self.height),
        }
    }

    #[must_use]
    pub fn near(&self, other: &Self) -> bool {
        [
            self.x - other.x,
            self.y - other.y,
            self.width - other.width,
            self.height - other.height,
        ]
        .iter()
        .all(|apart| apart.abs() <= SAME_PLACE)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ZoomView {
    pub area: Area,
    pub source: (f64, f64),
}

impl ZoomView {
    #[must_use]
    pub fn whole(&self) -> f64 {
        (self.area.width / self.source.0).min(self.area.height / self.source.1)
    }

    #[must_use]
    pub fn centred(&self, scale: f64) -> Area {
        self.placed(MIDDLE, self.area.at(0.5, 0.5), scale)
    }

    #[must_use]
    pub fn zoomed(&self, shown: &Area, at: Point, scale: f64) -> Area {
        let held = (
            (at.0 - shown.x) / shown.width,
            (at.1 - shown.y) / shown.height,
        );
        self.placed(held, at, scale)
    }

    fn placed(&self, held: Point, at: Point, scale: f64) -> Area {
        let (x, width) = along(
            self.area.x,
            self.area.width,
            self.source.0 * scale,
            held.0,
            at.0,
        );
        let (y, height) = along(
            self.area.y,
            self.area.height,
            self.source.1 * scale,
            held.1,
            at.1,
        );
        Area {
            x,
            y,
            width,
            height,
        }
    }
}

fn along(start: f64, view: f64, picture: f64, held: f64, at: f64) -> (f64, f64) {
    let middle = start + view / 2.0;
    let centre = if picture <= view {
        0.5
    } else {
        let half = view / picture / 2.0;
        (held + (middle - at) / picture).clamp(half, 1.0 - half)
    };
    (centre.mul_add(-picture, middle), picture)
}
