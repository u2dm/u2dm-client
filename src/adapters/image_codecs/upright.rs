use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader, ImageResult, Limits};

use super::svg;

const DECODE_MAX_PIXELS: u64 = 8192 * 8192;
const DECODE_MAX_ALLOC: u64 = 4 * DECODE_MAX_PIXELS;

pub fn decode_limits() -> Limits {
    let mut limits = Limits::no_limits();
    limits.max_alloc = Some(DECODE_MAX_ALLOC);
    limits
}

pub fn read_upright(path: &Path, svg_edge: u32) -> ImageResult<DynamicImage> {
    if svg::is_svg_file(path)? {
        return svg::rasterize_in_a_confined_process(path, svg_edge);
    }
    let mut limits = decode_limits();
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    limits.reserve(decoder.total_bytes())?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}
