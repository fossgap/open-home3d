use super::*;

/// Wait for the menu to close, then capture the same frame and clipping
/// rectangle that the compositor presents. Only the plan reaches the chooser.
#[derive(Default)]
pub(super) enum Picture {
    #[default]
    Idle,
    Queued,
    Drawing(Rect),
    Reading(Instant),
    Ready(image::RgbaImage),
}

impl Picture {
    pub(super) fn busy(&self) -> bool {
        matches!(self, Self::Queued | Self::Drawing(_) | Self::Reading(_))
    }

    pub(super) fn save(&self, path: &Path, overwrite: bool) -> Result<()> {
        let Self::Ready(image) = self else {
            return Err(tr("Could not capture the floor plan. Try again.").into());
        };
        storage::write_output(path, &exchange::png(image)?, overwrite)
    }
}

fn pixels(rect: Rect, scale: f32) -> [u32; 4] {
    // Match the rounded scissor edges, including at fractional interface sizes.
    [rect.left(), rect.top(), rect.right(), rect.bottom()].map(|v| (v * scale).round() as u32)
}

impl Editor {
    pub(in crate::editor) fn plan_picture(&mut self, ctx: &egui::Context) {
        if self.layout == Layout::Model {
            self.layout = Layout::Plan;
        }
        self.files.picture = Picture::Queued;
        ctx.request_repaint();
    }

    pub(in crate::editor) fn begin_picture_frame(&mut self) {
        match self.files.picture {
            Picture::Queued | Picture::Drawing(_) => {
                self.files.picture = Picture::Drawing(Rect::NOTHING);
            }
            Picture::Reading(start) if start.elapsed() > Duration::from_secs(10) => {
                self.files.picture = Picture::Idle;
                self.fail("Could not capture the floor plan. Try again.");
            }
            _ => {}
        }
    }

    pub(in crate::editor) fn picture_area(&mut self, area: Rect) {
        if let Picture::Drawing(r) = &mut self.files.picture {
            *r = area;
        }
    }

    pub(in crate::editor) fn taking_picture(&self) -> bool {
        self.files.picture.busy()
    }

    pub(crate) fn take_picture_request(&mut self) -> Option<(Instant, [u32; 4])> {
        let Picture::Drawing(rect) = self.files.picture else {
            return None;
        };
        let start = Instant::now();
        self.files.picture = Picture::Reading(start);
        Some((start, pixels(rect, self.scale)))
    }

    pub(crate) fn picture_captured(&mut self, start: Instant, image: Option<image::RgbaImage>) {
        if !matches!(self.files.picture, Picture::Reading(t) if t == start) {
            return;
        }
        if let Some(image) = image {
            self.files.picture = Picture::Ready(image);
            self.file(FileOp::PlanPicture);
        } else {
            self.files.picture = Picture::Idle;
            self.fail("Could not capture the floor plan. Try again.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_uses_physical_clip_edges_and_never_overwrites_without_confirmation() {
        let rect = Rect::from_min_max(pos2(389., 147.), pos2(902., 865.));
        assert_eq!(pixels(rect, 1.25), [486, 184, 1128, 1081]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("view.png");
        let image = image::RgbaImage::from_pixel(19, 13, image::Rgba([1, 2, 3, 255]));
        let picture = Picture::Ready(image.clone());
        fs::write(&path, b"old").unwrap();
        assert!(picture.save(&path, false).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old");
        picture.save(&path, true).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8(), image);
    }
}
