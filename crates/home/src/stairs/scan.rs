//! Recover a walking line from an original mesh. Its overall height often
//! includes a banister or newel much higher than the landing. The source
//! mesh, material assignments and authored opening remain untouched.
use super::*;
use crate::exchange::ModelVertex;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Plate {
    height: f64,
    center: Point,
    size: Point,
    area: f64,
}

/// Choose a repeated sequence of horizontal treads. Small horizontal faces
/// also occur at the underside of a nosing, on rails, or in a lift cage.
/// Prefer a long sequence and, for similar fits, the larger upper faces.
fn series(candidates: &[Plate]) -> Vec<Plate> {
    let mut best = vec![];
    let mut score = 0.;
    let plausible =
        |from: Plate, to: Plate| (75.0..=1800.).contains(&from.center.distance(to.center));
    for (n, &first) in candidates
        .iter()
        .enumerate()
        .take_while(|(_, p)| p.height <= 340.)
    {
        for &second in &candidates[n + 1..] {
            let rise = second.height - first.height;
            if rise > 310. {
                break;
            }
            if rise < 85. || !plausible(first, second) {
                continue;
            }
            let mut steps = vec![first, second];
            let mut prev = second;
            while steps.len() < 64 {
                let average = (prev.height - first.height) / (steps.len() - 1) as f64;
                let next = prev.height + average;
                let tolerance = average * 0.16;
                let start = candidates.partition_point(|p| p.height < next - tolerance);
                let Some(&v) = candidates[start..]
                    .iter()
                    .take_while(|p| p.height <= next + tolerance)
                    .filter(|&&p| plausible(prev, p))
                    .max_by(|a, b| {
                        let rating = |p: &Plate| {
                            p.area.min(400_000.) * (1. - 0.45 * (p.height - next).abs() / tolerance)
                        };
                        rating(a).total_cmp(&rating(b))
                    })
                else {
                    break;
                };
                steps.push(v);
                prev = v;
            }
            if steps.len() < 4 {
                continue;
            }
            let weight = steps
                .iter()
                .map(|p| p.area.min(400_000.) / 400_000.)
                .sum::<f64>()
                / steps.len() as f64;
            let fit = steps.len() as f64 + weight;
            if fit > score {
                score = fit;
                best = steps;
            }
        }
    }
    best
}

impl TreadSeries {
    pub(crate) fn valid(&self) -> bool {
        (4..=64).contains(&self.samples.len())
            && (0.001..=5.).contains(&self.width)
            && self
                .samples
                .iter()
                .all(|[x, y, h]| x.abs() <= 0.501 && y.abs() <= 0.501 && (0.0..=1.001).contains(h))
            && self
                .samples
                .windows(2)
                .all(|p| p[1][2] > p[0][2] && p[0][..2] != p[1][..2])
    }

    pub(crate) fn read(i: &Item, mesh: &[ModelVertex]) -> Option<Box<Self>> {
        let scale = glam::DVec3::new(i.width, i.height, i.depth);
        let mut bands = BTreeMap::new();
        for tri in mesh.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|idx| tri[idx].point.as_dvec3() * scale);
            let normal = (b - a).cross(c - a);
            if normal.y <= 0.5 || normal.y < normal.length() * 0.998 {
                continue;
            }
            let h = ((a.y + b.y + c.y) / 3.).round() as i32;
            if h < 60 {
                continue;
            }
            let (area, sum, lo, hi) = bands.entry(h).or_insert((
                0.,
                Point::ZERO,
                Point::splat(f64::INFINITY),
                Point::splat(f64::NEG_INFINITY),
            ));
            let weight = normal.y * 0.5;
            *area += weight;
            for v in [a, b, c] {
                let p = pt(v.x, v.z);
                *sum += p * (weight / 3.);
                *lo = lo.min(p);
                *hi = hi.max(p);
            }
            if bands.len() > 4096 {
                return None;
            }
        }
        let plates: Vec<_> = bands
            .into_iter()
            .filter(|(_, r)| r.0 >= 35_000.)
            .map(|(h, (area, sum, lo, hi))| Plate {
                height: h as f64,
                center: sum / area,
                size: hi - lo,
                area,
            })
            .collect();
        if !(4..=128).contains(&plates.len()) {
            return None;
        }
        let steps = series(&plates);
        if steps.len() < 4 {
            return None;
        }
        let mut widths: Vec<_> = steps
            .windows(2)
            .map(|s| {
                let p = s[0];
                let along = s[1].center - p.center;
                let span = p.size.dot(along.perp().normalize().abs());
                span.min(1.35 * p.area / along.length()).min(2400.)
            })
            .collect();
        widths.sort_by(f64::total_cmp);
        let width = widths[widths.len() / 3];
        if width < 365. {
            return None;
        }
        let result = Self {
            enabled: true,
            width: width / i.width.min(i.depth),
            samples: steps
                .into_iter()
                .map(|p| {
                    [
                        p.center.x / i.width,
                        p.center.y / i.depth,
                        p.height / i.height,
                    ]
                })
                .collect(),
        };
        result.valid().then(|| Box::new(result))
    }
}
