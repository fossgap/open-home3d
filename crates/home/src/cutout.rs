//! The wall, both architectural projections and material takeoff share
//! a measured polygon. Its X axis runs along the wall and Y is height.
use crate::*;
use kurbo::{BezPath, PathEl};

const MAX_POINTS: usize = 256;

pub(crate) fn valid_profile(points: &[Point]) -> bool {
    points.is_empty()
        || ((3..=MAX_POINTS).contains(&points.len())
            && points
                .iter()
                .all(|p| p.min_element() >= 0. && p.max_element() <= 1. && p.is_finite())
            && simple_polygon(&points.iter().map(|p| p * 10000.).collect::<Vec<_>>()))
}

/// Normalised SVG source paths are small. Reject huge or unbounded numbers
/// before arc conversion, then check every control point before flattening.
pub(crate) fn parse(text: &str) -> Result<Vec<Point>> {
    let invalid = "Unsupported opening outline.";
    if text.len() > 4096
        || !text.is_ascii()
        || text.contains(['e', 'E'])
        || text
            .split(|c: char| !c.is_ascii_digit())
            .any(|n| n.len() > 20)
    {
        return Err(invalid.into());
    }
    let path = BezPath::from_svg(text).map_err(|_| invalid)?;
    let inside = |p: kurbo::Point| p.x.abs() <= 5. && p.y.abs() <= 5.;
    if path.elements().len() > MAX_POINTS
        || !path.iter().all(|e| match e {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => inside(p),
            PathEl::QuadTo(a, b) => inside(a) && inside(b),
            PathEl::CurveTo(a, b, c) => inside(a) && inside(b) && inside(c),
            PathEl::ClosePath => true,
        })
    {
        return Err(invalid.into());
    }
    let mut points = vec![];
    let mut valid = true;
    kurbo::flatten(path.iter(), 0.00055, |e| {
        if points.len() > MAX_POINTS {
            valid = false;
            return;
        }
        match e {
            PathEl::MoveTo(_) if !points.is_empty() => valid = false,
            PathEl::MoveTo(p) | PathEl::LineTo(p) => {
                let q = pt(p.x, p.y);
                valid &= q.min_element() >= -0.01 && q.max_element() <= 1.01;
                let q = q.clamp(Point::ZERO, Point::ONE);
                if points.last().is_none_or(|v: &Point| v.distance(q) > 0.0001) {
                    points.push(q)
                }
            }
            PathEl::ClosePath => {}
            _ => valid = false,
        }
    });
    if points.len() > 1 && points[0].distance(*points.last().unwrap()) < 0.0001 {
        points.pop();
    }
    if !valid || points.len() < 3 || !valid_profile(&points) {
        return Err(invalid.into());
    }
    if (signed_area(&points).abs() - 1.).abs() < 1e-7 {
        points.clear()
    }
    Ok(points)
}

impl WallMount {
    pub(crate) fn read_profile(
        &mut self,
        name: &str,
        path: Option<&str>,
        warnings: &mut Vec<String>,
    ) {
        if let Some(path) = path {
            match parse(path){
                Ok(shape)=>self.profile=shape,
                Err(_)=>warnings.push(format!("{name} · Used a rectangular opening because the cutout outline was unsupported.")),
            }
        }
    }
}

impl Opening {
    /// Empty outlines are ordinary rectangular openings.
    pub fn outline(&self) -> Vec<Point> {
        let Some(m) = self.original() else {
            return vec![];
        };
        let mirror = m.mirrored ^ self.joinery.right;
        m.profile
            .iter()
            .map(|p| {
                pt(
                    self.offset + (p.x - 0.5) * self.width * if mirror { -1. } else { 1. },
                    self.sill + (1. - p.y) * self.height,
                )
            })
            .collect()
    }
    pub fn area(&self) -> f64 {
        let outline = self.outline();
        if outline.is_empty() {
            self.width * self.height
        } else {
            signed_area(&outline).abs()
        }
    }
    pub(crate) fn permits(&self, at: f64, radius: f64) -> bool {
        if !self.walkable() || (at - self.offset).abs() + radius > self.width * 0.5 {
            return false;
        }
        let outline = self.outline();
        if outline.is_empty() {
            return true;
        }
        // A shoulder or head must clear the shaped jamb, including peaks
        // inside the visitor's span, not just the centre of the passage.
        let l = at - radius;
        let r = at + radius;
        let mut cuts = vec![l, r];
        cuts.extend(outline.iter().map(|p| p.x).filter(|x| *x > l && *x < r));
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 0.0001);
        cuts.windows(2).all(|pair| {
            bands(&outline, pair[0], pair[1])
                .chunks_exact(2)
                .any(|hole| {
                    hole[0][0].max(hole[0][1]) <= 35. && hole[1][0].min(hole[1][1]) >= 1800.
                })
        })
    }
}

/// X coordinates of vertices subdivide the profile so that edge order is
/// constant across each strip. Adjacent pairs bound one cut, even in a
/// concave profile with more than two crossings.
pub(crate) fn bands(points: &[Point], left: f64, right: f64) -> Vec<[f64; 2]> {
    let center = (left + right) * 0.5;
    let mut hits = vec![];
    for (a, b) in edges(points) {
        if (a.x <= center) == (b.x <= center) {
            continue;
        }
        hits.push([left, right].map(|x| {
            let t = ((x - a.x) / (b.x - a.x)).clamp(0., 1.);
            a.y + (b.y - a.y) * t
        }));
    }
    hits.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
    hits
}
