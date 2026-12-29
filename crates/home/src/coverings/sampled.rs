//! Bake actual sampled colour into the diffuse map. A white multiplier keeps
//! the material from being tinted twice. Plans use the measured RGB instead.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::imageops::{FilterType, resize};
use image::{DynamicImage, codecs::jpeg::JpegEncoder};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SampleRef {
    pub rgb: Paint,
    /// Absent for a crop of a private photo. Never a local filename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// A flat view containing multiple courses, normalized to one board
    /// length by eight rows. Other samples describe one continuous piece.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub courses: bool,
}

impl SampleRef {
    pub(super) fn valid(&self) -> bool {
        self.source
            .as_deref()
            .is_none_or(|s| estimate::Source::parse_url(s).is_ok_and(|url| url.scheme() == "https"))
            && self
                .page
                .is_none_or(|n| self.source.is_some() && (1..=1000).contains(&n))
            && self.label.as_deref().is_none_or(|s| {
                !s.trim().is_empty()
                    && s.chars().count() <= 100
                    && !s.chars().any(|c| {
                        c.is_control()
                            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                    })
            })
    }
}

/// A surface can span a room. Preserve the source grain at up to 512²
/// without making the offline command larger than a furniture swatch.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum SurfacePatch {
    Patch(Swatch),
    Detail { jpeg: String },
}

impl std::fmt::Debug for SurfacePatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SurfacePatch")
    }
}

impl SurfacePatch {
    pub fn mean(image: &RgbaImage) -> Paint {
        let count = (u64::from(image.width()) * u64::from(image.height())).max(1);
        let mut total = [0u64; 3];
        for pixel in image.pixels() {
            for (sum, byte) in total.iter_mut().zip(pixel.0) {
                *sum += u64::from(byte);
            }
        }
        total.map(|n| ((n + count / 2) / count) as u8)
    }

    /// Preserve the source crop's mean when resizing, aligning boards or
    /// compressing a detailed sample for replay.
    pub fn match_mean(image: &mut RgbaImage, target: Paint) {
        if image.is_empty() {
            return;
        }
        let actual = Self::mean(image);
        for p in image.pixels_mut() {
            for i in 0..3 {
                p[i] = (i16::from(p[i]) + i16::from(target[i]) - i16::from(actual[i])).clamp(0, 255)
                    as u8;
            }
        }
    }

    pub fn detailed(image: &RgbaImage) -> Result<Option<Self>> {
        if !matches!(image.dimensions(), (256, 256) | (512, 512)) {
            return Err("Supply a square material crop at 256 or 512 pixels.".into());
        }
        let rgb = DynamicImage::ImageRgba8(image.clone()).into_rgb8();
        for quality in [92, 85, 76, 62, 48] {
            let mut bytes = vec![];
            JpegEncoder::new_with_quality(&mut bytes, quality)
                .encode_image(&rgb)
                .map_err(storage::err)?;
            if bytes.len() <= 48 * 1024 {
                return Ok(Some(Self::Detail {
                    jpeg: STANDARD.encode(bytes),
                }));
            }
        }
        Ok(None)
    }

    pub(super) fn image(&self, target: Paint) -> Result<RgbaImage> {
        let jpeg = match self {
            Self::Patch(patch) => return patch.image(),
            Self::Detail { jpeg } => jpeg,
        };
        let bad = "Supply a bounded material crop matching the sample colour.";
        if jpeg.len() > 65536 {
            return Err(bad.into());
        }
        let data = STANDARD.decode(jpeg).map_err(|_| bad)?;
        if !data.starts_with(&[255, 216, 255])
            || !matches!(
                exchange::image_dimensions(&data),
                Ok((256, 256) | (512, 512))
            )
        {
            return Err(bad.into());
        }
        // Only decoded RGB texels make it into the saved home's fresh PNG.
        let mut pixels = exchange::decode_image(&data)?;
        if Self::mean(&pixels)
            .iter()
            .zip(target)
            .any(|(x, y)| x.abs_diff(y) > 3)
        {
            return Err(bad.into());
        }
        Self::match_mean(&mut pixels, target);
        Ok(pixels)
    }
}

impl ProductRef {
    pub(crate) fn check_swatch(&self, color: Paint, swatch: Option<Paint>) -> Result<()> {
        match (&self.sample, swatch) {
            (None, None) => Ok(()),
            (Some(proof), Some(s)) if proof.rgb == color && s == color => Ok(()),
            _ => Err("The material sample, measured colour and reference must match.".into()),
        }
    }
}

impl Surface {
    pub fn sample(&self) -> Option<&SampleRef> {
        self.product.as_deref()?.sample.as_ref()
    }

