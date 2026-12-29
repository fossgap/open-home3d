use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{Rgba, RgbaImage};

const SIDE: u32 = 128;
const BYTES: usize = (SIDE * SIDE * 3) as usize;

/// Relative to the upright raster sent to the model. The first form is a
/// rectangle, the second is a perspective-corrected material patch.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum Sample {
    Rectangle([f64; 4]),
    Corners([Point; 4]),
}

/// Fixed-size RGB texels only. No path, encoded image, EXIF or source photo
/// can be smuggled into a command via a data URL or a file reference.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Swatch(String);
impl std::fmt::Debug for Swatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Swatch(128×128)")
    }
}
impl Sample {
    pub fn extract(self, image: &RgbaImage) -> Result<Swatch> {
        let corners = match self {
            Self::Rectangle([x, y, r, b]) if x < r && y < b => {
                [pt(x, y), pt(r, y), pt(r, b), pt(x, b)]
            }
            Self::Rectangle(_) => {
                return Err(
                    "Use [left,top,right,bottom] in [0,1] with positive width and height.".into(),
                );
            }
            Self::Corners(c) => c,
        };
        let patch = exchange::rectify_patch(image, corners, SIDE, SIDE)?;
        Swatch::from_rgb_patch(&patch)
    }
}
impl Swatch {
    /// Construct a fixed-size sample without importing an encoded image.
    pub fn from_rgb_patch(patch: &RgbaImage) -> Result<Self> {
        if patch.dimensions() != (SIDE, SIDE) {
            return Err("Expected a 128 × 128 RGB material sample.".into());
        }
        let mut bytes = Vec::with_capacity(BYTES);
        for p in patch.pixels() {
            bytes.extend_from_slice(&p.0[..3]);
        }
        Ok(Swatch(STANDARD.encode(bytes)))
    }
    fn bytes(&self) -> Result<Vec<u8>> {
        const ERR: &str = "Expected a 128 × 128 RGB material sample.";
        if self.0.len() != BYTES * 4 / 3 {
            return Err(ERR.into());
        }
        let bytes = STANDARD.decode(&self.0).map_err(|_| ERR)?;
        if bytes.len() != BYTES {
            return Err(ERR.into());
        }
        Ok(bytes)
    }
    pub(super) fn check(&self) -> Result<()> {
        self.bytes().map(drop)
    }
    pub fn average(&self) -> Result<Paint> {
        let bytes = self.bytes()?;
        let mut sum = [0_u32; 3];
        for rgb in bytes.chunks_exact(3) {
            for i in 0..3 {
                sum[i] += rgb[i] as u32;
            }
        }
        Ok(sum.map(|v| ((v + SIDE * SIDE / 2) / (SIDE * SIDE)) as u8))
    }
    pub fn image(&self) -> Result<RgbaImage> {
        let bytes = self.bytes()?;
        Ok(RgbaImage::from_fn(SIDE, SIDE, |x, y| {
            let i = ((y * SIDE + x) * 3) as usize;
            Rgba([bytes[i], bytes[i + 1], bytes[i + 2], 255])
        }))
    }
}

/// Continuous oak on a drawer front and its matching cabinet panels.
/// Whole cycles across the atlas tile avoid seams at the UV wrap. Grain
/// direction remains under the component's vertical_grain control.
fn veneer() -> RgbaImage {
    let frequency = std::f32::consts::TAU / SIDE as f32;
    RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let (u, v) = (x as f32 * frequency, y as f32 * frequency);
        let flow = v
            + 0.052 * (u + 2. * v).sin()
            + 0.021 * (3. * u - v).cos()
            + 0.011 * (5. * u + 3. * v).sin();
        let ring = (flow * 11. + 1.8 * (3. * flow + u).cos()).cos();
        let fibre = (47. * flow + 1.6 * (9. * flow).sin() + u).sin();
        let pores = (33. * v + (2. * u + v).sin() * 3.).cos().max(0.).powi(8);
        let value =
            (232. + 8. * ring + 7. * fibre + 5. * (4. * flow).cos() - 18. * pores).round() as u8;
        Rgba([value, value, value, 255])
    })
}

impl Material {
    pub fn paint(&self) -> Paint {
        use Finish::*;
        if self.swatch.is_some() {
            return [255; 3];
        }
        self.color.unwrap_or(match self.finish {
            Oak | Bamboo | Parquet | Herringbone => OAK,
            Walnut => [126, 79, 51],
            Brass => [207, 160, 79],
            Copper => [188, 111, 75],
            Steel | Metal => [150, 156, 163],
            Leather => [133, 81, 51],
            _ => [218, 215, 207],
        })
    }

    pub(super) fn surface(&self, scratch: &mut Project, on_drawers: bool) -> Result<Surface> {
        let mut surface = Surface::new(self.paint(), Finish::Matte);
        surface.optics = Some(Optics::new(
            self.roughness.unwrap_or(self.finish.roughness()),
            self.metallic.unwrap_or(self.finish.metallic()),
        ));
        let texture = if let Some(tile) = &self.swatch {
            Some(tile.image()?)
        } else if on_drawers && self.finish == Finish::Oak {
            Some(veneer())
        } else {
            // Keep texture density comparable across materials in the
            // packed atlas, including procedural patterns without a photo.
            scene::pattern(self.finish).map(|p| image::imageops::thumbnail(&p, SIDE, SIDE))
        };
        if let Some(texture) = texture {
            surface.texture = Some(scratch.asset(
                exchange::png(&texture)?,
                format!("{}.png", self.name),
                "image/png",
                "Owner",
                "Private",
            )?);
        }
        Ok(surface)
    }
}
