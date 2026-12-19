use super::*;

impl Photo {
    pub(super) fn turntable(&mut self, ui: &mut Ui) {
        let (panel, r) = ui.allocate_exact_size(vec2(ui.available_width(), 146.), Sense::drag());
        ui.painter().rect_filled(panel, 5, PAPER);
        if r.dragged() {
            let change = r.drag_delta();
            self.rotation.x -= change.x * 0.016;
            self.rotation.y = (self.rotation.y + change.y * 0.014).clamp(-1.5, 1.5);
            self.preview = None
        }
        if let Some(model) = &self.model
            && self.preview.is_none()
        {
            let img = model.picture(self.rotation.x, self.rotation.y);
            self.preview = Some(ui.ctx().load_texture(
                "Photo preview",
                ColorImage::from_rgba_unmultiplied([440, 292], img.as_raw()),
                TextureOptions::LINEAR,
            ));
        }
        if let Some(image) = &self.preview {
            ui.painter().image(image.id(), panel, UV, WHITE);
        }
        r.on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(tr("Drag to inspect the shape from every side."));
        if self.job.is_some() {
            ui.put(
                Rect::from_min_size(panel.min + vec2(4., 4.), Vec2::splat(22.)),
                egui::Spinner::new(),
            );
        }
    }

    pub(super) fn canvas(&mut self, ui: &mut Ui, size: Vec2) {
        let (panel, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(panel, 5, PAPER);
        let Some(image) = &self.image else { return };
        let pixels = image.size_vec2();
        let factor = ((panel.size() - Vec2::splat(18.)) / pixels).min_elem();
        let rect = Rect::from_center_size(panel.center(), pixels * factor);
        p.image(image.id(), rect, UV, WHITE);
        let display = |[x, y]: [u16; 2]| rect.min + vec2(x as f32, y as f32) * rect.size() / 10000.;
        let mask = self.item.mask_mut(self.view).unwrap();
        if !r.dragged() || r.drag_started() {
            self.stroke = false
        }
        if let Some(pos) = r.interact_pointer_pos()
            && rect.contains(pos)
        {
            let t = (pos - rect.min) / rect.size() * 10000.;
            let point = [t.x.round() as u16, t.y.round() as u16];
            if self.mode == Mode::Retouch && (r.clicked() || r.dragged()) {
                let total: usize = mask.corrections.iter().map(|s| s.points.len()).sum();
                if (r.clicked() || r.drag_started())
                    && (mask.corrections.len() >= 128 || total >= 4096)
                {
                    self.error =
                        "The brush limit is reached. Undo a stroke or simplify the outline.".into();
                } else if total < 4096 {
                    if r.clicked() || r.drag_started() {
                        self.stroke = r.dragged();
                        let mut points = vec![point];
                        if r.drag_started()
                            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                            && rect.contains(origin)
                        {
                            let t = (origin - rect.min) / rect.size() * 10000.;
                            let first = [t.x.round() as u16, t.y.round() as u16];
                            if point != first && total + 1 < 4096 {
                                points.insert(0, first)
                            }
                        }
                        mask.corrections.push(Retouch {
                            keep: self.keep,
                            radius: self.radius,
                            points,
                        });
                    } else if self.stroke
                        && let Some(stroke) = mask.corrections.last_mut()
                        && stroke.points.last() != Some(&point)
                    {
                        stroke.points.push(point);
                    }
                }
            } else if r.clicked() {
                match self.mode {
                    Mode::Background => {
                        mask.background = Some(point);
                        mask.outline.clear()
                    }
                    Mode::Outline => {
                        if mask.outline.len() < 256
                            && mask
                                .outline
                                .first()
                                .is_none_or(|v| pos.distance(display(*v)) > 4.)
                        {
                            mask.outline.push(point)
                        }
                    }
                    Mode::Measure => {
                        if self.landmarks.len() == 2 {
                            self.landmarks.clear()
                        }
                        self.landmarks.push(point)
                    }
                    Mode::Retouch => {}
                }
            }
        }
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if self.mode != Mode::Measure {
            for &[u, v, t, q] in &self.strips {
                let a = rect.min + rect.size() * vec2(u, t);
                let b = rect.min + rect.size() * vec2(v, q);
                p.rect_filled(
                    Rect::from_min_max(a, b),
                    0,
                    Color::from_rgba_unmultiplied(23, 110, 220, 53),
                );
                for y in [a.y, b.y] {
                    p.line_segment([pos2(a.x, y), pos2(b.x, y)], Stroke::new(1.0_f32, BLUE));
                }
            }
        }
        let points = match self.mode {
            Mode::Measure => self.landmarks.clone(),
            Mode::Outline => mask.outline.clone(),
            Mode::Background => mask.background.into_iter().collect(),
            Mode::Retouch => {
                if let Some(pos) = r.hover_pos()
                    && rect.contains(pos)
                {
                    let radius = rect.size().min_elem() * (self.radius as f32 / 10000.);
                    let col = if self.keep { BLUE } else { RED };
                    p.circle_stroke(pos, radius, Stroke::new(3.0_f32, WHITE));
                    p.circle_stroke(pos, radius, Stroke::new(1.5_f32, col));
                    if r.dragged()
                        && let Some(s) = mask.corrections.last()
                    {
                        let pts = s.points.iter().map(|v| display(*v)).collect();
                        p.add(egui::Shape::line(
                            pts,
                            Stroke::new(radius * 2., col.gamma_multiply(0.55)),
                        ));
                    }
                }
                vec![]
            }
        };
        let path: Vec<_> = points.into_iter().map(display).collect();
        if path.len() > 2 {
            p.add(egui::Shape::closed_line(
                path.clone(),
                Stroke::new(1.7_f32, BLUE),
            ));
        } else if path.len() == 2 {
            p.line_segment([path[0], path[1]], Stroke::new(2.0_f32, BLUE));
        }
        for pos in path {
            p.circle(pos, 4., WHITE, Stroke::new(1.6_f32, BLUE));
        }
    }
}
