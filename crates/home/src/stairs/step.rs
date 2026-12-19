//! Shared with the offline viewer via viewer/navigation.rs.
//! Flight coordinates are metres. Positive local y points to the entrance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Landing {
    Blocked = -1,
    Outside = 0,
    Lower = 1,
    Upper = 2,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub w: f64,
    pub d: f64,
    /// 0 straight, ±1 quarter turn, ±2 return. Negative turns reflect X.
    pub turn: i32,
    pub width: f64,
    pub rest: f64,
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
    pub fn landing(self, start: [f64; 2], end: [f64; 2], upstairs: bool) -> Landing {
        let from = self.progress(start);
        let to = self.progress(end);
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
