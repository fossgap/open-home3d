use super::*;
impl Photo {
    fn sources(&mut self, ui: &mut Ui) -> Option<PhotoView> {
        let mut choose = None;
        ui.horizontal_wrapped(|ui| {
            for (v, label, missing) in [
                (PhotoView::Front, "Front", "Front"),
                (PhotoView::Side, "Side", "Add side photo…"),
                (PhotoView::Top, "Top", "Add top photo…"),
            ] {
                if self.item.photo_key(v).is_some() {
                    if ui.selectable_label(v == self.view, tr(label)).clicked() && v != self.view {
                        self.select(v)
                    }
                } else if ui.button(tr(missing)).clicked() {
                    choose = Some(v)
                }
            }
            if self.view != PhotoView::Front {
                ui.separator();
                if let Some(photo) = self
                    .item
                    .photo_views
                    .as_mut()
                    .and_then(|v| v.source_mut(self.view))
                {
                    ui.checkbox(&mut photo.reversed, tr("Reverse depth"))
                        .on_hover_text(tr(
                            "Use for a left-side view or a top view facing the other way.",
                        ));
                }
                if ui.button(tr("Replace…")).clicked() {
                    choose = Some(self.view)
                }
                if ui.button(tr("Remove view")).clicked() {
                    if let Err(e) = self.item.set_photo_view(self.view, None) {
                        self.error = e
                    } else {
                        self.select(PhotoView::Front)
                    }
                }
            }
            ui.separator();
            if ui
                .selectable_label(self.depth.open, tr("Shape depth"))
                .on_hover_text(tr(
                    "Add a stereo photo, load a depth map or brush in recesses.",
                ))
                .clicked()
            {
                self.depth.open = !self.depth.open;
                self.depth.matches = None;
                self.stroke = false;
            }
        });
        choose
    }
    fn toolbar(&mut self, ui: &mut Ui) {
        let mut scale = false;
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (Mode::Background, "Background"),
                (Mode::Outline, "Trace outline"),
                (Mode::Retouch, "Brush"),
                (Mode::Measure, "Measure"),
            ] {
                ui.selectable_value(&mut self.mode, mode, tr(label));
            }
            ui.separator();
            let mask = self.item.mask_mut(self.view).unwrap();
            match self.mode {
                Mode::Background => {
                    ui.add(egui::Slider::new(&mut mask.tolerance, 0..=765).text(tr("Tolerance")));
                    if ui.button(tr("Reset mask")).clicked() {
                        *mask = PhotoMask::default()
                    }
                }
                Mode::Outline => {
                    if ui.button(tr("Undo point")).clicked() {
                        mask.outline.pop();
                    }
                    if ui.button(tr("Clear")).clicked() {
                        mask.outline.clear()
                    }
                }
                Mode::Retouch => {
                    ui.selectable_value(&mut self.keep, false, tr("Erase"));
                    ui.selectable_value(&mut self.keep, true, tr("Keep"));
                    ui.add(
                        egui::Slider::new(&mut self.radius, 50..=1600)
                            .show_value(false)
                            .text(tr("Size")),
                    );
                    if ui
                        .add_enabled(
                            !mask.corrections.is_empty(),
                            egui::Button::new(tr("Undo stroke")),
                        )
                        .clicked()
                    {
                        mask.corrections.pop();
                    }
                }
                Mode::Measure => {
                    ui.add(
                        egui::DragValue::new(&mut self.length)
                            .speed(5.)
                            .range(1.0..=100000.)
                            .suffix(" mm"),
                    );
                    scale = ui
                        .add_enabled(
                            self.landmarks.len() == 2
                                && !self.strips.is_empty()
                                && self.job.is_none(),
                            egui::Button::new(tr("Set scale")),
                        )
                        .clicked();
                }
            }
        });
        if scale {
            self.calibrate()
        }
        ui.label(sub(match self.mode{
            Mode::Background=>"Click the background to sample its colour. The blue tint marks the shape that will be kept.",
            Mode::Outline=>"Pick points along the outside edge. The outline closes automatically and replaces the automatic mask.",
            Mode::Retouch=>"Paint over the photo to remove the background or restore missing details.",
            Mode::Measure=>"Pick two points on this face. Enter their real distance and set the scale."
        }));
    }
    pub(super) fn contents(&mut self, ui: &mut Ui) -> Option<PhotoInput> {
        let bounds = ui.ctx().content_rect().size();
        let width = (bounds.x - 85.).clamp(465., 835.);
        let height = (bounds.y - 314.).clamp(336., 450.);
        ui.set_width(width);
        let choose = self.sources(ui).map(PhotoInput::Colour);
        ui.separator();
        if self.depth.open {
            return self.depth_panel(ui, width, height).or(choose);
        }
        self.toolbar(ui);
        ui.horizontal_top(|ui| {
            self.canvas(ui, vec2(width - 235., height));
            ui.vertical(|ui| {
                ui.set_width(220.);
                self.turntable(ui);
                ui.label(sub("Drag the preview to rotate."));
                ui.add(egui::TextEdit::singleline(&mut self.item.name).desired_width(220.));
                for (title, v) in [
                    ("Width", &mut self.item.width),
                    ("Height", &mut self.item.height),
                    ("Depth", &mut self.item.depth),
                ] {
                    super::super::panels::value(
                        ui,
                        title,
                        v,
                        1.0..=100_000.,
                        self.working.imperial,
                    );
                }
                let reversed = self
                    .item
                    .photo_views
                    .as_ref()
                    .and_then(|v| v.source(self.view))
                    .is_some_and(|s| s.reversed);
                let hint = match self.view {
                    PhotoView::Side if reversed => "The front edge should be on the right.",
                    PhotoView::Top if reversed => "The front edge should be at the top.",
                    PhotoView::Front => "A side photo adds depth information.",
                    PhotoView::Side => "The front edge should be on the left.",
                    PhotoView::Top => "The front edge should be at the bottom.",
                };
                if self.view != PhotoView::Front || self.item.photo_views.is_none() {
                    ui.label(sub(hint));
                }
                if self.view != PhotoView::Front {
                    let label = if self.view == PhotoView::Side {
                        "Depth from height"
                    } else {
                        "Depth from width"
                    };
                    if ui.button(tr(label)).clicked() {
                        match exchange::depth_from_photo(&self.working, &self.item, self.view) {
                            Ok(depth) => {
                                self.item.depth = depth.round();
                                self.error.clear()
                            }
                            Err(e) => self.error = e,
                        }
                    }
                }
            });
        });
        choose
    }
}
