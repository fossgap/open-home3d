//! The treads meet exactly along radial lines. Mesh only their exposed
//! faces so adjoining sectors do not leave seams during ray tracing.
use super::*;

pub(super) fn treads(b: &mut Builder, item: &Item, path: &StairPath, rise: f32, cap: f32) {
    let curve = path.spiral().unwrap();
    let open = item.stair_options().open_risers;
    let c = item.surface.color;
    let (wood, trim, body) = (shade(c, 1.08), shade(c, 0.93), shade(c, 0.79));
    let up = Vec3::Y;
    let stations = curve.divisions(path.steps);
    let edges = if path.profile.turn > 0 {
        [1., 0.]
    } else {
        [0., 1.]
    };
    let across = |t| edges.map(|r| xyz(curve.at(t, r), 0.));
    let mut previous = 0;
    for interval in stations.windows(2) {
        let (s, t) = (interval[0], interval[1]);
        let step = (path.steps as f64 * ((s + t) * 0.5)) as usize + 1;
        let [a, d] = across(s);
        let [z, q] = across(t);
        let top = up * (rise * step as f32);
        let joint = top - up * cap;
        let base = if open { joint } else { Vec3::ZERO };
        b.quad([a + top, d + top, q + top, z + top], wood);
        b.quad([a + base, z + base, q + base, d + base], body);
        for (u, v) in [(a, z), (q, d)] {
            b.quad([u + joint, u + top, v + top, v + joint], trim);
            if !open {
                b.quad([u, u + joint, v + joint, v], body);
            }
        }
        // The back of a closed tread only appears at the upper landing.
        if step != previous {
            b.quad([d + joint, d + top, a + top, a + joint], trim);
            if !open {
                let lower = up * (previous as f32 * rise);
                b.quad([d + lower, d + joint, a + joint, a + lower], body);
            }
        }
        if t == 1. || (open && (t * path.steps as f64 - step as f64).abs() < 1e-8) {
            b.quad([z + base, z + top, q + top, q + base], trim);
        }
        previous = step;
    }
    if open {
        // Two curved stringers meet the underside of every tread at its back.
        for r in [0.13, 0.87] {
            let at =
                |t| xyz(curve.at(t, r), 0.) + up * ((t * item.height * 0.001) as f32 - cap).max(0.);
            let mut last = at(0.);
            for &t in stations.iter().skip(1) {
                let next = at(t);
                b.rod(last, next, 0.045_f32.min(cap * 1.1), METAL);
                last = next;
            }
        }
    }
}

impl Rail {
    /// Continuous helical rails. Posts land on the horizontal tread rather
    /// than stopping short at the interpolated height of the camera path.
    pub(super) fn spiral(&self, b: &mut Builder, path: &StairPath, height: f64) {
        if self.style == Railing::None {
            return;
        }
        let curve = path.spiral().unwrap();
        let ht = self.height;
        let up = Vec3::Y * ht;
        let guard = height == 0.;
        let pad = (28. / path.width).min(0.16);
        let base = |t, r| xyz(curve.at(t, r), t * height);
        for r in if guard { [0., 1.] } else { [pad, 1. - pad] } {
            let length: f32 = (0..24)
                .map(|k| base(k as f64 / 24., r).distance(base((k + 1) as f64 / 24., r)))
                .sum();
            let n = (length / self.spacing).ceil().clamp(16., 160.) as usize;
            let post_interval = (0.8 / self.spacing).ceil() as usize;
            let mut prior = base(0., r);
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let next = base(t, r);
                let strong = k % post_interval == 0 || k == n;
                if strong || (self.style == Railing::Spindles && !b.distant) {
                    let step = ((t * path.steps as f64).ceil().max(1.)) / path.steps as f64;
                    let foot = xyz(curve.at(t, r), step * height);
                    b.rod(foot, next + up, if strong { 0.019 } else { 0.009 }, METAL);
                }
                if k > 0 {
                    let gap = (next - prior).normalize_or_zero() * 0.004;
                    b.rod(prior + up - gap, next + up + gap, 0.026, self.top);
                    match self.style {
                        Railing::Horizontal => {
                            for j in 1..=4 {
                                let dy = up * (j as f32 * 0.20);
                                b.rod(prior + dy - gap, next + dy + gap, 0.009, METAL);
                            }
                        }
                        Railing::Panels => {
                            let off = Vec3::Y.cross(next - prior).normalize_or_zero() * 0.012;
                            let corners = [prior - off, next - off, next + off, prior + off];
                            b.prism(
                                std::array::from_fn(|i| {
                                    corners[i % 4] + if i < 4 { up * 0.12 } else { up * 0.9 }
                                }),
                                tint(self.top, [229, 226, 217], 0.35),
                            );
                        }
                        _ => {}
                    }
                }
                prior = next;
            }
        }
        if guard {
            self.build(b, base(0., 0.), base(0., 1.));
        }
    }
}
