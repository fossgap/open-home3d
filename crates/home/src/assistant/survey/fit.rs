//! Snap coincident axes before fitting. Varying one shared coordinate moves
//! all of its connected wall corners together. Evaluate the real finished
//! polygons, including acute mitres, rather than estimating with rectangles.
use super::*;

struct Variables {
    runs: Vec<Segment>,
    indices: Vec<[usize; 4]>,
    original: Vec<f64>,
    thickness: Vec<Option<usize>>,
}

impl Variables {
    fn new(runs: Vec<Segment>, snap: f64) -> Self {
        let mut original = Vec::new();
        let mut indices = vec![[0; 4]; runs.len()];
        for axis in 0..2 {
            let mut list = runs
                .iter()
                .enumerate()
                .flat_map(|(i, r)| [(r.a[axis], i, axis), (r.b[axis], i, axis + 2)])
                .collect::<Vec<_>>();
            list.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut start = 0;
            while start < list.len() {
                let mut end = start;
                let mut sum = 0.;
                while end < list.len() && list[end].0 - list[start].0 <= snap {
                    let (v, i, j) = list[end];
                    indices[i][j] = original.len();
                    sum += v;
                    end += 1;
                }
                original.push(sum / (end - start) as f64);
                start = end;
            }
        }
        Self {
            runs,
            indices,
            original,
            thickness: Vec::new(),
        }
    }
    fn segments(&self, x: &[f64]) -> Vec<Segment> {
        self.runs
            .iter()
            .zip(&self.indices)
            .map(|(r, &[a, b, c, d])| Segment {
                a: pt(x[a], x[b]),
                b: pt(x[c], x[d]),
                thickness: self
                    .thickness
                    .get(r.run)
                    .copied()
                    .flatten()
                    .map_or(r.thickness, |col| x[col]),
                ..*r
            })
            .collect()
    }
    fn evaluate(&self, plan: &Survey, x: &[f64]) -> Result<Vec<f64>> {
        let mut p = Project::blank();
        for r in self.segments(x) {
            if r.a.distance(r.b) < 10. {
                return Err(
                    "A wall collapsed after snapping. Reduce snap or remove identical points."
                        .into(),
                );
            }
            let id = p.id();
            let mut wall = Wall::new(id, r.a, r.b);
            wall.thickness = r.thickness;
            p.levels[0].walls.push(wall);
        }
        p.detect_rooms(0)?;
        Ok(plan.measures(&p.levels[0], false)?.0)
    }
}

fn dot(x: &[f64], y: &[f64]) -> f64 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

/// Minimise the measured residuals and use the smallest displacement
/// consistent with the drawing. Regularisation handles redundant dimensions.
fn correction(jac: &[Vec<f64>], err: &[f64], moved: &[f64]) -> Option<Vec<f64>> {
    let n = err.len();
    let mut system = vec![vec![0.; n + 1]; n];
    for i in 0..n {
        for j in 0..n {
            system[i][j] = dot(&jac[i], &jac[j]);
        }
        system[i][i] += 0.0004;
        system[i][n] = dot(&jac[i], moved) - err[i];
    }
    for i in 0..n {
        let pivot = (i..n).max_by(|&a, &b| system[a][i].abs().total_cmp(&system[b][i].abs()))?;
        system.swap(i, pivot);
        let k = system[i][i];
        if k.abs() < 1e-10 || !k.is_finite() {
            return None;
        }
        for cell in &mut system[i][i..] {
            *cell /= k;
        }
        let row = system[i].clone();
        for (r, other) in system.iter_mut().enumerate() {
            if i == r {
                continue;
            }
            let amount = other[i];
            for (dst, src) in other[i..].iter_mut().zip(&row[i..]) {
                *dst -= amount * src;
            }
        }
    }
    Some(
        (0..moved.len())
            .map(|k| (0..n).map(|i| jac[i][k] * system[i][n]).sum::<f64>() - moved[k])
            .collect(),
    )
}

pub(super) fn solve(plan: &Survey, stop: &AtomicBool) -> Result<(Vec<Segment>, f64)> {
    let snap = plan
        .snap
        .unwrap_or(if plan.frame.image == 0 { 1. } else { 36. });
    let limit = plan.max_shift.unwrap_or(200.);
    if !(0.0..=150.).contains(&snap) || !(0.0..=400.).contains(&limit) {
        return Err("Use snap from 0 to 150 mm and max_shift from 0 to 400 mm.".into());
    }
    let mut vars = Variables::new(plan.segments()?, snap);
    let coordinates = vars.original.len();
    let mut limits = vec![(-limit, limit); coordinates];
    // All segments of a polyline share one construction thickness. Keep any
    // dimensioned wall fixed, and vary only explicitly estimated ones.
    for run in &plan.walls {
        let flex = run.thickness_tolerance.unwrap_or(plan.thickness_tolerance);
        if !(0. ..=100.).contains(&flex) {
            return Err("Use a wall thickness tolerance from 0 to 100 mm.".into());
        }
        let base = run.thickness.unwrap_or(THICKNESS);
        if !run.open && !(5. ..=5000.).contains(&base) {
            return Err("Use a wall thickness from 5 to 5000 mm.".into());
        }
        let column = if !run.open && flex > 0. && limit > 0. {
            let column = vars.original.len();
            vars.original.push(base);
            limits.push(((-flex).max((35. - base).min(0.)), flex.min(5000. - base)));
            Some(column)
        } else {
            None
        };
        vars.thickness.push(column);
    }
    let x = adjust(&vars.original, &limits, stop, |x| vars.evaluate(plan, x))?;
    let shift = displacement(&vars.original[..coordinates], &x);
    Ok((vars.segments(&x), shift))
}

