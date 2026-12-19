//! A three-quarter elliptical flight. The remaining quadrant is shared by
//! the lower entrance and upper exit. All measurements here are in mm.
use super::{path::Run, *};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spiral {
    radii: Point,
    inner: f64,
}

impl Spiral {
    pub fn from(profile: step::Profile) -> Option<Self> {
        (profile.turn.abs() == 3).then_some(Self {
            radii: pt(
                if profile.turn < 0 {
                    profile.w
                } else {
                    -profile.w
                },
                -profile.d,
            ) * 1000.,
            inner: profile.rest,
        })
    }

    /// The two outer edges at any point in the climb, from well to rim.
    pub fn at(self, t: f64, across: f64) -> Point {
        let v = match t {
            0. => Point::X,
            1. => -Point::Y,
            _ => Point::from_angle(t * 3. * std::f64::consts::FRAC_PI_2),
        };
        v * self.radii * (self.inner + (1. - self.inner) * across)
    }

    pub fn approach(self) -> Point {
        Point::Y
    }
    pub fn exit(self) -> Point {
        Point::X * self.radii.x.signum()
    }

    /// Use the same chord ends for meshing the sides of each tread and
    /// cutting the slab, including axes and the exact boundary of each riser.
    pub fn divisions(self, steps: usize) -> Vec<f64> {
        let mut ends: Vec<_> = (0..=48)
            .map(|k| k as f64 / 48.)
            .chain((1..steps).map(|k| k as f64 / steps as f64))
            .collect();
        ends.sort_unstable_by(f64::total_cmp);
        ends.dedup();
        ends
    }

    pub fn path(self, profile: step::Profile, width: f64, steps: usize) -> StairPath {
        let sections = self.divisions(steps);
        let guards: Vec<_> = sections
            .iter()
            .rev()
            .map(|&t| self.at(t, 1.))
            .chain(sections.iter().map(|&t| self.at(t, 0.)))
            .collect();
        let runs = (0..steps)
            .map(|k| Run {
                start: self.at(k as f64 / steps as f64, 0.5),
                end: self.at((k + 1) as f64 / steps as f64, 0.5),
                first: k,
                count: 1,
            })
            .collect();
        StairPath {
            runs,
            steps,
            width,
            landing: None,
            outline: guards.clone(),
            guards,
            profile,
        }
    }

    /// Oriented bounds for each small arc leave the landing quadrant and
    /// centre clear. This also handles stretched and rotated flights.
    pub fn rectangles(self, center: Point, angle: f64) -> Vec<[Point; 4]> {
        let world = Point::from_angle(angle);
        (0..48)
            .map(|k| {
                let at = |s: f64| (k as f64 + s) / 48.;
                let dir = self.at(at(0.5), 1.).normalize();
                let local = |v: Point| pt(v.dot(dir), v.dot(dir.perp()));
                let (mut lo, mut hi) =
                    (Point::splat(f64::INFINITY), Point::splat(f64::NEG_INFINITY));
                for s in [0., 0.5, 1.] {
                    for edge in [0., 1.] {
                        let p = local(self.at(at(s), edge));
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
                rectangle(
                    center + world.rotate(dir.rotate((lo + hi) * 0.5)),
                    hi - lo,
                    angle + dir.to_angle(),
                )
            })
            .collect()
    }
}
