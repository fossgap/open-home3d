use super::*;

/// A correction brush can include or erase pixels after the colour key
/// or outline. Its radius is relative to the shorter edge of the source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retouch {
    pub keep: bool,
    pub radius: u16,
    pub points: Vec<[u16; 2]>,
}

/// Photograph edits use ten-thousandths of source width and height.
/// The original pixels and licence record stay intact in the archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PhotoMask {
    pub tolerance: u16,
    pub background: Option<[u16; 2]>,
    pub outline: Vec<[u16; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<Retouch>,
}
impl Default for PhotoMask {
    fn default() -> Self {
        Self {
            tolerance: 105,
            background: None,
            outline: vec![],
            corrections: vec![],
        }
    }
}
impl PhotoMask {
    pub fn valid(&self) -> bool {
        self.tolerance <= 765
            && self.corrections.len() <= 128
            && self
                .corrections
                .iter()
                .map(|s| s.points.len())
                .sum::<usize>()
                <= 4096
            && self.corrections.iter().all(|s| {
                (25..=2000).contains(&s.radius)
                    && !s.points.is_empty()
                    && s.points.iter().flatten().all(|v| *v <= 10000)
            })
            && self.outline.len() <= 256
            && self
                .outline
                .iter()
                .chain(&self.background)
                .flatten()
                .all(|v| *v <= 10000)
            && (self.outline.is_empty()
                || simple_polygon(
                    &self
                        .outline
                        .iter()
                        .map(|v| pt(v[0] as f64, v[1] as f64))
                        .collect::<Vec<_>>(),
                ))
    }
}

/// Along each photograph's horizontal and vertical axes, respectively,
/// measure width/height, depth/height or width/depth.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoView {
    Front,
    Side,
    Top,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoSource {
    pub image: String,
    pub mask: PhotoMask,
    /// Invert the depth axis on a left-side or back-facing overhead photo.
    #[serde(default)]
    pub reversed: bool,
}

/// Source references stay separate from the atlas used by renderers. The
/// editable front mask remains where existing single-view projects store it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoViews {
    pub front: String,
    pub side: Option<PhotoSource>,
    pub top: Option<PhotoSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depths: Vec<DepthLayer>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smooth: bool,
}
impl PhotoViews {
    pub(super) fn sources(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.front)
            .chain(self.side.iter().chain(&self.top).map(|p| &p.image))
            .chain(
                self.depths
                    .iter()
                    .filter_map(|d| d.source.as_ref().map(DepthSource::image)),
            )
    }
    pub(super) fn valid(&self) -> bool {
        (self.side.is_some() || self.top.is_some() || !self.depths.is_empty() || self.smooth)
            && self.side.iter().chain(&self.top).all(|p| p.mask.valid())
            && self.depths.len() <= 6
            && self.depths.iter().enumerate().all(|(i, d)| {
                (d.view == PhotoView::Front || self.source(d.view).is_some())
                    && d.valid()
                    && !self.depths[..i]
                        .iter()
                        .any(|prior| prior.view == d.view && prior.opposite == d.opposite)
            })
    }
    pub fn source(&self, view: PhotoView) -> Option<&PhotoSource> {
        match view {
            PhotoView::Front => None,
            PhotoView::Side => self.side.as_ref(),
            PhotoView::Top => self.top.as_ref(),
        }
    }
    pub fn source_mut(&mut self, view: PhotoView) -> Option<&mut PhotoSource> {
        match view {
            PhotoView::Front => None,
            PhotoView::Side => self.side.as_mut(),
            PhotoView::Top => self.top.as_mut(),
        }
    }
}

impl Item {
    pub fn photo_key(&self, view: PhotoView) -> Option<&str> {
        if view == PhotoView::Front {
            return self
                .photo_views
                .as_ref()
                .map(|v| v.front.as_str())
                .or(self.surface.texture.as_deref());
        }
        Some(&self.photo_views.as_ref()?.source(view)?.image)
    }
    pub fn mask(&self, view: PhotoView) -> Option<&PhotoMask> {
        if view == PhotoView::Front {
            return self.photo_mask.as_ref();
        }
        Some(&self.photo_views.as_ref()?.source(view)?.mask)
    }
    pub fn mask_mut(&mut self, view: PhotoView) -> Option<&mut PhotoMask> {
        if view == PhotoView::Front {
            return Some(self.photo_mask.get_or_insert_default());
        }
        Some(&mut self.photo_views.as_mut()?.source_mut(view)?.mask)
    }
    pub(super) fn ensure_views(&mut self) -> Result<&mut PhotoViews> {
        if !self.kind.starts_with("photo-") {
            return Err("Choose a side or top photo for this piece.".into());
        }
        let front = self
            .photo_key(PhotoView::Front)
            .ok_or("Missing front photo")?
            .to_owned();
        self.photo_mask.get_or_insert_default();
        Ok(self.photo_views.get_or_insert_with(|| {
            Box::new(PhotoViews {
                front,
                side: None,
                top: None,
                depths: vec![],
                smooth: false,
            })
        }))
    }
    pub(super) fn trim_views(&mut self) {
        if let Some(views) = &self.photo_views
            && views.side.is_none()
            && views.top.is_none()
            && views.depths.is_empty()
            && !views.smooth
        {
            self.surface.texture = Some(views.front.clone());
            self.photo_views = None;
        }
    }
    pub fn smooth_photo(&self) -> bool {
        self.photo_views.as_ref().is_some_and(|v| v.smooth)
    }
    pub fn set_photo_smoothing(&mut self, smooth: bool) -> Result<()> {
        self.ensure_views()?.smooth = smooth;
        self.trim_views();
        Ok(())
    }
    /// Work on a draft, then bake its texture once the masks are ready.
    pub fn set_photo_view(&mut self, view: PhotoView, image: Option<String>) -> Result<()> {
        if view == PhotoView::Front {
            return Err("Choose a side or top photo for this piece.".into());
        }
        let views = self.ensure_views()?;
        views.depths.retain(|d| d.view != view);
        let target = if view == PhotoView::Side {
            &mut views.side
        } else {
            &mut views.top
        };
        *target = image.map(|image| PhotoSource {
            image,
            mask: PhotoMask::default(),
            reversed: false,
        });
        self.trim_views();
        Ok(())
    }
}
