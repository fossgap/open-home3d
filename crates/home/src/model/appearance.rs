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
    pub(crate) fn reflect(roughness: f32, metallic: f32) -> f32 {
        let smooth = 1. - roughness;
        0.27 * smooth * smooth + metallic * (0.2 + 0.38 * smooth)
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

/// Normal and occlusion/roughness/metallic maps store linear data.
/// Emissive maps store sRGB colour. All channels use the colour UVs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapChannel {
    Colour,
    Normal,
    Orm,
    Emissive,
}
#[derive(Default, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SurfaceMaps {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orm: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emissive: Option<String>,
}

impl Surface {
    pub fn asset_keys(&self) -> impl Iterator<Item = &String> {
        self.texture.iter().chain(
            self.maps
                .iter()
                .flat_map(|m| m.normal.iter().chain(&m.orm).chain(&m.emissive)),
        )
    }

    pub fn map(&self, channel: MapChannel) -> Option<&str> {
        match channel {
            MapChannel::Colour => self.texture.as_deref(),
            MapChannel::Normal => self.maps.as_ref()?.normal.as_deref(),
            MapChannel::Orm => self.maps.as_ref()?.orm.as_deref(),
            MapChannel::Emissive => self.maps.as_ref()?.emissive.as_deref(),
        }
    }

    pub fn set_map(&mut self, channel: MapChannel, key: Option<String>) {
        let maps = self.maps.get_or_insert_with(Default::default);
        match channel {
            MapChannel::Colour => {
                if key.is_some() || self.texture.is_some() {
                    self.planks = false;
                    if let Some(product) = self.product.as_deref_mut()
                        && product.sample.take().is_some()
                    {
                        product.provisional = true;
                    }
                }
                self.texture = key;
            }
            MapChannel::Normal => maps.normal = key,
            MapChannel::Orm => maps.orm = key,
            MapChannel::Emissive => maps.emissive = key,
        }
        if maps.normal.is_none() && maps.orm.is_none() && maps.emissive.is_none() {
            self.maps = None
        }
    }

    pub fn has_pattern(&self) -> bool {
        self.texture.is_some() || self.maps.is_some() || self.finish.textured()
    }

    pub(crate) fn builtin_relief(&self) -> bool {
        self.finish.textured()
            && (self.texture.is_none() || self.finish.tiles().is_some() && self.sample().is_some())
    }

    pub fn has_relief(&self) -> bool {
        self.map(MapChannel::Normal).is_some() || self.builtin_relief()
    }

    pub fn roughness(&self) -> f32 {
        self.optics.map_or_else(
            || {
                if self.map(MapChannel::Orm).is_some() {
                    1.
                } else {
                    self.finish.roughness()
                }
            },
            Optics::roughness,
        )
    }
    pub fn metallic(&self) -> f32 {
        self.optics.map_or_else(
            || {
                if self.map(MapChannel::Orm).is_some() {
                    1.
                } else {
                    self.finish.metallic()
                }
            },
            Optics::metallic,
        )
    }
    pub fn reflection(&self) -> f32 {
        let Some(o) = self.optics else {
            return self.finish.reflection();
        };
        Optics::reflect(o.roughness(), o.metallic())
    }
    pub fn optics(&self) -> Optics {
        self.optics
            .unwrap_or_else(|| Optics::new(self.roughness(), self.metallic()))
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
