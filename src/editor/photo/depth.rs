use super::*;
mod canvas;
mod pair;

pub(super) struct Controls {
    pub(super) open: bool,
    opposite: bool,
    show: bool,
    inset: f64,
    pub(super) tint: Option<TextureHandle>,
    pub(super) matches: Option<pair::Points>,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            open: false,
            opposite: false,
            show: true,
            inset: 120.,
            tint: None,
            matches: None,
        }
    }
}

impl Photo {
    pub(super) fn active_depth(&self) -> DepthLayer {
        self.item
            .depth_layer(self.view, self.depth.opposite)
            .cloned()
            .unwrap_or_else(|| DepthLayer::new(self.view, self.depth.opposite))
    }

    fn set_layer(&mut self, layer: DepthLayer) {
        if let Err(message) = self.item.set_depth_layer(layer) {
            self.error = message;
        } else {
            self.error.clear();
        }
    }
    fn depth_span(&self) -> f64 {
        match self.view {
            PhotoView::Front => self.item.depth,
            PhotoView::Side => self.item.width,
            PhotoView::Top => self.item.height,
        }
    }

    pub(super) fn depth_panel(
        &mut self,
        ui: &mut Ui,
        width: f32,
        height: f32,
    ) -> Option<PhotoInput> {
        if self.depth.matches.is_some() {
            self.match_points(ui, vec2(width, height));
            return None;
        }
        let mut choose = None;
        ui.horizontal_wrapped(|ui| {
            let side = &mut self.depth.opposite;
            let was = *side;
            ui.selectable_value(side, false, tr("This face"));
            ui.selectable_value(side, true, tr("Opposite face"))
                .on_hover_text(tr("Carve from the other side using the same view."));
            if *side != was {
                self.depth.tint = None;
                self.stroke = false;
            }
            ui.separator();
            if ui
                .button(tr("Depth map…"))
                .on_hover_text(tr(
                    "Use a greyscale image aligned to this photo. White is nearest.",
                ))
                .clicked()
            {
                choose = Some(PhotoInput::Depth)
            }
            if !self.depth.opposite
                && ui
                    .button(tr("Stereo photo…"))
                    .on_hover_text(tr(
                        "Move the camera to the right without turning or zooming.",
                    ))
                    .clicked()
            {
                choose = Some(PhotoInput::Stereo)
            }
            let mut layer = self.active_depth();
            let mut change = false;
            if let Some(source) = &mut layer.source {
                match source {
                    DepthSource::Map { invert, .. } => {
                        change = ui.checkbox(invert, tr("Invert map")).changed();
                    }
                    DepthSource::Stereo {
                        image,
                        near,
                        far,
                        vertical,
                    } => {
                        if ui.button(tr("Match points")).clicked() {
                            self.begin_matching(ui, image);
                        }
                        if *near > 0 && ui.button(tr("Automatic")).clicked() {
                            (*near, *far, *vertical) = (0, 0, 0);
                            change = true;
                        }
                    }
                }
                if ui.button(tr("Remove source")).clicked() {
                    layer.source = None;
                    change = true;
                }
            }
            if change {
                self.set_layer(layer)
            }
        });
        let (source, hint) = match self
            .item
            .depth_layer(self.view, self.depth.opposite)
            .and_then(|d| d.source.as_ref())
        {
            Some(DepthSource::Stereo { near: 0, .. }) => (
                "Stereo · automatic",
                "Blue shows recesses. Match near and far details if the inferred depth looks wrong.",
            ),
            Some(DepthSource::Stereo { .. }) => (
                "Stereo · measured",
                "Blue shows recesses. Brush over the photo to correct the depth.",
            ),
            Some(DepthSource::Map { .. }) => (
                "Depth map",
                "Blue shows recesses. Brush over the photo to correct the depth.",
            ),
            None => (
                "Depth brush",
                "Paint a measured recess. Set the inset to zero to bring a surface forward.",
            ),
        };
        ui.label(sub(hint));
        ui.horizontal_top(|ui| {
            self.paint_depth(ui, vec2(width - 235., height));
            ui.vertical(|ui| {
                ui.set_width(220.);
                self.turntable(ui);
                ui.label(sub("Drag the preview to rotate."));
                ui.separator();
                ui.label(title(source));
                let span = self.depth_span();
                self.depth.inset = self.depth.inset.clamp(0., span);
                super::super::panels::value(
                    ui,
                    "Inset",
                    &mut self.depth.inset,
                    0.0..=span,
                    self.working.imperial,
                );
                ui.add(
                    egui::Slider::new(&mut self.radius, 50..=2000)
                        .show_value(false)
                        .text(tr("Size")),
                );
                ui.checkbox(&mut self.depth.show, tr("Show depth"));
                let mut layer = self.active_depth();
                ui.horizontal_wrapped(|ui| {
                    let enabled = !layer.strokes.is_empty();
                    if ui
                        .add_enabled(enabled, egui::Button::new(tr("Undo stroke")))
                        .clicked()
                    {
                        layer.strokes.pop();
                        self.set_layer(layer.clone());
                    }
                    if ui
                        .add_enabled(enabled, egui::Button::new(tr("Clear brush")))
                        .clicked()
                    {
                        layer.strokes.clear();
                        self.set_layer(layer);
                    }
                });
                let mut smooth = self.item.smooth_photo();
                if ui
                    .checkbox(&mut smooth, tr("Smooth curves"))
                    .on_hover_text(tr(
                        "Round stepped edges. Leave off for cabinets and fine details.",
                    ))
                    .changed()
                    && let Err(e) = self.item.set_photo_smoothing(smooth)
                {
                    self.error = e;
                }
                if ui.button(tr("Back to outline")).clicked() {
                    self.depth.open = false;
                }
            });
        });
        choose
    }
}
