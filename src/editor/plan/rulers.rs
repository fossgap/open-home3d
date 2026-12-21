//! Two calibrated margins sharing the exact pan, zoom and origin of the sheet.
use super::*;

pub(super) const WIDTH: f32 = 25.;

struct Scale {
    unit: &'static str,
    mm: f64,
    major: f64,
    divisions: u8,
}

impl Scale {
    fn new(k: f32, imperial: bool) -> Self {
        // Aim for enough clearance for signed labels on both axes. Switch to
        // inches at close range so there's no need to read decimal feet.
        let min = 66. / f64::from(k);
        if imperial && min < 304.8 {
            let major = [0.03125, 0.0625, 0.125, 0.25, 0.5, 1., 2., 3., 6., 12.]
                .into_iter()
                .find(|&n| 25.4 * n >= min)
                .unwrap_or(12.);
            return Self {
                unit: "in",
                mm: 25.4,
                major,
                divisions: if major >= 3. { 6 } else { 8 },
            };
        }
        let (unit, mm) = if imperial {
            ("ft", 304.8)
        } else {
            ("m", 1000.)
        };
        let value = min / mm;
        let decade = 10_f64.powf(value.log10().floor());
        let nice = [1., 2., 5., 10.]
            .into_iter()
            .find(|n| n * decade >= value)
            .unwrap_or(10.);
        let major = nice * decade;
        let divisions = if imperial && major == 1. {
            12
        } else if nice == 5. {
            5
        } else {
            10
        };
        Self {
            unit,
            mm,
            major,
            divisions,
        }
    }

    fn label(&self, n: f64) -> String {
        let v = n * self.major;
        if v == 0. {
            "0".into()
        } else {
            let decimals = if self.unit == "in" {
                (-self.major.log2()).max(0.) as usize
            } else {
                (-self.major.log10().floor()).clamp(0., 5.) as usize
            };
            format!("{v:.decimals$}")
        }
    }

    fn ticks(
        &self,
        k: f32,
        start_mm: f64,
        length: f32,
        mut tick: impl FnMut(f32, f32, Option<String>),
    ) {
        let div = f64::from(self.divisions);
        let step = self.major * self.mm / div;
        let start = start_mm / step;
        let pixels = step * f64::from(k);
        let n = (f64::from(length) / pixels).ceil() as usize;
        for i in 0..=n {
            let index = start.ceil() + i as f64;
            let position = ((index - start) * pixels) as f32;
            if position > length {
                break;
            }
            let minor = index.rem_euclid(div);
            let height = if minor == 0. {
                10.
            } else if minor * 2. == div {
                7.
            } else {
                4.
            };
            tick(
                position,
                height,
                (minor == 0.).then(|| self.label(index / div)),
            );
        }
    }
}

pub(super) fn draw(p: &Painter, map: Map, r: Rect, imperial: bool, mouse: Option<Pos2>) {
    let scale = Scale::new(map.k, imperial);
    let at = map.world(r.min);
    let corner = Rect::from_min_max(r.min - Vec2::splat(WIDTH), r.min);
    p.rect_filled(corner, 0., PAPER);
    p.text(
        corner.center(),
        Align2::CENTER_CENTER,
        scale.unit,
        bold(12.),
        INK,
    );
    for vertical in [false, true] {
        let (axis, outward, length, first) = if vertical {
            (Vec2::Y, -Vec2::X, r.height(), at.y)
        } else {
            (Vec2::X, -Vec2::Y, r.width(), at.x)
        };
        let band = Rect::from_two_pos(r.min + outward * WIDTH, r.min + axis * length);
        p.rect_filled(band, 0., PAPER);
        let start = r.min + outward * 0.5;
        let draw = |pos: Pos2, h, color| {
            p.line_segment([pos, pos + outward * h], Stroke::new(1.0_f32, color));
        };
        draw(start, WIDTH, DIVIDER);
        p.line_segment(
            [start, start + axis * length],
            Stroke::new(1.0_f32, DIVIDER),
        );
        scale.ticks(map.k, first, length, |d, height, label| {
            let pos = start + axis * d;
            draw(pos, height, MUTED);
            if let Some(label) = label {
                let text = p.layout_no_wrap(label, FontId::proportional(11.5), INK);
                if d.min(length - d) < text.size().x * 0.5 + 2. {
                    return;
                }
                let origin = pos + outward * 17. - text.size() * 0.5;
                let shape = egui::epaint::TextShape::new(origin, text, INK);
                p.add(if vertical {
                    shape.with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, Align2::CENTER_CENTER)
                } else {
                    shape
                });
            }
        });
        if let Some(point) = mouse.filter(|pos| r.contains(*pos)) {
            let pos = start + axis * (point - start).dot(axis);
            draw(pos, 12., BLUE);
            p.add(Shape::convex_polygon(
                vec![
                    pos,
                    pos + outward * 5. - axis * 3.5,
                    pos + outward * 5. + axis * 3.5,
                ],
                BLUE,
                Stroke::NONE,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pan_and_zoom_keep_major_ticks_on_world_coordinates() {
        for imperial in [false, true] {
            for k in [0.00001, 0.006, 0.08, 0.25, 1., 2., 16., 45.] {
                let scale = Scale::new(k, imperial);
                let mut labels = 0;
                let mut last = -100.;
                let start = -820. / f64::from(k);
                scale.ticks(k, start, 1900., |x, _, label| {
                    if let Some(label) = label {
                        let value: f64 = label.parse().unwrap();
                        let world = start + f64::from(x) / f64::from(k);
                        assert!((value * scale.mm - world).abs() * f64::from(k) < 0.001);
                        assert!(x - last >= 65.);
                        last = x;
                        labels += 1;
                    }
                });
                assert!(labels > 6);
                assert_eq!(scale.label(-0.), "0");
            }
        }
    }
}
