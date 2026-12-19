//! Shared, allocation-free navigation over measured stair treads.
//! Coordinates in metres relative to the imported piece.
use super::Landing;

#[derive(Clone, Copy)]
pub struct Trace<'a> {
    pub points: &'a [[f64; 3]],
    pub width: f64,
}

struct Nearest {
    progress: f64,
    end: Landing,
    distance2: f64,
}

impl Trace<'_> {
    fn nearest(self, [x, z]: [f64; 2]) -> Nearest {
        let mut hit = Nearest {
            progress: -1.,
            end: Landing::Outside,
            distance2: f64::INFINITY,
        };
        for (k, span) in self.points.windows(2).enumerate() {
            let [u, v, h] = span[0];
            let [a, b, y] = span[1];
            let (dx, dz) = (a - u, b - v);
            let d2 = dx * dx + dz * dz;
            if d2 < 1e-14 {
                continue;
            }
            let raw = ((x - u) * dx + (z - v) * dz) / d2;
            let t = raw.clamp(0., 1.);
            let (ex, ez) = (x - u - dx * t, z - v - dz * t);
            let distance2 = ex * ex + ez * ez;
            if distance2 >= hit.distance2 {
                continue;
            }
            let end = if k == 0 && raw < -1e-10 {
                Landing::Lower
            } else if k + 2 == self.points.len() && raw > 1. + 1e-10 {
                Landing::Upper
            } else {
                Landing::Outside
            };
            let progress = if end == Landing::Outside && distance2 <= 0.25 * self.width * self.width
            {
                h + (y - h) * t
            } else {
                -1.
            };
            hit = Nearest {
                progress,
                end,
                distance2,
            };
        }
        hit
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn distance2(self, at: [f64; 2]) -> f64 {
        self.nearest(at).distance2
    }
    pub fn progress(self, at: [f64; 2]) -> f64 {
        self.nearest(at).progress
    }
    pub fn landing(self, start: [f64; 2], end: [f64; 2], upstairs: bool) -> Landing {
        let from = self.nearest(start);
        let to = self.nearest(end);
        if to.progress < 0. {
            return if from.progress < 0. {
                Landing::Outside
            } else if to.end == Landing::Outside {
                Landing::Blocked
            } else {
                to.end
            };
        }
        // In a shared well the far gate of the next flight can extend
        // slightly past this floor's gate. Let solid floor and the actual
        // stair footprint decide clearance before reaching our own gate.
        if from.progress < 0. && (to.progress >= 0.5) != upstairs {
            return Landing::Outside;
        }
        let edge = 0.5 * self.width - 0.15;
        if edge <= 0. || to.distance2 > edge * edge {
            return Landing::Blocked;
        }
        if from.progress < 0.
            && from.end
                != if upstairs {
                    Landing::Upper
                } else {
                    Landing::Lower
                }
        {
            return Landing::Blocked;
        }
        if to.progress >= 0.5 {
            Landing::Upper
        } else {
            Landing::Lower
        }
    }
}
