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
