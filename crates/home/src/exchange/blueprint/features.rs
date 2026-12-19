//! Shared by the editor and the offline trainer. Measure in the local
//! coordinates of each candidate, so a turned page gives the same inputs.
use super::*;

pub const INPUTS: usize = 16;
pub const UNITS: usize = 10;
pub type Features = [f32; INPUTS];
#[derive(Clone, Debug)]
pub struct Network {
    pub hidden: [[f32; INPUTS + 1]; UNITS],
    pub output: [[f32; UNITS + 1]; 3],
}

impl Network {
    pub fn predict(&self, x: &Features) -> ([f32; UNITS], [f32; 3]) {
        let hidden = self
            .hidden
            .each_ref()
            .map(|w| (w[INPUTS] + w.iter().zip(x).map(|(a, b)| a * b).sum::<f32>()).tanh());
        let logits = self
            .output
            .each_ref()
            .map(|w| w[UNITS] + w.iter().zip(hidden).map(|(a, b)| a * b).sum::<f32>());
        let max = logits.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let e = logits.map(|v| (v - max).exp());
        let sum = e.iter().sum::<f32>();
        (hidden, e.map(|p| p / sum))
    }
}

pub struct Page<'a> {
    pub gray: &'a GrayImage,
    pub scale: f64,
    pub origin: Point,
}

impl Page<'_> {
    pub(super) fn ink(&self, p: Point) -> f32 {
        let loc = (p - self.origin) / self.scale;
        if loc.x < 0.
            || loc.y < 0.
            || loc.x >= self.gray.width() as f64
            || loc.y >= self.gray.height() as f64
        {
            return 0.;
        }
        1. - self.gray[(loc.x as u32, loc.y as u32)][0] as f32 / 255.
    }

    /// Maximum contrast of a narrow pen stroke relative to the paper or
    /// solid object either side. An uninterrupted fill isn't a hinge arc.
    fn ridge(&self, p: Point, n: Point, span: f64) -> f32 {
        let reach = (self.scale * 2.7).max(span + 10.);
        let outer = (self.ink(p + n * reach) + self.ink(p - n * reach)) * 0.5;
        let mut mid = self.ink(p);
        for k in [0.35, 0.7, 1.] {
            let d = n * (span * k);
            mid = mid.max(self.ink(p + d)).max(self.ink(p - d));
        }
        (mid - outer).max(0.)
    }

    /// Read the centre rail, outer rails, jambs and the four possible
    /// swing quadrants. Keep continuous values for pale ink on a dark scan.
    pub fn symbol(&self, a: Point, b: Point, weight: f64) -> (Features, Option<DoorSwing>) {
        let len = a.distance(b);
        let u = (b - a).normalize_or_zero();
        let n = u.perp();
        let band = (self.scale * 1.6).clamp(10., 34.);
        let mut center = [0_f32; 32];
        let mut outside = [0_f32; 32];
        let mut contrast = [0_f32; 32];
        let mut rows = [0_f32; 17];
        for i in 0..32 {
            let p = a.lerp(b, 0.08 + 0.84 * (i as f64 + 0.5) / 32.);
            let mut palest = 1_f32;
            for (k, row) in rows.iter_mut().enumerate() {
                let v = self.ink(p + n * ((k as f64 - 8.) * weight / 14.));
                *row += v / 32.;
                if (4..=12).contains(&k) {
                    center[i] = center[i].max(v);
                } else {
                    outside[i] = outside[i].max(v);
                }
                palest = palest.min(v);
            }
            contrast[i] = (center[i] - palest).max(0.);
        }
        let mut arc = [0_f32; 2];
        let mut leaf = [0_f32; 2];
        let mut swing = None;
        let mut strongest = 0.28;
        for sign in [-1., 1.] {
            let mut paired = [0_f32; 2];
            for (end, (o, dir)) in [(a, u), (b, -u)].into_iter().enumerate() {
                // Thin frames, drawn jambs and broad casings all shorten the
                // radius of the arc measured from the wall opening.
                for inset in [0., 20., 42., 64.] {
                    let origin = o + dir * inset;
                    let clear = len - inset * 2.;
                    for (idx, radius) in [clear, clear * 0.5].into_iter().enumerate() {
                        let mut line = 0_f32;
                        for k in 0..24 {
                            let t = (k as f64 + 0.5) / 24.;
                            let p = origin + n * (sign * (radius * (0.2 + 0.71 * t)));
                            line += self.ridge(p, u, band) / 24.;
                        }
                        leaf[idx] = leaf[idx].max(line);
                        for shift in [-0.5, 0., 0.5] {
                            let mut turn = 0_f32;
                            let pivot = origin + n * (weight * shift);
                            for k in 0..24 {
                                let t = 0.15 + 1.27 * (k as f64 + 0.5) / 24.;
                                let radial = dir * t.cos() + n * (sign * t.sin());
                                turn += self.ridge(pivot + radial * radius, radial, band) / 24.;
                            }
                            arc[idx] = arc[idx].max(turn);
                            let score = turn + 0.55 * line;
                            if idx == 0 && score > strongest && (turn > 0.15 || line > 0.53) {
                                strongest = score;
                                swing = Some(DoorSwing {
                                    flip: sign < 0.,
                                    right: end == 1,
                                    double: false,
                                });
                            } else if idx == 1 {
                                paired[end] = paired[end].max(score);
                            }
                        }
                    }
                }
            }
            let both = 1.30 * paired[0].min(paired[1]);
            if both > strongest && both > 0.34 {
                strongest = both;
                swing = Some(DoorSwing {
                    flip: sign < 0.,
                    right: false,
                    double: true,
                });
            }
        }
        let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
        let peak = |x: &[f32]| x.iter().copied().fold(0., f32::max);
        for data in [&mut center, &mut outside, &mut contrast] {
            data.sort_unstable_by(f32::total_cmp);
        }
        (
            [
                (len / 3200.) as f32,
                (len <= 1150.) as u8 as f32,
                (weight / 500.) as f32,
                mean(&center),
                center[4],
                center[28],
                mean(&outside),
                outside[4],
                mean(&contrast),
                contrast[4],
                peak(&rows[4..=12]),
                mean(&rows),
                arc[0],
                arc[1],
                leaf[0],
                leaf[1],
            ],
            swing,
        )
    }
}

