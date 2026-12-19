use super::*;

/// A run's first and last points are the centres of its short edges.
/// Counts are cumulative so that the last tread ends at the exact rise.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub start: Point,
    pub end: Point,
    pub first: usize,
    pub count: usize,
}
impl Run {
    pub fn dir(self) -> Point {
        (self.end - self.start).normalize_or_zero()
    }
    pub fn side(self) -> Point {
        self.dir().perp()
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Path {
    pub runs: Vec<Run>,
    pub steps: usize,
    pub width: f64,
    pub landing: Option<(Point, Point)>,
    pub outline: Vec<Point>,
    /// Upper perimeter, starting on one side of the exit and ending on the other.
    pub guards: Vec<Point>,
    pub profile: step::Profile,
}
impl Path {
    pub fn new(item: &Item) -> Self {
        let opt = item.stair_options();
        let w = item.width * 0.5;
        let d = item.depth * 0.5;
        let turn = opt.layout.profile();
        let reflect = |x: f64, y: f64| pt(if turn < 0 { -x } else { x }, y);
        let steps = opt.count(item.height);
        let width = opt.run_width(item.width, item.depth);
        let a = reflect(-w, -d);
        let b = reflect(w, -d);
        let c = reflect(w, d);
        let e = reflect(-w, d);
        let mut profile = step::Profile {
            w: w * 0.001,
            d: d * 0.001,
            turn,
            width: width * 0.001,
            rest: 0.,
        };
        if opt.layout.spiral() {
            profile.rest = 1. - width / w.min(d);
            return Spiral::from(profile).unwrap().path(profile, width, steps);
        }
        if turn == 0 {
            return Self {
                runs: vec![Run {
                    start: pt(0., d),
                    end: pt(0., -d),
                    first: 0,
                    count: steps,
                }],
                steps,
                width,
                landing: None,
                outline: vec![a, b, c, e],
                guards: vec![a, e, c, b],
                profile,
            };
        }
        let quarter = opt.layout.quarter();
        let x = width * 0.5 - w;
        let y = width - d;
        let l1 = 2. * d - width;
        let l2 = if quarter { 2. * w - width } else { l1 };
        let lower = ((steps as f64 * l1 / (l1 + l2)).round() as usize).clamp(1, steps - 1);
        profile.rest = lower as f64 / steps as f64;
        let first = Run {
            start: reflect(x, d),
            end: reflect(x, y),
            first: 0,
            count: lower,
        };
        let (start, end, landing, outline, guards) = if quarter {
            let z = width * 0.5 - d;
            let r = reflect(w, y);
            let l = reflect(width - w, y);
            let inner = reflect(width - w, d);
            (
                reflect(width - w, z),
                reflect(w, z),
                (reflect(x, z), pt(width, width)),
                vec![a, b, r, l, inner, e],
                vec![r, l, inner, e, a, b],
            )
        } else {
            (
                reflect(-x, y),
                reflect(-x, d),
                (pt(0., width * 0.5 - d), pt(2. * w, width)),
                vec![a, b, c, e],
                vec![pt(0., d), e, a, b, c],
            )
        };
        let second = Run {
            start,
            end,
            first: lower,
            count: steps - lower,
        };
        Self {
            runs: vec![first, second],
            steps,
            width,
            landing: Some(landing),
            outline,
            guards,
            profile,
        }
    }

    pub fn spiral(&self) -> Option<Spiral> {
        Spiral::from(self.profile)
    }

    pub fn rectangles(&self, center: Point, angle: f64) -> Vec<[Point; 4]> {
        if let Some(spiral) = self.spiral() {
            return spiral.rectangles(center, angle);
        }
        let world = |p| center + rotate(p, angle);
        let mut result: Vec<_> = self
            .runs
            .iter()
            .map(|r| {
                rectangle(
                    world((r.start + r.end) * 0.5),
                    pt(self.width, r.start.distance(r.end)),
                    angle + r.side().to_angle(),
                )
            })
            .collect();
        if let Some((middle, size)) = self.landing {
            result.push(rectangle(world(middle), size, angle));
        }
        result
    }
    pub fn rails(&self) -> Vec<[Point; 2]> {
        let mut result = Vec::new();
        for r in &self.runs {
            let side = r.side() * self.width * 0.5;
            for v in [-side, side] {
                result.push([r.start + v, r.end + v]);
            }
        }
        // On the landing only its two exposed outer edges are fenced.
        if let Some((mid, size)) = self.landing {
            let right = if self.profile.turn < 0 { -1. } else { 1. };
            let a = mid - pt(right * size.x, size.y) * 0.5;
            let b = mid + pt(right * size.x, -size.y) * 0.5;
            result.push([a, b]);
            result.push([a, a + Point::Y * size.y]);
            if self.profile.turn.abs() == 2 {
                result.push([b, b + Point::Y * size.y]);
            }
        }
        result
    }
}
