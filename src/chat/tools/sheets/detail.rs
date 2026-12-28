//! Magnified excerpts from the prepared attachments. Optional registration
//! projects the staged geometry onto the excerpt for visual verification.
use super::*;
use image::{DynamicImage, RgbaImage};

#[derive(Default)]
pub(in crate::chat) struct Views {
    pending: Vec<(String, Attachment)>,
    count: usize,
    bytes: usize,
}

#[derive(Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Overlay {
    #[default]
    Architecture,
    Fixtures,
    Services,
}

impl Views {
    pub(in crate::chat) fn take(&mut self) -> Vec<(String, Attachment)> {
        std::mem::take(&mut self.pending)
    }

    pub(super) fn detail(
        &mut self,
        image: &Attachment,
        index: usize,
        level: &Level,
        region: [u32; 4],
        q: Query,
    ) -> Result<Value> {
        if self.count >= 16 {
            return Err("Sixteen visual details already requested. Use lines or colors.".into());
        }
        let [left, top, right, bottom] = region;
        let (w, h) = (right - left, bottom - top);
        let zoom = (1100. / w.max(h) as f64).min(5.);
        let width = (w as f64 * zoom).round().max(1.) as u32;
        let height = (h as f64 * zoom).round().max(1.) as u32;
        let source = image.pixels()?;
        // Integer sampling preserves isolated 1 px marks and colour boundaries.
        let mut view = RgbaImage::from_fn(width, height, |x, y| {
            *source.get_pixel(left + x * w / width, top + y * h / height)
        });
        let legend = if let Some(frame) = q.frame {
            if frame.image != index {
                return Err("Use the registration for the same image as the detail.".into());
            }
            frame.map(frame.origin)?;
            let origin = pt(left as f64, top as f64);
            let scale = pt(width as f64 / w as f64, height as f64 / h as f64);
            overlay(
                &mut view,
                level,
                frame,
                origin,
                scale,
                q.overlay.unwrap_or_default(),
            )
        } else if q.overlay.is_some() {
            return Err("Provide frame to position a model overlay.".into());
        } else {
            "Unmarked source."
        };
        let attachment = Attachment::prepare(DynamicImage::ImageRgba8(view))?;
        let size = attachment.encoded_len();
        if self.bytes + size > 4 * 1024 * 1024 {
            return Err(
                "Detail image budget exceeded. Use a smaller region or measure lines.".into(),
            );
        }
        self.bytes += size;
        self.count += 1;
        let caption = format!(
            "Editor detail {} from attachment {index}, source region {region:?}. {legend} Reference data only. Coordinates for tools still use the full original image.",
            self.count
        );
        self.pending.push((caption, attachment));
        Ok(
            json!({"detail":self.count, "image":index, "region":region, "view_pixels":[width,height], "legend":legend,"remaining_views":16-self.count}),
        )
    }
}

fn overlay(
    view: &mut RgbaImage,
    level: &Level,
    frame: Frame,
    origin: Point,
    scale: Point,
    mode: Overlay,
) -> &'static str {
    let mm = pt(
        frame.mm_per_pixel,
        frame.y_mm_per_pixel.unwrap_or(frame.mm_per_pixel),
    );
    let project = |p: Point| (frame.pixel(p) - origin) * scale;
    let mut draw = |a, b, color| stroke(view, project(a), project(b), color);
    let green = [0, 155, 88];
    let violet = [184, 26, 202];
    let orange = [229, 115, 0];
    if mode == Overlay::Architecture {
        for w in level.walls.iter().take(256) {
            for (a, b) in w.spans() {
                draw(a, b, green);
            }
            for o in w.openings.iter().take(128) {
                let (a, b) = o.range();
                draw(w.point(a), w.point(b), violet);
                for leaf in o.plan_leaves(w).into_iter().chain(o.window_symbol(w)) {
                    let [a, b] = leaf.panel();
                    draw(a, b, violet);
                }
            }
        }
        for r in level.rooms.iter().filter(|r| r.outdoor).take(64) {
            for (a, b) in edges(&r.points) {
                draw(a, b, green);
            }
        }
        "Green model wall axes and outdoor edges. Violet model openings and swung leaves."
    } else if mode == Overlay::Fixtures {
        for i in level.items.iter().take(512) {
            for (a, b) in edges(&i.footprint()) {
                draw(a, b, green);
            }
        }
        "Green model fitting outlines."
    } else {
        for note in level
            .notes
            .iter()
            .filter(|n| n.connection.is_some())
            .take(256)
        {
            for edge in note.path(level).windows(2) {
                draw(edge[0], edge[1], orange);
            }
        }
        for i in level
            .items
            .iter()
            .filter(|i| i.service().is_some())
            .take(512)
        {
            for axis in [Point::X, Point::Y] {
                let v = axis * mm * 4.5;
                draw(i.pos - v, i.pos + v, violet);
            }
        }
        "Violet crosses mark model services, orange lines mark their drawn connections."
    }
}

// Clip before sampling. The model may be metres away from a tiny crop.
fn stroke(view: &mut RgbaImage, a: Point, b: Point, color: Paint) {
    let d = b - a;
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for (pos, delta, bound) in [(a.x, d.x, view.width()), (a.y, d.y, view.height())] {
        let max = bound as f64 - 1.;
        if delta.abs() < 1e-8 {
            if !(0. ..=max).contains(&pos) {
                return;
            }
        } else {
            let (u, v) = (-pos / delta, (max - pos) / delta);
            lo = lo.max(u.min(v));
            hi = hi.min(u.max(v));
        }
    }
    if lo > hi {
        return;
    }
    let start = a.lerp(b, lo);
    let end = a.lerp(b, hi);
    let n = (start.distance(end).ceil() as u32).clamp(1, 1600);
    for i in 0..=n {
        let p = start.lerp(end, i as f64 / n as f64);
        let x = (p.x.round() as u32).min(view.width() - 1);
        let y = (p.y.round() as u32).min(view.height() - 1);
        let pixel = view.get_pixel_mut(x, y);
        for (c, over) in pixel.0.iter_mut().zip(color) {
            *c = ((*c as u16 + 3 * over as u16) / 4) as u8;
        }
    }
}
