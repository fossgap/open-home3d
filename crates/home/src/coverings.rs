//! A specified product stays attached to the surface it describes. The
//! pattern, drawings and material quantities share one physical module.
use crate::{furniture::Swatch, *};
mod sampled;
use image::{Rgba, RgbaImage};
pub use sampled::{SampleRef, SurfacePatch};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub(crate) const TEXELS: u32 = 512;
pub(crate) const COURSES: u32 = 8;
const STAGGER: u32 = 197;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductRef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Specification only. Model elevations are already above finished floor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub provisional: bool,
    /// The public image or private attachment used to match the appearance.
    /// No source is ever opened when loading, rendering or editing a home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<SampleRef>,
}

impl ProductRef {
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.chars().count() <= 160
            && !self.name.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
            && self
                .thickness_mm
                .is_none_or(|v| (0.01..=1000.).contains(&v))
            && self.sample.as_ref().is_none_or(SampleRef::valid)
            && self.source.as_deref().is_none_or(|s| {
                estimate::Source::parse_url(s).is_ok_and(|url| url.scheme() == "https")
            })
    }
}

/// A preview can be replayed offline. Only the bounded RGB crop travels
/// with the commands. The project embeds the resulting texture once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Covering {
    pub product: ProductRef,
    pub color: Paint,
    pub finish: Finish,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swatch: Option<SurfacePatch>,
    /// Single piece in millimetres. For planks either catalogue order works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_mm: Option<[f64; 2]>,
    #[serde(default)]
    pub angle: f32,
    #[serde(default)]
    pub decor: bool,
}

impl Covering {
    pub(crate) fn surface(&self, p: &mut Project) -> Result<Surface> {
        if !self.product.valid() || self.angle.abs() > 360. || !self.angle.is_finite() {
            return Err("Supply a short product name, valid specifications and an angle between -360° and 360°.".into());
        }
        let mut s = Surface::new(self.color, self.finish);
        s.product = Some(Box::new(self.product.clone()));
        if let Some(size) = self.size_mm {
            s.set_piece_size(size)?;
        }
        if self.angle != 0. {
            s.mapping = Some(TextureMapping {
                angle: self.angle,
                ..Default::default()
            });
        }
        if self.decor && self.finish != Finish::Tile {
            return Err("Use tile for a decorative ceramic relief.".into());
        }
        let crop = self
            .swatch
            .as_ref()
            .map(|s| s.image(self.color))
            .transpose()?;
        self.product
            .check_swatch(self.color, crop.as_ref().map(SurfacePatch::mean))?;
        if let Some(patch) = crop {
            sampled::apply(p, &mut s, patch, self.decor)?;
        } else if self.decor {
            let (colour, normal) = relief()?;
            for (channel, bytes, label) in [
                (MapChannel::Colour, colour, "Relief tile"),
                (MapChannel::Normal, normal, "Relief tile normal"),
            ] {
                let key = p.asset(
                    bytes.clone(),
                    format!("{label}.png"),
                    "image/png",
                    "Open Home 3D",
                    "CC0",
                )?;
                s.set_map(channel, Some(key));
            }
        }
        Ok(s)
    }
}

impl Surface {
    pub fn is_plank_floor(&self) -> bool {
        self.planks && self.finish == Finish::Oak && self.repeat.is_some()
    }

    /// The oak image contains one board length and eight staggered courses.
    /// Keep a generic wood texture out of the measured floor takeoff.
    pub fn piece_size(&self) -> Option<[f64; 2]> {
        let [cols, rows] = if self.is_plank_floor() {
            [1, COURSES]
        } else {
            self.finish.tiles()?
        };
        let [u, v] = self.repeat.unwrap_or([1000.; 2]);
        Some([u as f64 / cols as f64, v as f64 / rows as f64])
    }

    pub fn set_piece_size(&mut self, mut size: [f64; 2]) -> Result<()> {
        let planks =
            self.finish == Finish::Oak && (self.texture.is_none() || self.is_plank_floor());
        let [cols, rows] = if planks {
            if size[0] < size[1] {
                size.swap(0, 1);
            }
            [1, COURSES]
        } else {
            self.finish
                .tiles()
                .ok_or("Use a tiled finish or oak for measured planks.")?
        };
        let repeat = [size[0] * cols as f64, size[1] * rows as f64];
        if !repeat.iter().all(|n| (1.0..=100_000.).contains(n)) {
            return Err("Use positive tile or plank dimensions in millimetres.".into());
        }
        self.repeat = Some(repeat.map(|s| s as f32));
        self.planks = planks;
        Ok(())
    }

    /// Fraction of a board between the global origin and the next end joint.
    /// This is the same stagger as the oak colour and relief textures.
    pub(crate) fn plank_shift(row: i64) -> f64 {
        let course = row.rem_euclid(COURSES as i64) as u32;
        ((TEXELS - Self::plank_offset(course)) % TEXELS) as f64 / f64::from(TEXELS)
    }

    pub(crate) fn plank_offset(course: u32) -> u32 {
        course % COURSES * STAGGER % TEXELS
    }
}

// Generic low-relief stone décor. An outer tile has the same boundaries as
// the plain version. Inside, staggered blocks carry surface normals and tone.
// Bake standard maps so older viewers, exports and offline renders agree.
fn relief() -> Result<&'static (Vec<u8>, Vec<u8>)> {
    static MAPS: OnceLock<Result<(Vec<u8>, Vec<u8>)>> = OnceLock::new();
    MAPS.get_or_init(|| {
        let height = |x: i32, y: i32| {
            let (u, v) = (x.rem_euclid(256), y.rem_euclid(256));
            let row = v / 64;
            let col = (u + (row * 37) % 85) / 85;
            let a = (u + (row * 37) % 85) % 85;
            let b = v % 64;
            let edge = u.min(255 - u).min(v).min(255 - v);
            let d = edge.min(a).min(84 - a).min(b).min(63 - b);
            let high = 0.9 + ((row * 7 + col * 13) % 5) as f32 * 0.42;
            (d as f32 / 3.).min(1.) * high
        };
        let mut normals = RgbaImage::new(512, 512);
        let colour = RgbaImage::from_fn(512, 512, |x, y| {
            let (a, b) = (x as i32, y as i32);
            let dzdx = (height(a + 1, b) - height(a - 1, b)) * 0.5;
            let dzdy = (height(a, b + 1) - height(a, b - 1)) * 0.5;
            let n = glam::vec3(-dzdx, dzdy, 1.).normalize();
            let [r, g, blue] = n.to_array().map(|v| ((v + 1.) * 127.5).round() as u8);
            normals.put_pixel(x, y, Rgba([r, g, blue, 255]));
            let grain = ((a * 3 + b * 17) as f32 * 0.053).sin() * 2.
                + (a as f32 * 0.09 + b as f32 * 0.11).sin() * 3.;
            let l = if x % 256 < 3 || y % 256 < 3 {
                173
            } else {
                (194. + height(a, b) * 19. + grain + dzdy * 12.) as u8
            };
            Rgba([l, l, l, 255])
        });
        Ok((exchange::png(&colour)?, exchange::png(&normals)?))
    })
    .as_ref()
    .map_err(Clone::clone)
}