/// Fit a second measured polygon without separately approximating its area.
/// The value function always measures real geometry after adjustments.
fn adjust(
    original: &[f64],
    limits: &[(f64, f64)],
    stop: &AtomicBool,
    evaluate: impl Fn(&[f64]) -> Result<Vec<f64>>,
) -> Result<Vec<f64>> {
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    let mut x = original.to_vec();
    let mut errors = evaluate(&x)?;
    if limits.iter().all(|&(a, b)| a == b) {
        return Ok(x);
    }
    if errors.len() > 128 || (!errors.is_empty() && x.len() > 256) {
        return Err("Supply up to 128 measurements on up to 256 axes and wall thicknesses, or disable adjustment with max_shift 0.".into());
    }
    for _ in 0..10 {
        let score = dot(&errors, &errors);
        if score < 0.0001 {
            break;
        }
        let mut jac = vec![vec![0.; x.len()]; errors.len()];
        for col in 0..x.len() {
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            for step in [0.25, -0.25] {
                let mut sample = x.clone();
                sample[col] += step;
                if let Ok(y) = evaluate(&sample) {
                    for (i, e) in errors.iter().enumerate() {
                        jac[i][col] = (y[i] - e) / step;
                    }
                    break;
                }
            }
        }
        let moved = x
            .iter()
            .zip(original)
            .map(|(v, s)| v - s)
            .collect::<Vec<_>>();
        let Some(step) = bounded_step(jac, &errors, &moved, limits) else {
            break;
        };
        let mut improved = false;
        for fraction in [1., 0.5, 0.25, 0.125, 0.0625] {
            let trial = x
                .iter()
                .zip(&step)
                .map(|(v, d)| v + fraction * d)
                .collect::<Vec<_>>();
            if let Ok(y) = evaluate(&trial)
                && dot(&y, &y) < score - 0.00001
            {
                improved = true;
                x = trial;
                errors = y;
                break;
            }
        }
        if !improved {
            break;
        }
    }
    Ok(x)
}

fn displacement(original: &[f64], x: &[f64]) -> f64 {
    x.iter()
        .zip(original)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f64::max)
}

// A bounded thickness may otherwise absorb the entire correction, even
// after reaching its stop. Re-solve with such columns fixed at their limits.
fn bounded_step(
    mut jac: Vec<Vec<f64>>,
    errors: &[f64],
    moved: &[f64],
    limits: &[(f64, f64)],
) -> Option<Vec<f64>> {
    let mut err = errors.to_vec();
    let mut fixed = vec![None; moved.len()];
    let mut step = Vec::new();
    for _ in 0..6 {
        step = correction(&jac, &err, moved)?;
        let mut bounded = false;
        for (i, s) in step.iter_mut().enumerate() {
            if let Some(value) = fixed[i] {
                *s = value;
                continue;
            }
            let (lo, hi) = limits[i];
            let delta = s.clamp(lo - moved[i], hi - moved[i]);
            if delta != *s {
                *s = delta;
                fixed[i] = Some(delta);
                for (e, row) in err.iter_mut().zip(&mut jac) {
                    *e += row[i] * delta;
                    row[i] = 0.;
                }
                bounded = true;
            }
        }
        if !bounded {
            break;
        }
    }
    Some(step)
}

/// Keep horizontal and vertical sides straight while closing a measured outline.
pub(super) fn polygon(
    points: &[Point],
    snap: f64,
    limit: f64,
    stop: &AtomicBool,
    measures: impl Fn(&[Point]) -> Result<Vec<f64>>,
) -> Result<(Vec<Point>, f64)> {
    if !(0.0..=150.).contains(&snap) {
        return Err("Use snap from 0 to 150 mm.".into());
    }
    if !(0.0..=400.).contains(&limit) {
        return Err("Use a maximum adjustment of 0–400 mm.".into());
    }
    let vars = Variables::new(
        edges(points)
            .map(|(a, b)| Segment {
                run: 0,
                a,
                b,
                thickness: 0.,
                open: false,
            })
            .collect(),
        snap,
    );
    let polygon = |x: &[f64]| {
        vars.indices
            .iter()
            .map(|&[a, b, _, _]| pt(x[a], x[b]))
            .collect::<Vec<_>>()
    };
    let limits = vec![(-limit, limit); vars.original.len()];
    let x = adjust(&vars.original, &limits, stop, |x| measures(&polygon(x)))?;
    Ok((polygon(&x), displacement(&vars.original, &x)))
}
