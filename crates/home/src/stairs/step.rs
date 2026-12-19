//! Shared with the offline viewer via viewer/navigation.rs.
//! Flight coordinates are metres. Positive local y points to the entrance.
#[path = "step/trace.rs"]
mod trace;
pub use trace::Trace;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Landing {
    Blocked = -1,
    Outside = 0,
    Lower = 1,
    Upper = 2,
    Beneath = 3,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub w: f64,
    pub d: f64,
    /// 0 straight, ±1 quarter turn, ±2 return, ±3 spiral. Negative turns reflect X.
    pub turn: i32,
    pub width: f64,
    /// Fractional landing height, or inner/outer radius ratio of a spiral.
    pub rest: f64,
}
/// atan(t) on the first octant. Fold again at pi/8 so the odd series
/// converges even at the diagonal. Keeping this math in core avoids any
/// JS imports or inconsistencies between the native and WebAssembly paths.
fn octant(t: f64) -> f64 {
    let high = t > core::f64::consts::SQRT_2 - 1.;
    let x = if high { (t - 1.) / (t + 1.) } else { t };
    let mut sum = 0.;
    for i in (0..10).rev() {
        sum = 1. / (2 * i + 1) as f64 - x * x * sum;
    }
    x * sum
        + if high {
            core::f64::consts::FRAC_PI_4
        } else {
            0.
        }
}

impl Profile {
    fn local(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [if self.turn < 0 { -x } else { x }, y]
    }
    /// Continuous camera height along each incline, constant on the landing.
    /// A negative value denotes solid floor outside the stair opening.
    pub fn progress(self, at: [f64; 2]) -> f64 {
        let [x, y] = self.local(at);
        let Self {
            w,
            d,
            turn,
            width,
            rest,
        } = self;
        if x.abs() > w || y.abs() > d {
            return -1.;
        }
        if turn == 0 {
            return (1. - y / d) * 0.5;
        }
        if turn.abs() == 3 {
            let (u, v) = (-x / w, -y / d);
            let r2 = u * u + v * v;
            if r2 < rest * rest - 1e-10 || r2 > 1. + 1e-10 || (u > 1e-10 && v < -1e-10) {
                return -1.;
            }
            use core::f64::consts::{FRAC_PI_2, PI};
            let (a, b) = (u.abs(), v.abs());
            let theta = if b <= a {
                octant(b / a)
            } else {
                FRAC_PI_2 - octant(a / b)
            };
            let angle = if v < -1e-10 {
                PI + theta
            } else if u < 0. {
                PI - theta
            } else {
                theta
            };
            return angle / (PI + FRAC_PI_2);
        }
        let corner = width - d;
        let left = width - w;
        if x <= left {
            return rest * ((d - y) / (2. * d - width)).clamp(0., 1.);
        }
        if turn.abs() == 1 {
            if y > corner {
                return -1.;
            }
            return rest + (1. - rest) * (x - left) / (2. * w - width);
        }
        rest + (1. - rest) * ((y - corner) / (2. * d - width)).clamp(0., 1.)
    }
    fn clear(self, at: [f64; 2]) -> bool {
        const R: f64 = 0.15;
        let Self {
            w, d, turn, width, ..
        } = self;
        let [x, y] = self.local(at);
        if turn == 0 {
            return x.abs() <= w - R;
        }
        if turn.abs() == 3 {
            let gap = R / w.min(d);
            let r2 = (x / w) * (x / w) + (y / d) * (y / d);
            let (inner, outer) = (self.rest + gap, 1. - gap);
            return r2 >= inner * inner && r2 <= outer * outer;
        }
        if x < -w + R || y < -d + R {
            return false;
        }
        if turn.abs() == 1 {
            return x <= width - w - R || y <= width - d - R;
        }
        x <= w - R && (x.abs() >= R || y <= width - d - R)
    }
    /// Determine which end is being crossed. A walker may enter and leave
    /// through the two ends only, even when approaching a rail obliquely.
    fn end(self, at: [f64; 2]) -> Landing {
        let Self {
            w, d, turn, width, ..
        } = self;
        let [x, y] = self.local(at);
        if turn.abs() == 3 {
            // Gate the gap by the nearer radial edge. A short step can
            // otherwise leave the well sideways near the smaller radius.
            let (u, v) = (-x / w, y / d);
            return if u >= self.rest && u <= 1. && v >= 0. && v < u {
                Landing::Lower
            } else if v >= self.rest && v <= 1. && u >= 0. && u < v {
                Landing::Upper
            } else {
                Landing::Blocked
            };
        }
        if y > d && (x + w - width * 0.5).abs() <= width * 0.5 {
            Landing::Lower
        } else if match turn.abs() {
            0 => y < -d && x.abs() <= w,
            1 => x > w && (y + d - width * 0.5).abs() <= width * 0.5,
            _ => y > d && (x - w + width * 0.5).abs() <= width * 0.5,
        } {
            Landing::Upper
        } else {
            Landing::Blocked
        }
    }
    pub fn landing(
        self,
        start: [f64; 2],
        end: [f64; 2],
        upstairs: bool,
        underpass: bool,
    ) -> Landing {
        let from = self.progress(start);
        let to = self.progress(end);
        // An arrival at the high half from the floor underneath must
        // never teleport onto a tread. Remain downstairs and check the
        // actual underside. Stop if walking into the lower half from here.
        if underpass && !upstairs {
            if from >= 0.5 {
                return if (0.0..0.5).contains(&to) {
                    Landing::Blocked
                } else {
                    Landing::Beneath
                };
            }
            if from < 0. && to >= 0.5 {
                return Landing::Beneath;
            }
        }
        if to < 0. {
            return if from < 0. {
                Landing::Outside
            } else {
                self.end(end)
            };
        }
        if !self.clear(end) {
            return Landing::Blocked;
        }
        if from < 0.
            && self.end(start)
                != if upstairs {
                    Landing::Upper
                } else {
                    Landing::Lower
                }
        {
            return Landing::Blocked;
        }
        if to >= 0.5 {
            Landing::Upper
        } else {
            Landing::Lower
        }
    }
}
