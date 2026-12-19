//! Closed, pitched roof panels and inset end walls. The item's dimensions
//! describe the complete footprint at the drip edge, including both eaves.
use super::*;

struct Shell {
    color: Paint,
    thickness: f32,
}
impl Shell {
    /// Orient the weather side upwards. A zero-width ridge is a pyramid.
    fn plane(&self, b: &mut Builder, mut pts: [Vec3; 4]) {
        let [a, z, c, d] = pts;
        if ((z - a).cross(c - a) + (c - a).cross(d - a)).y < 0. {
            pts.reverse();
        }
        let below = pts.map(|p| p - Vec3::Y * self.thickness);
        b.quad(pts, self.color);
        b.quad(
            [below[0], below[3], below[2], below[1]],
            shade(self.color, 0.76),
        );
        for n in 0..4 {
            let k = (n + 1) % 4;
            b.quad(
                [pts[n], below[n], below[k], pts[k]],
                shade(self.color, 0.84),
            );
        }
    }
}

/// A rectangular ring in clockwise plan order.
fn ring(w: f32, d: f32, y: f32) -> [Vec3; 4] {
    [
        vec3(-w, y, -d),
        vec3(w, y, -d),
        vec3(w, y, d),
        vec3(-w, y, d),
    ]
}

pub(super) fn roof(b: &mut Builder, i: &Item) {
    let o = i.roof_options();
    let w = i.width as f32 * 0.0005;
    let d = i.depth as f32 * 0.0005;
    let h = i.height as f32 * 0.001;
    let t = (o.thickness as f32 * 0.001)
        .min(h * 0.5)
        .min(w.min(d) * 0.4);
    let eave = (o.eave as f32 * 0.001).min(w.min(d) * 0.7);
    let ridge = (o.ridge as f32 * 2. - 1.) * d;
    let knee = t + (h - t) * o.break_height as f32;
    let shell = Shell {
        thickness: t,
        color: i.surface.color,
    };
    match o.shape {
        RoofShape::Flat => {
            b.block(vec3(0., t * 0.5, 0.), vec3(2. * w, t, 2. * d), shell.color);
            let parapet = (w.min(d) * 0.2).min(t * 1.4);
            for s in [-1., 1.] {
                b.block(
                    vec3(0., (h + t) * 0.5, s * (d - parapet * 0.5)),
                    vec3(2. * w, h - t, parapet),
                    shade(shell.color, 0.94),
                );
                b.block(
                    vec3(s * (w - parapet * 0.5), (h + t) * 0.5, 0.),
                    vec3(parapet, h - t, 2. * (d - parapet)),
                    shade(shell.color, 0.94),
                );
            }
        }
        RoofShape::Hip | RoofShape::Mansard => {
            let mut base = ring(w, d, t);
            let inset = if o.shape == RoofShape::Mansard {
                let delta = (w.min(d) * 0.25).max(eave * 0.6);
                let upper = ring(w - delta, d - delta, knee);
                for n in 0..4 {
                    let k = (n + 1) % 4;
                    shell.plane(b, [base[n], base[k], upper[k], upper[n]]);
                }
                base = upper;
                delta
            } else {
                0.
            };
            let ridge = ridge * (d - inset) / d;
            let cap = (d - inset).min(w - inset);
            let rx = w - inset - cap;
            let rz = d - inset - cap;
            let upper = ring(rx, rz, h).map(|p| p + Vec3::Z * ridge * (cap / (d - inset)));
            for n in 0..4 {
                let k = (n + 1) % 4;
                shell.plane(b, [base[n], base[k], upper[k], upper[n]]);
            }
        }
        shape => {
            let profile: Vec<_> = match shape {
                RoofShape::Shed => vec![(-d, h), (d, t)],
                RoofShape::Gambrel => vec![
                    (-d, t),
                    (-d + (ridge + d) * 0.32, knee),
                    (ridge, h),
                    (d - (d - ridge) * 0.32, knee),
                    (d, t),
                ],
                _ => vec![(-d, t), (ridge, h), (d, t)],
            };
            for segment in profile.windows(2) {
                let [(z1, h1), (z2, h2)] = [segment[0], segment[1]];
                shell.plane(
                    b,
                    [
                        vec3(-w, h1, z1),
                        vec3(w, h1, z1),
                        vec3(w, h2, z2),
                        vec3(-w, h2, z2),
                    ],
                );
                for side in [-1., 1.] {
                    let x = side * (w - eave);
                    let mut gable = [
                        vec3(x, 0., z1),
                        vec3(x, h1 - t, z1),
                        vec3(x, h2 - t, z2),
                        vec3(x, 0., z2),
                    ];
                    if side < 0. {
                        gable.reverse();
                    }
                    b.quad(gable, PLASTER);
                }
            }
            if shape == RoofShape::Shed {
                let x = w - eave;
                let z = -d + eave;
                let y = (h - t) * (1. - eave / (2. * d));
                b.quad(
                    [
                        vec3(-x, 0., z),
                        vec3(-x, y, z),
                        vec3(x, y, z),
                        vec3(x, 0., z),
                    ],
                    PLASTER,
                );
            }
        }
    }
}