    /// Approximate diffuse colour for drawings and non-textured thumbnails.
    pub fn representative_color(&self) -> Paint {
        let Some(sample) = self.sample() else {
            return self.color;
        };
        std::array::from_fn(|i| {
            ((u32::from(sample.rgb[i]) * u32::from(self.color[i]) + 127) / 255) as u8
        })
    }
}

fn shade(mut pixel: Rgba<u8>, factor: f32) -> Rgba<u8> {
    for v in &mut pixel.0[..3] {
        *v = (*v as f32 * factor).round() as u8;
    }
    pixel
}

fn boards(patch: &RgbaImage, courses: bool) -> RgbaImage {
    let height = TEXELS / COURSES;
    // Resize each strip independently to keep adjacent boards from bleeding
    // into each other. Align the end joint with the drawing and height map.
    let mut image = RgbaImage::new(TEXELS, TEXELS);
    for row in 0..COURSES {
        let band = if courses {
            let h = patch.height() / COURSES;
            image::imageops::crop_imm(patch, 0, row * h, patch.width(), h).to_image()
        } else {
            patch.clone()
        };
        let strip = resize(&band, TEXELS, height, FilterType::CatmullRom);
        let offset = Surface::plank_offset(row);
        for y in 0..height {
            for x in 0..TEXELS {
                let u = (x + offset) % TEXELS;
                let tx = if !courses && row % 2 == 1 {
                    TEXELS - 1 - u
                } else {
                    u
                };
                let ty = if !courses && row % 4 >= 2 {
                    height - 1 - y
                } else {
                    y
                };
                let rgb = *strip.get_pixel(tx, ty);
                let pixel = if u == 0 || y == 0 {
                    shade(rgb, 0.74)
                } else if u == 1 || y == 1 {
                    shade(rgb, 1.09)
                } else {
                    rgb
                };
                image.put_pixel(x, row * height + y, pixel);
            }
        }
    }
    image
}

fn tiles(patch: &RgbaImage, [cols, rows]: [u32; 2], finish: Finish) -> RgbaImage {
    let (w, h) = (TEXELS / cols, TEXELS / rows);
    let tile = resize(patch, w, h, FilterType::CatmullRom);
    let staggered = matches!(finish, Finish::Subway | Finish::Brick | Finish::Slate);
    RgbaImage::from_fn(TEXELS, TEXELS, |x, y| {
        let row = y * rows / TEXELS;
        let offset = if staggered && row % 2 == 1 { w / 2 } else { 0 };
        let u = (x + offset) % w;
        let v = (y * rows % TEXELS) / rows;
        let pixel = *tile.get_pixel(u, v.min(h - 1));
        if u < 2 || v < 2 {
            shade(pixel, 0.81)
        } else {
            pixel
        }
    })
}

// A relief estimate follows the sampled motif, not a second unrelated
// decorative pattern. Photos cannot supply a measured height profile.
fn embossed(image: &RgbaImage) -> RgbaImage {
    let value = |x: u32, y: u32| {
        let [r, g, b, _] = image.get_pixel(x % TEXELS, y % TEXELS).0;
        (r as f32 + 2. * g as f32 + b as f32) * 0.003
    };
    RgbaImage::from_fn(TEXELS, TEXELS, |x, y| {
        let dx = value(x + 2, y) - value(x + TEXELS - 2, y);
        let dy = value(x, y + 2) - value(x, y + TEXELS - 2);
        let n = glam::vec3(-dx, dy, 1.).normalize();
        let [r, g, b] = n.to_array().map(|v| ((v + 1.) * 127.5).round() as u8);
        Rgba([r, g, b, 255])
    })
}

pub(super) fn apply(p: &mut Project, s: &mut Surface, patch: RgbaImage, decor: bool) -> Result<()> {
    let sample = s.sample().ok_or("Missing sample details.")?;
    let image = if s.is_plank_floor() {
        boards(&patch, sample.courses)
    } else if let Some(size) = s.finish.tiles() {
        tiles(&patch, size, s.finish)
    } else {
        patch
    };
    let credit = sample.source.as_deref().unwrap_or("Owner");
    let store = |p: &mut Project, data: &RgbaImage, name: &str| {
        p.asset(
            exchange::png(data)?,
            name.into(),
            "image/png",
            credit,
            "Private",
        )
    };
    let normal = if decor {
        Some(store(p, &embossed(&image), "Sample relief.png")?)
    } else if s.is_plank_floor() {
        scene::normal_map(s)
            .map(|map| {
                p.asset(
                    exchange::png(map)?,
                    "Piece joints.png".into(),
                    "image/png",
                    "Open Home 3D",
                    "CC0",
                )
            })
            .transpose()?
    } else {
        None
    };
    // These are registered maps, not a user replacement of the colour map.
    s.texture = Some(store(p, &image, "Material sample.png")?);
    s.color = [255; 3];
    if normal.is_some() {
        s.set_map(MapChannel::Normal, normal);
    }
    Ok(())
}
