mod heif;
pub mod svg;
pub mod upright;

use std::sync::Once;

use jxl_oxide::integration::register_image_decoding_hook;

const FILE_TYPE_BOX: &[u8] = b"ftyp";
const QOI_MAGIC: &[u8] = b"qoif";
const QOI_EXTENSION: &str = "qoi";
const JXL_CODESTREAM: &[u8] = &[0xff, 0x0a];
const JXL_CONTAINER: &[u8] = &[
    0x00, 0x00, 0x00, 0x0c, b'J', b'X', b'L', b' ', 0x0d, 0x0a, 0x87, 0x0a,
];
const JXL_EXTENSION: &str = "jxl";

const HEIF_BRANDS: &[(&[u8; 4], &str)] = &[
    (b"heic", "heic"),
    (b"heix", "heic"),
    (b"hevc", "heic"),
    (b"hevx", "heic"),
    (b"heim", "heic"),
    (b"heis", "heic"),
    (b"hevm", "heic"),
    (b"hevs", "heic"),
    (b"mif1", "heif"),
    (b"msf1", "heif"),
    (b"avif", "avif"),
    (b"avis", "avif"),
];

static INSTALLED: Once = Once::new();

pub fn install() {
    INSTALLED.call_once(|| {
        register_image_decoding_hook();
        heif::register();
    });
}

pub fn rendered_extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(QOI_MAGIC) {
        Some(QOI_EXTENSION)
    } else {
        hooked_extension(data)
    }
}

pub fn hooked_extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(JXL_CODESTREAM) || data.starts_with(JXL_CONTAINER) {
        Some(JXL_EXTENSION)
    } else {
        heif_extension(data)
    }
}

fn heif_extension(data: &[u8]) -> Option<&'static str> {
    if data.get(4..8)? != FILE_TYPE_BOX {
        return None;
    }
    let brand = data.get(8..12)?;
    HEIF_BRANDS
        .iter()
        .find(|(known, _)| known.as_slice() == brand)
        .map(|(_, extension)| *extension)
}
