//! Decode and encode a fresh raster so file names, EXIF data and extra file
//! contents never enter either saved chat history or the provider request.
use base64::{Engine, engine::general_purpose::STANDARD};
use home_model::{Blueprint, Command, Point, Project, Result, exchange, storage};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder};
use std::{io::Cursor, path::Path, sync::Arc};

pub const MAX_IMAGES: usize = 4;
pub(super) const LIMIT_MESSAGE: &str = "Attach up to four images per message.";

// 1.0 stored a nullable single image. Accept that format and bound the
// number of decoded attachments even in manually edited archives.
#[cfg(feature = "desktop")]
pub(super) fn read_set<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Attachment>, D::Error> {
    use serde::de::{Error, SeqAccess, Visitor};
    struct Set;
    impl<'de> Visitor<'de> for Set {
        type Value = Vec<Attachment>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a prepared image or list of images")
        }
        fn visit_unit<E: Error>(self) -> std::result::Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_borrowed_str<E: Error>(self, s: &'de str) -> std::result::Result<Self::Value, E> {
            let value = serde::de::value::BorrowedStrDeserializer::<E>::new(s);
            Ok(vec![serde::Deserialize::deserialize(value)?])
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut images = Vec::new();
            while images.len() < MAX_IMAGES {
                let Some(image) = seq.next_element()? else {
                    return Ok(images);
                };
                images.push(image);
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(Error::custom(LIMIT_MESSAGE));
            }
            Ok(images)
        }
    }
    d.deserialize_any(Set)
}

const MAX_FILE: usize = 20 * 1024 * 1024;
const MAX_SIDE: u32 = 2048;
const INVALID: &str = "Choose a PNG, JPEG or WebP up to 20 MiB and 32 megapixels.";

struct Raster {
    width: u32,
    height: u32,
    media: &'static str,
    bytes: Vec<u8>,
    #[cfg(feature = "desktop")]
    thumbnail: image::RgbaImage,
}

#[derive(Clone)]
pub struct Attachment(Arc<Raster>);

// Archive only the prepared image. Never read a path supplied by a transcript
// or re-encode a JPEG every time the conversation is opened.
#[cfg(feature = "desktop")]
impl serde::Serialize for Attachment {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0.bytes))
    }
}

#[cfg(feature = "desktop")]
impl<'de> serde::Deserialize<'de> for Attachment {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error;
        let value = <&str>::deserialize(de)?;
        if value.len() > 8 * 1024 * 1024 {
            return Err(D::Error::custom(INVALID));
        }
        let bytes = STANDARD.decode(value).map_err(D::Error::custom)?;
        let media = match image::guess_format(&bytes) {
            Ok(ImageFormat::Png) => "image/png",
            Ok(ImageFormat::Jpeg) => "image/jpeg",
            _ => return Err(D::Error::custom(INVALID)),
        };
        let (w, h) = exchange::image_dimensions(&bytes).map_err(D::Error::custom)?;
        if w.max(h) > MAX_SIDE {
            return Err(D::Error::custom(INVALID));
        }
        let pixels = exchange::decode_image(&bytes).map_err(D::Error::custom)?;
        Ok(Self::prepared(pixels, media, bytes))
    }
}

