#[cfg(not(feature = "heif"))]
pub(super) fn register() {}

#[cfg(feature = "heif")]
pub(super) fn register() {
    backend::register();
}

#[cfg(feature = "heif")]
mod backend {
    use std::io::{Seek, SeekFrom};
    use std::sync::LazyLock;

    use image::error::{
        DecodingError, ImageFormatHint, LimitError, LimitErrorKind, UnsupportedError,
        UnsupportedErrorKind,
    };
    use image::hooks::{GenericReader, register_decoding_hook, register_format_detection_hook};
    use image::{ColorType, ImageDecoder, ImageError, ImageResult};
    use libheif_rs::{
        ColorSpace, DecodingOptions, HeifContext, HeifError, HeifErrorCode, HeifErrorSubCode,
        ImageHandle, LibHeif, Plane, RgbChroma, StreamReader,
    };

    use super::super::HEIF_BRANDS;

    const FORMAT_NAME: &str = "HEIF";
    const BRAND_MASK: [u8; 12] = [
        0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    ];

    static LIBRARY: LazyLock<Option<LibHeif>> = LazyLock::new(|| LibHeif::new_checked().ok());
    static SIGNATURES: LazyLock<Vec<(&'static str, [u8; 12])>> = LazyLock::new(|| {
        HEIF_BRANDS
            .iter()
            .map(|(brand, extension)| (*extension, file_type_signature(**brand)))
            .collect()
    });

    pub(super) fn register() {
        for (extension, signature) in SIGNATURES.iter() {
            register_decoding_hook((*extension).into(), Box::new(open_decoder));
            register_format_detection_hook((*extension).into(), signature, Some(&BRAND_MASK));
        }
    }

    fn file_type_signature(brand: [u8; 4]) -> [u8; 12] {
        let [first, second, third, fourth] = brand;
        [
            0x00, 0x00, 0x00, 0x00, b'f', b't', b'y', b'p', first, second, third, fourth,
        ]
    }

    fn open_decoder(reader: GenericReader<'_>) -> ImageResult<Box<dyn ImageDecoder + '_>> {
        Ok(Box::new(HeifDecoder::new(reader)?))
    }

    #[derive(Clone, Copy)]
    enum Layout {
        Opaque,
        Translucent,
    }

    impl Layout {
        fn of(handle: &ImageHandle) -> Self {
            if handle.has_alpha_channel() {
                Self::Translucent
            } else {
                Self::Opaque
            }
        }

        fn color_type(self) -> ColorType {
            match self {
                Self::Opaque => ColorType::Rgb8,
                Self::Translucent => ColorType::Rgba8,
            }
        }

        fn chroma(self) -> RgbChroma {
            match self {
                Self::Opaque => RgbChroma::Rgb,
                Self::Translucent => RgbChroma::Rgba,
            }
        }
    }

    struct HeifDecoder<'a> {
        handle: ImageHandle,
        layout: Layout,
        _context: HeifContext<'a>,
    }

    impl<'a> HeifDecoder<'a> {
        fn new(mut reader: GenericReader<'a>) -> ImageResult<Self> {
            let size = reader.seek(SeekFrom::End(0))?;
            reader.rewind()?;
            let context = HeifContext::read_from_reader(Box::new(StreamReader::new(reader, size)))
                .map_err(image_error)?;
            let handle = context.primary_image_handle().map_err(image_error)?;
            Ok(Self {
                layout: Layout::of(&handle),
                handle,
                _context: context,
            })
        }
    }

    impl ImageDecoder for HeifDecoder<'_> {
        fn dimensions(&self) -> (u32, u32) {
            (self.handle.width(), self.handle.height())
        }

        fn color_type(&self) -> ColorType {
            self.layout.color_type()
        }

        fn read_image(self, buf: &mut [u8]) -> ImageResult<()> {
            let library = LIBRARY
                .as_ref()
                .ok_or_else(|| unsupported("libheif could not be initialised"))?;
            let options = DecodingOptions::new().map(|mut options| {
                options.set_convert_hdr_to_8bit(true);
                options
            });
            let image = library
                .decode(&self.handle, ColorSpace::Rgb(self.layout.chroma()), options)
                .map_err(image_error)?;
            let planes = image.planes();
            let plane = planes
                .interleaved
                .ok_or_else(|| damaged("libheif returned no interleaved plane"))?;
            copy_rows(&plane, self.dimensions(), self.layout.color_type(), buf)
        }

        fn read_image_boxed(self: Box<Self>, buf: &mut [u8]) -> ImageResult<()> {
            (*self).read_image(buf)
        }
    }

    fn copy_rows(
        plane: &Plane<&[u8]>,
        (width, height): (u32, u32),
        color_type: ColorType,
        buf: &mut [u8],
    ) -> ImageResult<()> {
        if (plane.width, plane.height) != (width, height) {
            return Err(damaged("libheif decoded another size than it declared"));
        }
        let row = usize::try_from(width)
            .ok()
            .and_then(|pixels| pixels.checked_mul(usize::from(color_type.bytes_per_pixel())))
            .filter(|row| *row > 0 && *row <= plane.stride)
            .ok_or_else(|| damaged("libheif returned rows wider than their stride"))?;
        let rows = usize::try_from(height).map_err(|_| damaged("the image is too tall"))?;
        let mut copied = 0;
        for (target, source) in buf
            .chunks_exact_mut(row)
            .zip(plane.data.chunks(plane.stride))
        {
            let pixels = source
                .get(..row)
                .ok_or_else(|| damaged("libheif returned a short row"))?;
            target.copy_from_slice(pixels);
            copied += 1;
        }
        if copied == rows {
            Ok(())
        } else {
            Err(damaged("libheif returned fewer rows than the image has"))
        }
    }

    fn image_error(error: HeifError) -> ImageError {
        match (error.code, error.sub_code) {
            (
                HeifErrorCode::UnsupportedFeature
                | HeifErrorCode::UnsupportedFileType
                | HeifErrorCode::PluginLoadingError,
                _,
            )
            | (_, HeifErrorSubCode::UnsupportedCodec | HeifErrorSubCode::PluginIsNotLoaded) => {
                unsupported(&error.to_string())
            }
            (HeifErrorCode::MemoryAllocationError, _)
            | (_, HeifErrorSubCode::SecurityLimitExceeded) => {
                ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory))
            }
            _ => ImageError::Decoding(DecodingError::new(
                ImageFormatHint::Name(FORMAT_NAME.into()),
                error,
            )),
        }
    }

    fn unsupported(reason: &str) -> ImageError {
        ImageError::Unsupported(UnsupportedError::from_format_and_kind(
            ImageFormatHint::Name(FORMAT_NAME.into()),
            UnsupportedErrorKind::GenericFeature(reason.to_owned()),
        ))
    }

    fn damaged(reason: &str) -> ImageError {
        ImageError::Decoding(DecodingError::new(
            ImageFormatHint::Name(FORMAT_NAME.into()),
            reason.to_owned(),
        ))
    }
}
