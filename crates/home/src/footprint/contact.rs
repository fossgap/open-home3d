//! Shared with the no_std tour. All inputs use the same unit within a call.
/// Does a circular visitor overlap an axis-aligned ellipse? Expanding both
/// radii is inaccurate near the ends of a long ellipse. The closest point
/// satisfies q_i = p_i * a_i² / (a_i² + t), with q on the boundary.
pub fn ellipse(x: f64, y: f64, a: f64, b: f64, radius: f64) -> bool {
    let (x, y) = (x.abs(), y.abs());
    if x >= a + radius || y >= b + radius {
        return false;
    }
    if a == b {
        return x * x + y * y < (a + radius) * (a + radius);
    }
    let (aa, bb) = (a * a, b * b);
    if x * x / aa + y * y / bb <= 1. {
        return true;
    }
    let (xa, yb) = (x * a, y * b);
    let (mut lo, mut hi) = (0., xa + yb);
    for _ in 0..36 {
        let t = (lo + hi) * 0.5;
        let s = xa / (aa + t);
        let u = yb / (bb + t);
        if s * s + u * u > 1. { lo = t } else { hi = t }
    }
    let dx = x * hi / (aa + hi);
    let dy = y * hi / (bb + hi);
    dx * dx + dy * dy < radius * radius
}

/// Point-in-polygon plus the visitor radius at a slab edge. The native
/// editor and exported walkthrough feed the same ordered set of edges.
#[derive(Default)]
pub struct Void {
    inside: bool,
    near: bool,
}

impl Void {
    pub fn edge(&mut self, p: [f64; 2], a: [f64; 2], b: [f64; 2], radius: f64) {
        let [x, y] = p;
        let [u, v] = a;
        let [dx, dy] = [b[0] - u, b[1] - v];
        if (v > y) != (b[1] > y) && x < u + (y - v) * dx / dy {
            self.inside = !self.inside;
        }
        let length = dx * dx + dy * dy;
        let t = if length > 0. {
            (((x - u) * dx + (y - v) * dy) / length).clamp(0., 1.)
        } else {
            0.
        };
        let (rx, ry) = (x - u - dx * t, y - v - dy * t);
        self.near |= rx * rx + ry * ry < radius * radius;
    }
    pub fn blocks(&self) -> bool {
        self.inside || self.near
    }
}