impl Attachment {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = storage::read_bytes(path, MAX_FILE).map_err(|_| INVALID)?;
        Self::decode(&bytes)
    }

    pub(super) fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_FILE {
            return Err(INVALID.into());
        }
        let format = image::guess_format(bytes).map_err(|_| INVALID)?;
        if !matches!(
            format,
            ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
        ) {
            return Err(INVALID.into());
        }
        exchange::image_dimensions(bytes).map_err(|_| INVALID)?;
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(200_000_000);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().map_err(|_| INVALID)?;
        let orientation = decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
        picture.apply_orientation(orientation);
        Self::prepare(picture)
    }

    #[cfg(feature = "desktop")]
    pub fn paste() -> Result<Self> {
        let mut clipboard = arboard::Clipboard::new().map_err(|_| "Clipboard unavailable.")?;
        let raw = clipboard
            .get_image()
            .map_err(|_| "Copy an image before pasting.")?;
        if !(1..=32_000_000).contains(&raw.width.saturating_mul(raw.height)) {
            return Err(INVALID.into());
        }
        let image =
            image::RgbaImage::from_raw(raw.width as u32, raw.height as u32, raw.bytes.into_owned())
                .ok_or(INVALID)?;
        Self::prepare(DynamicImage::ImageRgba8(image))
    }

    pub(super) fn prepare(picture: DynamicImage) -> Result<Self> {
        let picture = if picture.width().max(picture.height()) > MAX_SIDE {
            picture.thumbnail(MAX_SIDE, MAX_SIDE)
        } else {
            picture
        };
        let mut pixels = picture.into_rgba8();
        // Keep transparent line drawings legible on providers that flatten to black.
        for pixel in pixels.pixels_mut() {
            let a = pixel[3] as u16;
            if a != 255 {
                for channel in &mut pixel.0[..3] {
                    *channel = ((*channel as u16 * a + 255 * (255 - a) + 127) / 255) as u8;
                }
                pixel[3] = 255;
            }
        }
        // Keep diagrams lossless. For high-entropy photos bound upload size.
        let mut bytes = exchange::png(&pixels)?;
        let media = if bytes.len() <= 2 * 1024 * 1024 {
            "image/png"
        } else {
            bytes = Vec::new();
            let rgb = DynamicImage::ImageRgba8(pixels.clone()).into_rgb8();
            JpegEncoder::new_with_quality(&mut bytes, 90)
                .encode_image(&rgb)
                .map_err(|_| INVALID)?;
            if bytes.len() > 6 * 1024 * 1024 {
                return Err(INVALID.into());
            }
            "image/jpeg"
        };
        bytes.shrink_to_fit();
        Ok(Self::prepared(pixels, media, bytes))
    }

    fn prepared(pixels: image::RgbaImage, media: &'static str, bytes: Vec<u8>) -> Self {
        let (width, height) = pixels.dimensions();
        Self(Arc::new(Raster {
            width,
            height,
            media,
            bytes,
            #[cfg(feature = "desktop")]
            thumbnail: if width.max(height) > 400 {
                DynamicImage::ImageRgba8(pixels)
                    .thumbnail(400, 400)
                    .into_rgba8()
            } else {
                pixels
            },
        }))
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.0.width, self.0.height)
    }

    pub(crate) fn pixels(&self) -> Result<image::RgbaImage> {
        exchange::decode_image(&self.0.bytes)
    }

    #[cfg(feature = "desktop")]
    pub fn thumbnail(&self) -> &image::RgbaImage {
        &self.0.thumbnail
    }

    pub(super) fn encoded_len(&self) -> usize {
        self.0.bytes.len()
    }

    pub(super) fn data_url(&self) -> String {
        let mut url = format!("data:{};base64,", self.0.media);
        STANDARD.encode_string(&self.0.bytes, &mut url);
        url
    }

    /// Keep the reference on a scratch floor. Only the resulting commands
    /// cross back into the editor and go through the ordinary preview checks.
    pub(super) fn trace(&self, width: f64, orthogonal: bool) -> Result<Vec<Command>> {
        let mut scratch = Project::blank();
        let asset = scratch.asset(
            self.0.bytes.clone(),
            "Reference".into(),
            self.0.media,
            "Owner",
            "Private",
        )?;
        scratch.levels[0].blueprint = Some(Blueprint {
            asset,
            original: None,
            origin: Point::ZERO,
            width,
            opacity: 1.,
            pdf: None,
            correction: None,
        });
        let edits = exchange::trace_plan(
            &scratch,
            0,
            exchange::TraceOptions {
                openings: true,
                angles: !orthogonal,
                ..Default::default()
            },
        )?;
        if !(3..=512).contains(&edits.len()) {
            return Err(
                "No reliable outline. Read the dimensions and use draw_plan instead.".into(),
            );
        }
        Ok(edits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "desktop")]
    #[test]
    fn history_supports_legacy_images_and_enforces_the_set_limit() {
        let bytes = exchange::png(&image::RgbaImage::from_pixel(
            3,
            3,
            image::Rgba([1, 2, 3, 255]),
        ))
        .unwrap();
        let data = STANDARD.encode(bytes);
        let read = |field: &str, value: serde_json::Value| {
            let raw =
                serde_json::json!({field:value,"question":"","answer":"","outcome":""}).to_string();
            serde_json::from_str::<crate::chat::Exchange>(&raw).map(|turn| turn.images.len())
        };
        assert_eq!(read("image", serde_json::Value::Null).unwrap(), 0);
        assert_eq!(read("image", serde_json::json!(data)).unwrap(), 1);
        assert_eq!(
            read("images", serde_json::json!(vec![&data; MAX_IMAGES])).unwrap(),
            MAX_IMAGES
        );
        assert!(read("images", serde_json::json!(vec![&data; MAX_IMAGES + 1])).is_err());
    }
    #[test]
    fn jpeg_and_webp_inputs_and_bounded_photo_output() {
        let photo = image::RgbImage::from_pixel(120, 80, image::Rgb([83, 107, 117]));
        for format in [ImageFormat::Jpeg, ImageFormat::WebP] {
            let mut input = Cursor::new(Vec::new());
            photo.write_to(&mut input, format).unwrap();
            let picture = Attachment::decode(input.get_ref()).unwrap();
            assert_eq!(picture.dimensions(), (120, 80));
        }
        // High-entropy pixel data forces the photo path and an inline
        // image much larger than the historic tool-message budget.
        let mut seed = 42u32;
        let mut channel = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        };
        let pixels = image::RgbaImage::from_fn(1024, 1024, |_, _| {
            image::Rgba([channel(), channel(), channel(), 255])
        });
        let image = Attachment::prepare(DynamicImage::ImageRgba8(pixels)).unwrap();
        assert_eq!(image.0.media, "image/jpeg");
        assert!((512 * 1024..=6 * 1024 * 1024).contains(&image.0.bytes.len()));
        assert_eq!(
            exchange::image_dimensions(&image.0.bytes).unwrap(),
            (1024, 1024)
        );
    }

    #[test]
    fn raster_is_bounded_flattened_and_stripped() {
        let mut input = exchange::png(&image::RgbaImage::new(4096, 1024)).unwrap();
        input.extend_from_slice(b"private metadata");
        let photo = Attachment::decode(&input).unwrap();
        assert_eq!(photo.dimensions(), (2048, 512));
        let url = photo.data_url();
        let cleaned = STANDARD
            .decode(url.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        assert!(!cleaned.windows(7).any(|s| s == b"private"));
        assert_eq!(
            exchange::decode_image(&cleaned).unwrap()[(0, 0)].0,
            [255; 4]
        );
        for invalid in [b"".as_slice(), b"<svg></svg>", b"GIF89a", &input[..20]] {
            assert!(Attachment::decode(invalid).is_err());
        }
    }
}
