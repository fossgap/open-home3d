//! Optical response and texture placement survive import, edits and export.
use super::Surface;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Perceptual roughness and metallic fraction in 8-bit normalised units.
/// Integer keys allow triangles with like finishes to share one draw call.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Optics {
    pub roughness: u8,
    pub metallic: u8,
}

impl Optics {
    pub fn new(roughness: f32, metallic: f32) -> Self {
        let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        Self {
            roughness: byte(roughness),
            metallic: byte(metallic),
        }
    }
    pub fn roughness(self) -> f32 {
        self.roughness as f32 / 255.
    }
    pub fn metallic(self) -> f32 {
        self.metallic as f32 / 255.
    }
    /// Match the width of a Phong highlight using a GGX roughness parameter.
    pub(crate) fn phong(exponent: f32) -> Self {
        Self::new((2. / (2. + exponent.clamp(0., 10_000.))).sqrt().sqrt(), 0.)
    }
    pub(crate) fn polish(shininess: f32) -> Self {
        Self::new(0.86 - 0.74 * shininess.clamp(0., 1.).sqrt(), 0.)
    }
}

/// Angle in degrees, offsets in fractions of a repeat, and the scale of
/// authored UVs. Physical repeats already include that scale.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct TextureMapping {
    pub angle: f32,
    pub offset: [f32; 2],
    pub scale: f32,
}
impl Default for TextureMapping {
    fn default() -> Self {
        Self {
            angle: 0.,
            offset: [0.; 2],
            scale: 1.,
        }
    }
}
impl TextureMapping {
    pub fn valid(self) -> bool {
        self.angle.abs() <= 36000.
            && self.offset.iter().all(|v| v.abs() <= 1000.)
            && (0.001..=1000.).contains(&self.scale)
    }
    fn rotated(self, uv: Vec2) -> Vec2 {
        Vec2::from_angle(-self.angle.to_radians()).rotate(uv)
    }
    /// Explicit OBJ coordinates use an upward V axis. Conversion to our image
    /// coordinates has already flipped V, so rotate about the bottom left.
    pub(crate) fn authored(self, uv: Vec2) -> Vec2 {
        self.rotated((uv - Vec2::Y) / self.scale - Vec2::from(self.offset)) + Vec2::Y
    }
}

impl Surface {
    pub fn roughness(&self) -> f32 {
        self.optics
            .map_or_else(|| self.finish.roughness(), Optics::roughness)
    }
    pub fn metallic(&self) -> f32 {
        self.optics
            .map_or_else(|| self.finish.metallic(), Optics::metallic)
    }
    pub fn reflection(&self) -> f32 {
        let Some(o) = self.optics else {
            return self.finish.reflection();
        };
        let smooth = 1. - o.roughness();
        0.27 * smooth * smooth + o.metallic() * (0.2 + 0.38 * smooth)
    }
    pub fn optics(&self) -> Optics {
        self.optics
            .unwrap_or_else(|| Optics::new(self.finish.roughness(), self.finish.metallic()))
    }
    /// Rotate physical space before dividing by the two repeat lengths.
    /// This keeps the aspect ratio of rectangular tile and plank images.
    pub fn texture_coords(&self, uv: Vec2) -> Vec2 {
        let repeat = self
            .repeat
            .map_or(Vec2::ONE, |size| Vec2::from(size) * 0.001);
        let local = self
            .mapping
            .map_or(uv, |m| m.rotated(uv - Vec2::from(m.offset) * repeat));
        local / repeat
    }
}
