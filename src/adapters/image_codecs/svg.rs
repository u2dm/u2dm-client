mod rasterizer;

use std::env;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};

use image::error::{DecodingError, ImageFormatHint, LimitError, LimitErrorKind};
use image::{DynamicImage, ImageError, ImageFormat, ImageResult};

pub const EXTENSION: &str = "svg";

const FORMAT_NAME: &str = "SVG";
const NAMESPACE: &[u8] = b"http://www.w3.org/2000/svg";
const UTF8_BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";
const SNIFFED_HEAD_BYTES: usize = 8192;
const RASTERIZER_FLAG: &str = "--rasterize-svg";
const RUNNING_BINARY: &str = "/proc/self/exe";

pub fn is_svg(data: &[u8]) -> bool {
    let head = data.get(..SNIFFED_HEAD_BYTES).unwrap_or(data);
    let markup = head
        .strip_prefix(UTF8_BYTE_ORDER_MARK)
        .unwrap_or(head)
        .trim_ascii_start();
    markup.starts_with(b"<")
        && markup
            .windows(NAMESPACE.len())
            .any(|bytes| bytes == NAMESPACE)
}

pub fn is_svg_file(path: &Path) -> io::Result<bool> {
    let mut head = Vec::with_capacity(SNIFFED_HEAD_BYTES);
    File::open(path)?
        .take(SNIFFED_HEAD_BYTES as u64)
        .read_to_end(&mut head)?;
    Ok(is_svg(&head))
}

pub fn rasterizer_cli() -> Option<ExitCode> {
    let mut args = env::args_os().skip(1);
    (args.next()? == RASTERIZER_FLAG).then(|| rasterizer::run(args.next()))
}

pub fn rasterize_in_a_confined_process(path: &Path, max_edge: u32) -> ImageResult<DynamicImage> {
    if !rasterizer::CAN_BE_CONFINED {
        return Err(ImageError::Unsupported(format_hint().into()));
    }
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(own_binary()?)
        .arg(RASTERIZER_FLAG)
        .arg(max_edge.to_string())
        .stdin(File::open(path)?)
        .output()?;
    if status.success() {
        return image::load_from_memory_with_format(&stdout, ImageFormat::Qoi);
    }
    let reason = String::from_utf8_lossy(&stderr);
    let exited_by_itself = status.code().is_some();
    if exited_by_itself {
        return Err(ImageError::Decoding(DecodingError::new(
            format_hint(),
            reason.trim(),
        )));
    }
    tracing::debug!(%status, "the SVG rasterizer hit its limits: {}", reason.trim());
    Err(ImageError::Limits(LimitError::from_kind(
        LimitErrorKind::InsufficientMemory,
    )))
}

fn format_hint() -> ImageFormatHint {
    ImageFormatHint::Name(FORMAT_NAME.to_owned())
}

fn own_binary() -> io::Result<PathBuf> {
    if cfg!(target_os = "linux") {
        Ok(PathBuf::from(RUNNING_BINARY))
    } else {
        env::current_exe()
    }
}
