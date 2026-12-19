use super::canvas::{display, point, screen};
use super::*;

pub(in crate::editor::photo) struct Points {
    right: TextureHandle,
    picked: Vec<[u16; 2]>,
}

fn measure(picked: &[[u16; 2]]) -> Result<(u16, u16, i16)> {
    let [a, b, c, d] = picked else {
        return Err("Mark both points in each photograph.".into());
    };
    let near = a[0].saturating_sub(b[0]);
    let far = c[0].saturating_sub(d[0]);
    let first = b[1] as i32 - a[1] as i32;
    let last = d[1] as i32 - c[1] as i32;
    if (first - last).abs() > 100 || first.abs().max(last.abs()) > 1000 {
        return Err("Match the same detail at the same height in both photos.".into());
    }
    if near > 5000 || far == 0 || near.saturating_sub(far) < 20 {
        return Err("Choose points with a wider difference in depth.".into());
    }
    Ok((near, far, ((first + last) / 2) as i16))
}
impl Photo {
    pub(super) fn begin_matching(&mut self, ui: &Ui, key: &str) {
        let photo = self
            .working
            .assets
            .get(key)
            .ok_or_else(|| "Missing depth image.".to_owned())
            .and_then(|a| exchange::decode_image(&a.bytes));
        match photo {
            Err(message) => self.error = message,
            Ok(image) => {
                let data = ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                );
                self.depth.matches = Some(Points {
                    right: ui
                        .ctx()
                        .load_texture("Right photograph", data, TextureOptions::LINEAR),
                    picked: Vec::new(),
                });
            }
        }
    }

    pub(super) fn match_points(&mut self, ui: &mut Ui, size: Vec2) {
        let Some(left) = &self.image else {
            return;
        };
        let Some(pair) = &mut self.depth.matches else {
            return;
        };
        let mut close = false;
        let mut calibration = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Back")).clicked() {
                close = true;
            }
            if ui
                .add_enabled(!pair.picked.is_empty(), egui::Button::new(tr("Undo point")))
                .clicked()
            {
                pair.picked.pop();
            }
            if pair.picked.len() == 4 {
                match measure(&pair.picked) {
                    Ok(values) => {
                        if primary(ui, "Set depth").clicked() {
                            calibration = Some(values);
                        }
                    }
                    Err(message) => {
                        ui.colored_label(RED, tr(&message));
                    }
                }
            }
        });
        let step = pair.picked.len();
        ui.label(tr([
            "1 / 4   Pick a detail on the nearest surface in the first photo.",
            "2 / 4   Find that same detail in the right photo.",
            "3 / 4   Pick a detail on the furthest surface in the first photo.",
            "4 / 4   Find that distant detail in the right photo.",
            "Check both pairs. Set depth to update the shape.",
        ][step]));
        let index = step.min(3) % 2;
        let image = if index == 0 { left } else { &pair.right };
        let (panel, r) = ui.allocate_exact_size(size, Sense::click());
        let rect = screen(image, panel);
        let p = ui.painter();
        p.rect_filled(panel, 5, PAPER);
        p.image(image.id(), rect, UV, WHITE);
        if index == 1 && step < 4 {
            let at = display(pair.picked[step - 1], rect);
            p.line_segment([pos2(rect.left(), at.y), at], Stroke::new(1.0_f32, LIGHT));
        }
        for (i, &at) in pair.picked.iter().enumerate().skip(index).step_by(2) {
            let pos = display(at, rect);
            p.circle(pos, 4., WHITE, Stroke::new(1.5_f32, BLUE));
            let tag = pos + vec2(0., -16.);
            p.circle_filled(tag, 10., NAVY);
            p.text(tag, Align2::CENTER_CENTER, i + 1, bold(13.), WHITE);
        }
        if let Some(pos) = r.hover_pos().filter(|pos| rect.contains(*pos))
            && step < 4
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            let pivot = if pos.x > panel.center().x {
                panel.left() + 76.
            } else {
                panel.right() - 76.
            };
            let lens = Rect::from_center_size(pos2(pivot, panel.center().y), Vec2::splat(130.));
            p.rect_filled(lens.expand(3.), 3, NAVY);
            let lens_painter = p.with_clip_rect(lens.intersect(p.clip_rect()));
            lens_painter.image(
                image.id(),
                Rect::from_min_size(lens.center() + (rect.min - pos) * 5., rect.size() * 5.),
                UV,
                WHITE,
            );
            for axis in [Vec2::X, Vec2::Y] {
                for side in [-1., 1.] {
                    let line = [
                        lens.center() + axis * side * 3.,
                        lens.center() + axis * side * 23.,
                    ];
                    lens_painter.line_segment(line, Stroke::new(3.0_f32, WHITE));
                    lens_painter.line_segment(line, Stroke::new(1.25_f32, BLUE));
                }
            }
            if r.clicked() {
                pair.picked.push(point(pos, rect));
            }
        }
        if let Some(values) = calibration {
            let mut layer = self.active_depth();
            if let Some(DepthSource::Stereo {
                near,
                far,
                vertical,
                ..
            }) = &mut layer.source
            {
                (*near, *far, *vertical) = values;
                self.set_layer(layer);
            }
            close = true;
        }
        if close {
            self.depth.matches = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_consistent_vertical_shifts_and_ordered_distances() {
        let mut points = [[4000, 3000], [3300, 3025], [7200, 7950], [6700, 7965]];
        assert_eq!(measure(&points).unwrap(), (700, 500, 20));
        points[1][1] = 3200;
        assert!(measure(&points).is_err());
        points[1] = [3590, 3025];
        assert!(measure(&points).is_err());
    }
}
