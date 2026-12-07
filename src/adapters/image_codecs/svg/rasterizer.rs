use std::ffi::OsString;
use std::io::{self, ErrorKind, Read, Write};
use std::process::ExitCode;
use std::sync::{LazyLock, Mutex};

use i_slint_common::sharedfontique::{Collection, create_collection, svg as svg_fonts};
use image::codecs::qoi::QoiEncoder;
use image::{ExtendedColorType, ImageEncoder};
use resvg::tiny_skia::{IntSize, Pixmap, Transform};
use resvg::usvg::{Options, Tree};
#[cfg(unix)]
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

pub(super) const CAN_BE_CONFINED: bool = cfg!(unix);

#[cfg(unix)]
const CPU_LIMIT_SECONDS: u64 = 5;
#[cfg(unix)]
const HEAP_LIMIT_BYTES: u64 = 512 * 1024 * 1024;
#[cfg(unix)]
const CORE_LIMIT_THAT_DUMPS_NOTHING: u64 = 1;

pub(super) fn run(max_edge: Option<OsString>) -> ExitCode {
    match rasterize_stdin(max_edge) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            drop(writeln!(io::stderr(), "{reason}"));
            ExitCode::FAILURE
        }
    }
}

fn rasterize_stdin(max_edge: Option<OsString>) -> io::Result<()> {
    confine_this_process()?;
    let max_edge = max_edge
        .and_then(|edge| edge.to_str()?.parse().ok())
        .ok_or(ErrorKind::InvalidInput)?;
    let mut markup = Vec::new();
    io::stdin().lock().read_to_end(&mut markup)?;
    let canvas = draw(&String::from_utf8_lossy(&markup), max_edge)?;
    write_qoi(canvas)
}

#[cfg(unix)]
fn confine_this_process() -> io::Result<()> {
    for (resource, wanted) in [
        (Resource::Cpu, CPU_LIMIT_SECONDS),
        (Resource::Data, HEAP_LIMIT_BYTES),
        (Resource::Core, CORE_LIMIT_THAT_DUMPS_NOTHING),
    ] {
        let limit = getrlimit(resource)
            .maximum
            .map_or(wanted, |already| already.min(wanted));
        setrlimit(
            resource,
            Rlimit {
                current: Some(limit),
                maximum: Some(limit),
            },
        )?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn confine_this_process() -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

fn draw(markup: &str, max_edge: u32) -> io::Result<Pixmap> {
    let drawing =
        Tree::from_str(markup, &options_reading_no_other_file()).map_err(io::Error::other)?;
    let frame = IntSize::from_wh(max_edge, max_edge).ok_or(ErrorKind::InvalidInput)?;
    let natural = drawing.size();
    let pixels = natural.scale_to(frame.to_size()).to_int_size();
    let mut canvas = Pixmap::new(pixels.width(), pixels.height()).ok_or(ErrorKind::InvalidInput)?;
    let scaled = pixels.to_size();
    let scale = Transform::from_scale(
        scaled.width() / natural.width(),
        scaled.height() / natural.height(),
    );
    resvg::render(&drawing, scale, &mut canvas.as_mut());
    Ok(canvas)
}

fn options_reading_no_other_file() -> Options<'static> {
    let system_fonts = LazyLock::new(|| Mutex::new(create_collection(false)));
    let mut options = svg_fonts::options(move |families, attributes, character| {
        let mut fonts = system_fonts.lock().ok()?;
        let Collection {
            inner,
            source_cache,
            ..
        } = &mut *fonts;
        svg_fonts::query_font(inner, source_cache, families, attributes, character)
    });
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options
}

fn write_qoi(canvas: Pixmap) -> io::Result<()> {
    let (width, height) = (canvas.width(), canvas.height());
    let mut stdout = io::stdout().lock();
    QoiEncoder::new(&mut stdout)
        .write_image(
            &canvas.take_demultiplied(),
            width,
            height,
            ExtendedColorType::Rgba8,
        )
        .map_err(io::Error::other)?;
    stdout.flush()
}
