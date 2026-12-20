//! Sewn cushions in local metre coordinates. Cross sections follow the rim
//! from the centre of one face, over the seam and back to the other face.
use super::*;
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy, Debug)]
pub(super) enum Pad {
    Seat,
    Back,
    Throw,
    Pillow,
}

// Radius as a fraction of the outline and height as a fraction of the fill.
// The small return on a seat is a welt just below the top edge.
const FIRM: &[[f32; 2]] = &[
    [0., 1.],
    [0.55, 0.986],
    [0.82, 0.943],
    [0.922, 0.857],
    [0.965, 0.700],
    [0.972, 0.596],
    [0.988, 0.56],
    [0.989, 0.489],
    [0.977, 0.448],
    [0.991, 0.235],
    [1., 0.],
];
const LOOSE: &[[f32; 2]] = &[
    [0., 1.],
    [0.33, 0.965],
    [0.57, 0.854],
    [0.76, 0.679],
    [0.88, 0.477],
    [0.952, 0.242],
    [0.974, 0.08],
    [0.994, 0.042],
    [1., 0.],
];

fn rim(half: Vec2, loose: bool) -> Vec<Vec2> {
    let radius = half.min_element() * if loose { 0.146 } else { 0.205 };
    let core = half - Vec2::splat(radius);
    let divisions = if loose { 6 } else { 3 };
    let mut pts = Vec::new();
    let corners = [Vec2::ONE, vec2(-1., 1.), -Vec2::ONE, vec2(1., -1.)];
    for (n, &sign) in corners.iter().enumerate() {
        let center = core * sign;
        for i in 0..=2 {
            let angle = (n as f32 + i as f32 * 0.5) * FRAC_PI_2;
            let (s, c) = angle.sin_cos();
            pts.push(center + vec2(c, s) * radius);
        }
        let start = *pts.last().unwrap();
        let delta = core * (corners[(n + 1) % 4] - sign);
        for i in 1..divisions {
            pts.push(start + delta * (i as f32 / divisions as f32));
        }
    }
    pts
}

#[derive(Clone, Copy)]
struct Sample {
    pos: Vec3,
    normal: Vec3,
    tint: f32,
}

impl Pad {
    fn sample(self, p: Vec2, half: Vec3, profile: [f32; 2], phase: f32) -> Sample {
        let [r, z] = profile;
        let q = p / half.truncate();
        let corner = (q.x * q.y).abs();
        // Pulling deep folds into a thin side can reverse a triangle when
        // users stretch the depth independently. Limit relief in metres.
        let relief = (half.truncate().min_element() * 0.48 / half.z).min(1.);
        let mut xy = p * r;
        let mut t = z;
        let mut tint = 1.;
        match self {
            Self::Seat | Self::Back => {
                // Small compression at the corners and at the stitched edge.
                let seam = (1. - ((z.abs() - 0.45) * 9.).abs()).max(0.);
                t *= 1. - 0.115 * corner * r * r * relief;
                tint -= 0.145 * seam;
                if matches!(self, Self::Back) {
                    let u = q.x * r;
                    let v = q.y * r;
                    // The rear of the cushion bears against the fixed back.
                    t -= 0.10 * relief * (1. - u * u) * (1. - v * v) * v;
                    xy.x *= 1. - 0.016 * v * v;
                }
            }
            Self::Pillow | Self::Throw => {
                // The fabric pulls in between corners. Wrinkles run in from
                // the perimeter and fade towards the crown of the cushion.
                let strain = 0.073 * (1. - corner) * r * r;
                xy *= 1. - strain;
                let fold = (q.x * 13. + q.y * 15. + phase + 1.4 * r).sin();
                let side = (q.x * 6. - q.y * 9. + phase).sin();
                t *= 1. - 0.50 * corner * r * relief;
                t += relief * r * r * (0.058 * fold + 0.087 * side * corner);
                tint -= if z.abs() < 0.09 { 0.12 } else { 0. };
            }
        }
        Sample {
            pos: xy.extend(t * half.z),
            normal: Vec3::ZERO,
            tint,
        }
    }
}

