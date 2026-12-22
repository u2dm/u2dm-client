use std::io::Cursor;

use png::{BitDepth, ColorType, Compression, Decoder, Encoder, Transformations};
use serde::{Deserialize, Serialize};

const CHANNELS: usize = 4;
const DIFFERENT: [u8; CHANNELS] = [255, 0, 0, 255];

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Rect {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

pub(crate) struct Difference {
    pub(crate) pixels: usize,
    pub(crate) bounds: Rect,
    pub(crate) picture: Picture,
}

impl Rect {
    pub(crate) fn from_logical(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Self {
        let left = to_pixel((x * scale).floor());
        let top = to_pixel((y * scale).floor());
        let right = to_pixel(((x + width) * scale).ceil());
        let bottom = to_pixel(((y + height) * scale).ceil());
        Self {
            x: left,
            y: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        }
    }

    pub(crate) fn whole_pixels_of(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Self {
        let left = to_pixel((x * scale).ceil());
        let top = to_pixel((y * scale).ceil());
        let right = to_pixel(((x + width) * scale).floor());
        let bottom = to_pixel(((y + height) * scale).floor());
        Self {
            x: left,
            y: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        }
    }

    pub(crate) fn within(self, outer: Self) -> Option<Self> {
        let left = self.x.max(outer.x);
        let top = self.y.max(outer.y);
        let right = self.right().min(outer.right());
        let bottom = self.bottom().min(outer.bottom());
        (right > left && bottom > top).then(|| Self {
            x: left.saturating_sub(outer.x),
            y: top.saturating_sub(outer.y),
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        })
    }

    const fn right(self) -> u32 {
        self.x.saturating_add(self.width)
    }

    const fn bottom(self) -> u32 {
        self.y.saturating_add(self.height)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_pixel(value: f64) -> u32 {
    if value.is_nan() || value <= 0.0 {
        0
    } else if value >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        value as u32
    }
}

impl Picture {
    pub(crate) fn decode(png: &[u8]) -> Result<Self, String> {
        let mut decoder = Decoder::new(Cursor::new(png));
        decoder
            .set_transformations(Transformations::normalize_to_color8() | Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let size = reader
            .output_buffer_size()
            .ok_or("the picture is too large")?;
        let mut rgba = vec![0; size];
        let frame = reader.next_frame(&mut rgba).map_err(|e| e.to_string())?;
        if frame.color_type != ColorType::Rgba || frame.bit_depth != BitDepth::Eight {
            return Err(format!(
                "the picture is {:?} at {:?}, not 8-bit RGBA",
                frame.color_type, frame.bit_depth
            ));
        }
        rgba.truncate(frame.buffer_size());
        Ok(Self {
            width: frame.width,
            height: frame.height,
            rgba,
        })
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        let mut png = Vec::new();
        let mut encoder = Encoder::new(&mut png, self.width, self.height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::High);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&self.rgba)
            .map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(png)
    }

    pub(crate) const fn whole(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    pub(crate) fn crop(&self, area: Rect) -> Option<Self> {
        let area = area.within(self.whole())?;
        let mut rgba = Vec::with_capacity(pixel_bytes(area.width, area.height));
        for row in area.y..area.bottom() {
            let start = self.offset(area.x, row);
            rgba.extend_from_slice(self.rgba.get(start..start + pixel_bytes(area.width, 1))?);
        }
        Some(Self {
            width: area.width,
            height: area.height,
            rgba,
        })
    }

    pub(crate) fn paint(&mut self, area: Rect, colour: [u8; CHANNELS]) {
        let Some(area) = area.within(self.whole()) else {
            return;
        };
        for row in area.y..area.bottom() {
            let start = self.offset(area.x, row);
            let Some(pixels) = self.rgba.get_mut(start..start + pixel_bytes(area.width, 1)) else {
                continue;
            };
            for pixel in pixels.as_chunks_mut::<CHANNELS>().0 {
                *pixel = colour;
            }
        }
    }

    pub(crate) fn difference(&self, other: &Self) -> Option<Difference> {
        let mut picture = self.clone();
        let mut pixels = 0_usize;
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        let width = usize::try_from(self.width).unwrap_or(usize::MAX).max(1);
        let pairs = picture
            .rgba
            .as_chunks_mut::<CHANNELS>()
            .0
            .iter_mut()
            .zip(other.rgba.as_chunks::<CHANNELS>().0);
        for (index, (mine, theirs)) in pairs.enumerate() {
            if mine == theirs {
                for channel in mine.iter_mut() {
                    *channel = faded(*channel);
                }
                continue;
            }
            *mine = DIFFERENT;
            pixels = pixels.saturating_add(1);
            let x = u32::try_from(index % width).unwrap_or(u32::MAX);
            let y = u32::try_from(index / width).unwrap_or(u32::MAX);
            bounds = Some(bounds.map_or((x, y, x, y), |(left, top, right, bottom)| {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }));
        }
        let (left, top, right, bottom) = bounds?;
        Some(Difference {
            pixels,
            bounds: Rect {
                x: left,
                y: top,
                width: right.saturating_sub(left).saturating_add(1),
                height: bottom.saturating_sub(top).saturating_add(1),
            },
            picture,
        })
    }

    fn offset(&self, x: u32, y: u32) -> usize {
        pixel_bytes(self.width, y) + pixel_bytes(x, 1)
    }
}

fn pixel_bytes(width: u32, height: u32) -> usize {
    let pixels = u64::from(width) * u64::from(height) * CHANNELS as u64;
    usize::try_from(pixels).unwrap_or(usize::MAX)
}

const fn faded(channel: u8) -> u8 {
    channel / 4 + 191
}
