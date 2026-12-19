use super::*;

pub(super) fn screen(photo: &TextureHandle, panel: Rect) -> Rect {
    let pixels = photo.size_vec2();
    let factor = ((panel.size() - Vec2::splat(18.)) / pixels).min_elem();
    Rect::from_center_size(panel.center(), pixels * factor)
}
pub(super) fn point(pos: Pos2, rect: Rect) -> [u16; 2] {
    let t = (pos - rect.min) / rect.size() * 10_000.;
    [t.x, t.y].map(|v| v.round().clamp(0., 10_000.) as u16)
}
pub(super) fn display([x, y]: [u16; 2], rect: Rect) -> Pos2 {
    rect.min + vec2(x as f32, y as f32) * rect.size() / 10_000.
}

impl Photo {
    pub(super) fn paint_depth(&mut self, ui: &mut Ui, size: Vec2) {
        let (panel, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(panel, 5, PAPER);
        let Some(image) = &self.image else { return };
        let rect = screen(image, panel);
        p.image(image.id(), rect, UV, WHITE);
        if self.depth.show
            && let Some(map) = self
                .model
                .as_ref()
                .and_then(|m| m.depth(self.view, self.depth.opposite))
        {
            let image = self.depth.tint.get_or_insert_with(|| {
                let n = map.mask.len();
                let mut rgba = Vec::with_capacity(n * n * 4);
                for (i, &value) in map.values.iter().enumerate() {
                    let a = if map.mask[i / n] & (1 << (i % n)) == 0 {
                        0
                    } else {
                        (value as u16 * 170 / 255) as u8
                    };
                    rgba.extend([16, 86, 230, a]);
                }
                ui.ctx().load_texture(
                    "Recesses",
                    ColorImage::from_rgba_unmultiplied([n, n], &rgba),
                    TextureOptions::LINEAR,
                )
            });
            let [l, right, t, b] = map.bounds;
            let fit = Rect::from_min_max(
                rect.min + rect.size() * vec2(l, t),
                rect.min + rect.size() * vec2(right, b),
            );
            p.image(image.id(), fit, UV, WHITE);
            if let Some(pos) = r.hover_pos().filter(|p| fit.contains(*p)) {
                let t = (pos - fit.min) / fit.size() * map.mask.len() as f32;
                let last = map.mask.len() - 1;
                let (x, y) = ((t.x as usize).min(last), (t.y as usize).min(last));
                if map.mask[y] & (1 << x) != 0 {
                    let inset = map.values[y * (last + 1) + x] as f64 / 255. * self.depth_span();
                    let text = length_text(inset, self.working.imperial);
                    let tag = Rect::from_min_size(panel.min + Vec2::splat(6.), vec2(98., 25.));
                    p.rect_filled(tag, 4, NAVY);
                    p.text(tag.center(), Align2::CENTER_CENTER, text, bold(13.), WHITE);
                }
            }
        }
        if !r.dragged() || r.drag_started() {
            self.stroke = false;
        }
        if let Some(pos) = r.interact_pointer_pos().filter(|pos| rect.contains(*pos))
            && (r.clicked() || r.dragged())
        {
            let at = point(pos, rect);
            let mut layer = self.active_depth();
            let total = layer.strokes.iter().map(|s| s.points.len()).sum::<usize>();
            let begin = r.clicked() || r.drag_started();
            if total >= 4096 || begin && layer.strokes.len() >= 128 {
                self.error =
                    "The brush limit is reached. Undo a stroke or simplify the outline.".into();
            } else if begin {
                let mut points = vec![at];
                if r.drag_started()
                    && total + 1 < 4096
                    && let Some(origin) = ui
                        .input(|i| i.pointer.press_origin())
                        .filter(|pos| rect.contains(*pos))
                {
                    let start = point(origin, rect);
                    if start != at {
                        points.insert(0, start)
                    }
                }
                layer.strokes.push(DepthStroke {
                    inset: (self.depth.inset / self.depth_span() * 10_000.)
                        .round()
                        .clamp(0., 10_000.) as u16,
                    radius: self.radius,
                    points,
                });
                self.stroke = r.dragged();
                self.set_layer(layer);
            } else if self.stroke
                && let Some(stroke) = layer.strokes.last_mut()
                && stroke.points.last() != Some(&at)
            {
                stroke.points.push(at);
                self.set_layer(layer);
            }
        }
        if let Some(pos) = r.hover_pos().filter(|pos| rect.contains(*pos)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            let radius = rect.size().min_elem() * (self.radius as f32 / 10_000.);
            p.circle_stroke(pos, radius, Stroke::new(3.0_f32, WHITE));
            p.circle_stroke(pos, radius, Stroke::new(1.5_f32, BLUE));
            if self.stroke
                && let Some(stroke) = self
                    .item
                    .depth_layer(self.view, self.depth.opposite)
                    .and_then(|d| d.strokes.last())
            {
                p.add(egui::Shape::line(
                    stroke.points.iter().map(|&v| display(v, rect)).collect(),
                    Stroke::new(radius * 2., BLUE.gamma_multiply(0.42)),
                ));
            }
        }
    }
}