impl Builder<'_> {
    pub(super) fn pad(&mut self, kind: Pad, at: Vec3, size: Vec3, c: Paint, angles: [f32; 2]) {
        let [tilt, roll] = angles;
        if self.distant {
            self.cushion(at, size, 0.05, c, tilt, roll);
            return;
        }
        let flat = matches!(kind, Pad::Seat | Pad::Pillow);
        let loose = matches!(kind, Pad::Pillow | Pad::Throw);
        let half = if flat {
            vec3(size.x, size.z, size.y)
        } else {
            size
        } * 0.5;
        let rot = Mat3::from_rotation_z(roll)
            * Mat3::from_rotation_x(tilt - if flat { FRAC_PI_2 } else { 0. });
        let phase = at.x * 17. + at.z * 3.2;
        let profile = if loose { LOOSE } else { FIRM };
        let shape = rim(half.truncate(), loose);
        let n = shape.len();
        let last = 2 * (profile.len() - 1);
        let mut samples = Vec::with_capacity(n * (last + 1));
        for &[r, z] in profile {
            for &p in &shape {
                samples.push(kind.sample(p, half, [r, z], phase));
            }
        }
        for &[r, z] in profile[..profile.len() - 1].iter().rev() {
            for &p in &shape {
                samples.push(kind.sample(p, half, [r, -z], phase));
            }
        }
        for ring in 0..=last {
            for k in 0..n {
                let base = ring * n;
                let normal = if ring == 0 {
                    Vec3::Z
                } else if ring == last {
                    -Vec3::Z
                } else {
                    let axis =
                        |a: usize, b: usize| (samples[b].pos - samples[a].pos).normalize_or_zero();
                    let i = base + k;
                    let radial = axis(i - n, i) + axis(i, i + n);
                    let along = axis(base + (k + n - 1) % n, i) + axis(i, base + (k + 1) % n);
                    radial.cross(along).normalize_or_zero()
                };
                samples[base + k].normal = normal;
            }
        }
        let mut face = |idx: [usize; 3]| {
            let tri = idx.map(|i| samples[i]);
            let points = tri.map(|s| at + rot * s.pos);
            let uv = tri.map(|s| {
                let edge = s.pos.truncate() / half.truncate();
                // Unroll a little of the side onto the face so the weave
                // remains visible around the convex front of the pad.
                s.pos.truncate() + edge * (half.z - s.pos.z.abs()) * 0.65
            });
            self.tri_uv(points, tri[0].normal, c, uv);
            for (dst, s) in self
                .part
                .vertices
                .last_chunk_mut::<3>()
                .unwrap()
                .iter_mut()
                .zip(tri)
            {
                dst.normal = self.rotation * rot * s.normal;
                dst.color = shade(c, s.tint);
            }
        };
        for ring in 0..last {
            for k in 0..n {
                let a = ring * n + k;
                let b = ring * n + (k + 1) % n;
                if ring + 1 < last {
                    face([a, a + n, b + n]);
                }
                if ring > 0 {
                    face([a, b + n, b]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn shells_share_seams_and_keep_normals_facing_out() {
        for kind in [Pad::Seat, Pad::Back, Pad::Throw, Pad::Pillow] {
            for (trial, size) in [
                vec3(0.39, 0.44, 0.17),
                vec3(0.86, 0.12, 0.6),
                vec3(0.08, 0.82, 0.25),
                vec3(1.2, 0.16, 0.04),
                vec3(0.45, 0.66, 0.3),
                vec3(0.18, 0.30, 1.1),
            ]
            .into_iter()
            .enumerate()
            {
                let mut part = Part::new(1, &Surface::new([141; 3], Finish::Linen));
                let mut b = Builder::new(&mut part, vec3(1., 0.5, -1.), 0.62);
                b.pad(
                    kind,
                    Vec3::new(0.155 - trial as f32 * 0.066, 0.605, 0.43),
                    size,
                    [160, 86, 62],
                    [-0.13, 0.90],
                );
                let mut edges = BTreeMap::new();
                for (idx, tri) in part.vertices.chunks_exact(3).enumerate() {
                    let a = tri[0].position;
                    let face = (tri[1].position - a).cross(tri[2].position - a).normalize();
                    let mean = (tri[0].normal + tri[1].normal + tri[2].normal).normalize();
                    assert!(
                        face.dot(mean) > 0.0,
                        "Inconsistent winding {kind:?} {idx} {size} {face} {mean}"
                    );
                    for j in 0..3 {
                        let p = tri[j];
                        assert!(
                            p.normal.is_normalized() && p.uv.is_finite() && p.position.is_finite()
                        );
                        let a = p.position.to_array().map(f32::to_bits);
                        let b = tri[(j + 1) % 3].position.to_array().map(f32::to_bits);
                        assert_ne!(a, b);
                        let count = edges.entry((a.min(b), a.max(b))).or_insert([0; 2]);
                        count[usize::from(a < b)] += 1;
                    }
                }
                assert!(
                    edges.values().all(|v| *v == [1, 1]),
                    "Open seam or overlapping faces"
                );
            }
        }
    }
}
