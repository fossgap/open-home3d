//! Editable distances measured into each face of a photographed object.
use super::*;

/// An aligned greyscale distance image, or a rectified stereo pair. The
/// left eye is always the colour photo. Stereo disparities are fractions
/// of the original frame in ten-thousandths, before masking or cropping.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DepthSource {
    Map {
        image: String,
        #[serde(default)]
        invert: bool,
    },
    Stereo {
        image: String,
        /// Both zero asks for automatic matching.
        #[serde(default)]
        near: u16,
        #[serde(default)]
        far: u16,
        #[serde(default)]
        vertical: i16,
    },
}
impl DepthSource {
    pub fn image(&self) -> &String {
        match self {
            Self::Map { image, .. } | Self::Stereo { image, .. } => image,
        }
    }
    pub fn valid(&self) -> bool {
        !self.image().is_empty()
            && match self {
                Self::Map { .. } => true,
                Self::Stereo {
                    near,
                    far,
                    vertical,
                    ..
                } => {
                    (*near == 0 && *far == 0 && *vertical == 0)
                        || (*far > 0
                            && *near <= 5000
                            && near.saturating_sub(*far) >= 20
                            && (-1000..=1000).contains(vertical))
                }
            }
    }
}

/// A brush correction replaces the inferred distance along a ray. Like
/// the other brush controls it uses the original image, including margins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepthStroke {
    pub inset: u16,
    pub radius: u16,
    pub points: Vec<[u16; 2]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepthLayer {
    pub view: PhotoView,
    /// Carve from the back in the same image coordinates. Paired photos
    /// face the viewer, so the opposite face takes marks or a map only.
    #[serde(default)]
    pub opposite: bool,
    pub source: Option<DepthSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strokes: Vec<DepthStroke>,
}
impl DepthLayer {
    pub fn new(view: PhotoView, opposite: bool) -> Self {
        Self {
            view,
            opposite,
            source: None,
            strokes: Vec::new(),
        }
    }
    pub fn valid(&self) -> bool {
        (self.source.is_some() || !self.strokes.is_empty())
            && self.source.as_ref().is_none_or(DepthSource::valid)
            && !(self.opposite && matches!(self.source, Some(DepthSource::Stereo { .. })))
            && self.strokes.len() <= 128
            && self.strokes.iter().map(|s| s.points.len()).sum::<usize>() <= 4096
            && self.strokes.iter().all(|s| {
                s.inset <= 10_000
                    && (25..=2000).contains(&s.radius)
                    && !s.points.is_empty()
                    && s.points.iter().flatten().all(|v| *v <= 10_000)
            })
    }
}

impl Item {
    pub fn depth_layer(&self, view: PhotoView, opposite: bool) -> Option<&DepthLayer> {
        self.photo_views
            .as_ref()?
            .depths
            .iter()
            .find(|d| d.view == view && d.opposite == opposite)
    }
    /// Replacing the final layer without a source or marks restores the
    /// previous silhouette, even for an original single-view project.
    pub fn set_depth_layer(&mut self, layer: DepthLayer) -> Result<()> {
        if self.photo_key(layer.view).is_none() {
            return Err("Add the matching colour photo first.".into());
        }
        let empty = layer.source.is_none() && layer.strokes.is_empty();
        if !empty && !layer.valid() {
            return Err("Check the depth settings and brush marks.".into());
        }
        let views = self.ensure_views()?;
        let location = views
            .depths
            .iter()
            .position(|d| d.view == layer.view && d.opposite == layer.opposite);
        match (location, empty) {
            (Some(i), false) => views.depths[i] = layer,
            (Some(i), true) => {
                views.depths.remove(i);
            }
            (None, false) => views.depths.push(layer),
            _ => {}
        }
        self.trim_views();
        Ok(())
    }
}
