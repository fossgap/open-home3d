//! Small, level-local approximation of ambient light lost near the floor.
//! Only the live views use it. It is not geometry, an obstacle or an asset.
use super::*;

pub struct ContactMap {
    pub origin: Vec2,
    pub size: Vec2,
    pub image: image::RgbaImage,
    budget: usize,
}

impl ContactMap {
    pub fn uv(&self, xz: Vec2) -> Vec2 {
        (xz - self.origin) / self.size
    }

    /// Keep a predictable upper bound on work while dragging. The distant
    /// overview of a large project uses the renderer's normal shadows alone.
    pub fn build(l: &Level) -> Option<Self> {
        if !l.layers[1].hidden && l.items.len() > 160 {
            return None;
        }
        Self::walk(l)
    }
    /// The dense walk renderer can sample the contact map in the same pass
    /// as the floor. World-space bounds and the pixel budget cap the cost.
    pub fn walk(l: &Level) -> Option<Self> {
        if l.layers[0].hidden || l.rooms.is_empty() || l.walls.len() > 400 {
            return None;
        }
        let (a, b) = bounds(l.rooms.iter().flat_map(|r| r.points.iter().copied()))?;
        let size = ((b - a) * 0.001).as_vec2().max(Vec2::splat(0.01));
        let res = (size * (512. / size.max_element()).min(50.))
            .ceil()
            .max(Vec2::splat(2.));
        let mut map = Self {
            origin: (a * 0.001).as_vec2(),
            size,
            image: image::RgbaImage::from_pixel(
                res.x as u32,
                res.y as u32,
                image::Rgba([26, 21, 18, 0]),
            ),
            budget: 2_000_000,
        };
        let cuts = l.through_cuts();
        for w in &l.walls {
            for cell in cuts
                .cells(w)
                .into_iter()
                .filter(|c| c.bottom.min(c.end_bottom) < 60.)
            {
                let (from, to) = (w.point(cell.left), w.point(cell.right));
                map.cast(
                    (from + to) * 0.5,
                    (to - from).to_angle(),
                    pt(from.distance(to), w.thickness),
                    0.21,
                    0.42,
                )?;
            }
        }
        if !l.layers[1].hidden {
            for i in &l.items {
                if i.elevation > 300.
                    || i.height < 50.
                    || matches!(
                        i.kind.as_str(),
                        "outlet" | "switch" | "roof" | "art" | "mirror"
                    )
                {
                    continue;
                }
                let (scale, spread, strength) = match i.kind.as_str() {
                    "lamp" | "plant" | "pot" | "round" => (0.50, 0.20, 0.61),
                    "desk" | "table" | "dining" | "stool" | "office" | "coffee" | "bench" => {
                        (0.82, 0.35, 0.32)
                    }
                    "bed" | "sofa" | "chair" => (0.92, 0.32, 0.62),
                    _ => (0.99, 0.22, 0.60),
                };
                let delta = i.elevation as f32 * 0.001;
                let angle = i.angle.to_radians();
                map.cast(
                    i.pos,
                    angle,
                    pt(i.width, i.depth) * scale,
                    spread + delta,
                    strength / (1. + delta * 4.),
                )?;
                if matches!(
                    i.kind.as_str(),
                    "desk"
                        | "table"
                        | "dining"
                        | "office"
                        | "coffee"
                        | "stool"
                        | "bench"
                        | "chair"
                        | "sofa"
                ) {
                    for pos in rectangle(i.pos, pt(i.width, i.depth) * 0.81, angle) {
                        map.cast(pos, angle, pt(54., 54.), 0.103, 0.48)?;
                    }
                }
            }
        }
        Some(map)
    }
    fn cast(
        &mut self,
        pos: Point,
        angle: f64,
        size: Point,
        radius: f32,
        opacity: f32,
    ) -> Option<()> {
        let center = (pos * 0.001).as_vec2();
        let half = (size * 0.0005).as_vec2();
        let axis = Vec2::from_angle(angle as f32);
        let extent = axis.abs() * half.x + axis.perp().abs() * half.y + Vec2::splat(radius);
        let res = vec2(self.image.width() as f32, self.image.height() as f32);
        let first = (self.uv(center - extent) * res)
            .floor()
            .clamp(Vec2::ZERO, res)
            .as_uvec2();
        let end = (self.uv(center + extent) * res)
            .ceil()
            .clamp(Vec2::ZERO, res)
            .as_uvec2();
        self.budget = self
            .budget
            .checked_sub(((end.x - first.x) * (end.y - first.y)) as usize)?;
        for y in first.y..end.y {
            for x in first.x..end.x {
                let offset =
                    (vec2(x as f32 + 0.5, y as f32 + 0.5) * self.size / res + self.origin) - center;
                let q = vec2(axis.dot(offset), axis.perp_dot(offset)).abs() - half;
                let dist = q.max(Vec2::ZERO).length() + q.max_element().min(0.);
                let t = (0.68 - dist / radius).clamp(0., 1.);
                let v = opacity * t * t * (3. - 2. * t);
                let a = &mut self.image.get_pixel_mut(x, y).0[3];
                *a = (*a as f32 + v * (255 - *a) as f32).min(185.) as u8;
            }
        }
        Some(())
    }
}