struct Stroke {
    a: Point,
    b: Point,
    width: f64,
    length: f64,
    solid: f64,
    cuts: usize,
    dark: f32,
    sides: [f32; 2],
    uniform: f32,
    fill: f32,
}

impl Page<'_> {
    fn stroke(&self, command: &Command) -> Stroke {
        let Command::AddWall {
            a,
            b,
            thickness,
            openings,
        } = command
        else {
            unreachable!()
        };
        let width = thickness.unwrap_or(20.);
        let length = a.distance(*b);
        let solid = length - openings.iter().map(|c| c.width).sum::<f64>();
        let axis = (*b - *a).normalize_or_zero();
        let n = axis.perp();
        let mut dark = [0_f32; 32];
        let mut fill = 0.;
        let mut sides = [0_f32; 2];
        for (i, d) in dark.iter_mut().enumerate() {
            let mut t = (i as f64 + 0.5) * solid / 32.;
            for c in openings {
                if c.offset - c.width / 2. <= t {
                    t += c.width;
                }
            }
            let p = *a + axis * t;
            for k in -7..=7 {
                let v = self.ink(p + n * (width * k as f64 / 14.));
                *d = d.max(v);
                if (-4..=4).contains(&k) {
                    fill += v / (9. * 32.);
                }
            }
            for (side, sign) in sides.iter_mut().zip([-1., 1.]) {
                let loc = p + n * ((width / 2. + self.scale.max(15.) * 2.) * sign);
                *side += self.ink(loc) / 32.;
            }
        }
        dark.sort_unstable_by(f32::total_cmp);
        sides.sort_by(f32::total_cmp);
        Stroke {
            a: *a,
            b: *b,
            width,
            length,
            solid,
            cuts: openings.len(),
            dark: dark[16],
            sides,
            uniform: 1. - (dark[27] - dark[4]),
            fill,
        }
    }

    /// Score context across the entire page, including joins, the length of
    /// connected strokes and common wall weights. A dimension line can be
    /// longer than the entire building while being much thinner than a wall.
    pub fn lines(&self, commands: &[Command]) -> Vec<Features> {
        let strokes = commands.iter().map(|c| self.stroke(c)).collect::<Vec<_>>();
        let mut total = 0.;
        let mut strongest = 0_f32;
        for stroke in &strokes {
            total += stroke.solid;
            strongest = strongest.max(stroke.dark);
        }
        let common = |s: &Stroke| {
            strokes
                .iter()
                .filter(|v| (v.width - s.width).abs() <= (s.width * 0.23).max(self.scale * 1.6))
                .map(|v| v.solid)
                .sum::<f64>()
                / total.max(1.)
        };
        let frequencies = strokes.iter().map(&common).collect::<Vec<_>>();
        let highest = frequencies.iter().copied().fold(0., f64::max).max(0.001);
        let saturation = |x: f64| x.clamp(0., 1.) as f32;
        strokes
            .iter()
            .zip(frequencies)
            .map(|(s, freq)| {
                let mut joins = [false; 2];
                let mut long = [0_f64; 2];
                let mut branches = 0;
                let unit = (s.b - s.a).normalize_or_zero();
                let mut doubled = false;
                for other in &strokes {
                    if std::ptr::eq(other, s) {
                        continue;
                    }
                    let axis = (other.b - other.a).normalize_or_zero();
                    let near = |p: Point, o: &Stroke, u: Point| {
                        let t = (p - o.a).dot(u).clamp(0., o.length);
                        (o.a + u * t).distance(p) < (o.width * 0.55 + 35.).max(95.)
                    };
                    if unit.perp_dot(axis).abs() < 0.2 {
                        if other.length >= s.length * 0.93
                            && other.width > s.width * 1.3
                            && near(s.a, other, axis)
                            && near(s.b, other, axis)
                        {
                            doubled = true;
                        }
                        continue;
                    }
                    for (k, p) in [s.a, s.b].into_iter().enumerate() {
                        if near(p, other, axis) {
                            joins[k] = true;
                            long[k] = long[k].max(other.length);
                        }
                    }
                    if near(other.a, s, unit) || near(other.b, s, unit) {
                        branches += 1;
                    }
                }
                [
                    saturation(s.length / 5500.),
                    saturation(s.width / 450.),
                    saturation(s.length / s.width / 30.),
                    saturation(s.cuts as f64),
                    saturation(s.solid / s.length),
                    s.dark,
                    s.dark / strongest.max(0.01),
                    s.fill,
                    s.sides[0],
                    s.sides[1],
                    s.uniform,
                    saturation(freq / highest),
                    (joins[0] as u8 + joins[1] as u8) as f32 / 2.,
                    saturation((long[0] + long[1]) / 9000.),
                    saturation(branches as f64 / 4.),
                    doubled as u8 as f32,
                ]
            })
            .collect()
    }
}
