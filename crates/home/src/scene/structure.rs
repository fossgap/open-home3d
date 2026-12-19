//! Local construction geometry. Slab openings, treads, rails and the walking
//! controller all use the same path, including reflected return flights.
use super::*;
use crate::stairs::StairPath;
mod spiral;

const METAL: Paint = [48, 53, 53];
struct Rail {
    style: Railing,
    height: f32,
    spacing: f32,
    top: Paint,
}

impl Rail {
    fn build(&self, b: &mut Builder, start: Vec3, end: Vec3) {
        if self.style == Railing::None || start.distance_squared(end) < 1e-10 {
            return;
        }
        let up = Vec3::Y * self.height;
        let size = self.height.min(1.);
        let count = (start.distance(end) / self.spacing).ceil().clamp(2., 128.) as usize;
        let side = Vec3::Y.cross(end - start).normalize_or_zero();
        b.rod(start + up, end + up, 0.028 * size, self.top);
        for at in [start, end] {
            b.rod(at, at + up, 0.021 * size, METAL);
            b.drum(
                at + up,
                Vec2::splat(0.06 * size),
                0.05 * size,
                1.,
                8,
                self.top,
            );
        }
        match self.style {
            Railing::Spindles if !b.distant => {
                for i in 1..count {
                    let p = start.lerp(end, i as f32 / count as f32);
                    b.rod(p, p + up, 0.009 * size, METAL);
                }
            }
            Railing::Horizontal => {
                for k in 1..=4 {
                    let dy = up * (k as f32 * 0.2);
                    b.rod(start + dy, end + dy, 0.009 * size, METAL);
                }
            }
            Railing::Panels => {
                let count = count.div_ceil(6);
                for i in 0..count {
                    let a = start.lerp(end, (i as f32 + 0.015) / count as f32);
                    let z = start.lerp(end, (i as f32 + 0.985) / count as f32);
                    let offset = side * 0.012;
                    let pts = [a - offset, z - offset, z + offset, a + offset];
                    let points =
                        std::array::from_fn(|k| pts[k % 4] + up * if k < 4 { 0.08 } else { 0.9 });
                    b.prism(points, tint(self.top, [229, 226, 217], 0.35));
                }
            }
            _ => {}
        }
    }
}

pub(super) fn guard(scene: &mut Scene, flight: &Stairway, stair: &Item) {
    let style = stair.stair_options().railing;
    if style == Railing::None {
        return;
    }
    let wood = shade(stair.surface.color, 0.78);
    let mut part = Part::new(flight.top_room, &Surface::new(wood, Finish::Matte));
    let mut builder = Builder::new(
        &mut part,
        xyz(stair.pos, 0.),
        stair.angle.to_radians() as f32,
    );
    let shape = StairPath::new(stair);
    let rail = Rail {
        style,
        height: 0.96,
        spacing: 0.15,
        top: wood,
    };
    if shape.spiral().is_some() {
        rail.spiral(&mut builder, &shape, 0.);
    } else {
        for line in shape.guards.windows(2) {
            rail.build(&mut builder, xyz(line[0], 0.), xyz(line[1], 0.));
        }
    }
    scene.parts.push(part);
}

pub(super) fn stairs(b: &mut Builder, i: &Item) {
    let path = StairPath::new(i);
    let opt = i.stair_options();
    let c = i.surface.color;
    let rise = (i.height * 0.001 / path.steps as f64) as f32;
    let width = path.width as f32 * 0.001;
    let cap = 0.036_f32.min(rise * 0.25);
    if path.spiral().is_some() {
        spiral::treads(b, i, &path, rise, cap);
        Rail {
            style: opt.railing,
            height: 0.87_f32.min(i.height as f32 * 0.00037),
            spacing: 0.15,
            top: shade(c, 0.78),
        }
        .spiral(b, &path, i.height);
        return;
    }
    for r in &path.runs {
        let dir = r.dir();
        let delta = (r.end - r.start) / r.count as f64;
        let step = delta.length() as f32 * 0.001;
        let along_x = dir.x.abs() > 0.5;
        let size = |height, length| {
            if along_x {
                vec3(length, height, width)
            } else {
                vec3(width, height, length)
            }
        };
        for k in 0..r.count {
            let at = xyz(r.start + delta * (k as f64 + 0.5), 0.);
            let top = rise * (r.first + k + 1) as f32;
            if !opt.open_risers {
                b.block(
                    at + Vec3::Y * ((top - cap) * 0.5),
                    size(top - cap, step),
                    shade(c, 0.82),
                );
            }
            b.block(
                at + Vec3::Y * (top - cap * 0.5),
                size(cap, step * 1.04),
                shade(c, 1.08),
            );
        }
        if opt.open_risers {
            for sign in [-1., 1.] {
                let side = r.side() * (path.width * 0.38 * sign);
                let a = xyz(r.start + side, 0.) + Vec3::Y * (rise * r.first as f32);
                let z = xyz(r.end + side, 0.) + Vec3::Y * ((r.first + r.count) as f32 * rise - cap);
                let offset = xyz(r.side(), 0.) * path.width.min(1100.) as f32 * 0.028;
                let down = Vec3::Y * (rise * 0.78);
                b.prism(
                    [
                        a + offset,
                        a - offset,
                        z - offset - down,
                        z + offset - down,
                        a + offset + down,
                        a - offset + down,
                        z - offset,
                        z + offset,
                    ],
                    shade(c, 0.74),
                );
            }
        }
    }
    if let Some((mid, size)) = path.landing {
        let y = rise * path.runs[0].count as f32;
        let height = if opt.open_risers { cap * 1.8 } else { y };
        b.block(
            xyz(mid, 0.) + Vec3::Y * (y - height * 0.5),
            vec3(size.x as f32 * 0.001, height, size.y as f32 * 0.001),
            c,
        );
        if opt.open_risers {
            for p in rectangle(mid, size * 0.92, 0.) {
                b.rod(xyz(p, 0.), xyz(p, 0.) + Vec3::Y * y, 0.036, METAL);
            }
        }
    }
    let rail = Rail {
        style: opt.railing,
        height: 0.87_f32.min(i.height as f32 * 0.00037),
        spacing: 0.19,
        top: shade(c, 0.78),
    };
    for (n, [a, z]) in path.rails().into_iter().enumerate() {
        let (y0, y1) = if let Some(r) = path.runs.get(n / 2) {
            (r.first as f32 * rise, (r.first + r.count) as f32 * rise)
        } else {
            let h = path.runs[0].count as f32 * rise;
            (h, h)
        };
        rail.build(b, xyz(a, 0.) + Vec3::Y * y0, xyz(z, 0.) + Vec3::Y * y1);
    }
}

pub(super) fn balcony(b: &mut Builder, i: &Item) {
    let opt = i.balcony_options();
    let [w, d, h] = [i.width, i.depth, i.height].map(|n| n as f32 * 0.001);
    let slab = (opt.slab as f32 * 0.001).min(h * 0.8);
    b.block(vec3(0., slab * 0.5, 0.), vec3(w, slab, d), i.surface.color);
    let rail = Rail {
        style: opt.railing,
        height: (h - slab) * 0.97,
        spacing: opt.spacing as f32 * 0.001,
        top: METAL,
    };
    for [a, z] in i.balcony_edges() {
        rail.build(b, xyz(a, 0.) + Vec3::Y * slab, xyz(z, 0.) + Vec3::Y * slab);
    }
}
