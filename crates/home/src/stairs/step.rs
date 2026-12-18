//! Shared with the offline viewer via viewer/navigation.rs.
//! Flight coordinates are metres. Positive local y points downstairs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Landing {
    Blocked = -1,
    Outside = 0,
    Lower = 1,
    Upper = 2,
}

pub fn landing(
    start: [f64; 2],
    end: [f64; 2],
    half_width: f64,
    half_depth: f64,
    upstairs: bool,
) -> Landing {
    let inside = |[x, y]: [f64; 2]| x.abs() <= half_width && y.abs() <= half_depth;
    if inside(end) {
        let t = (1.0 - end[1] / half_depth) * 0.5;
        let accessible = if upstairs { t > 0.87 } else { t < 0.13 };
        if (!inside(start) && !accessible) || end[0].abs() > half_width - 0.15 {
            return Landing::Blocked;
        }
    } else if !inside(start) {
        return Landing::Outside;
    } else if end[1].abs() < half_depth {
        return Landing::Blocked;
    }
    if end[1] > 0.0 {
        Landing::Lower
    } else {
        Landing::Upper
    }
}
