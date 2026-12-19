//! Recover the visible surface from a parallel pair. Compare local texture
//! along a scan line, aggregate costs in four directions, and map disparity
//! to distance between two known planes. All measurements precede cropping.
use super::{N, Result, RgbaImage};

#[derive(Default, Clone, Copy)]
struct Window {
    census: u32,
    mean: u8,
    contrast: u8,
}

impl Window {
    fn cost(self, other: Self) -> u8 {
        let rank = (self.census ^ other.census).count_ones() as u8;
        let level = self.mean.abs_diff(other.mean).min(60);
        let edge = self.contrast.abs_diff(other.contrast).min(40);
        2 * rank + level / 2 + edge / 3
    }
}

/// Compute descriptors only on the rows sampled by the reconstruction.
/// A census of the 24 neighbours tolerates modest exposure differences.
fn scan(image: &RgbaImage, y: i32) -> Vec<Window> {
    let (w, h) = image.dimensions();
    let mut line = Vec::with_capacity(w as usize);
    let mut columns = [[0u8; 5]; 5];
    for x in -2..w as i32 + 2 {
        columns.rotate_left(1);
        for (i, sample) in columns[4].iter_mut().enumerate() {
            let at = (
                x.clamp(0, w as i32 - 1) as u32,
                (y + i as i32 - 2).clamp(0, h as i32 - 1) as u32,
            );
            let [r, g, b, _] = image[at].0.map(u32::from);
            *sample = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
        }
        if x < 2 {
            continue;
        }
        let mut lo = 255;
        let mut hi = 0;
        let mut sum = 0u32;
        let mut census = 0u32;
        for &v in columns.iter().flatten() {
            sum += v as u32;
            lo = lo.min(v);
            hi = hi.max(v);
            census = (census << 1) | u32::from(v > columns[2][2]);
        }
        line.push(Window {
            census,
            mean: (sum / 25) as u8,
            contrast: hi - lo,
        });
    }
    line
}

struct Matches {
    count: usize,
    costs: Vec<u8>,
    guides: Vec<Window>,
    totals: Vec<u16>,
}

impl Matches {
    fn new(count: usize) -> Self {
        Self {
            count,
            costs: vec![255; N * N * count],
            guides: vec![Window::default(); N * N],
            totals: vec![0; N * N * count],
        }
    }

    fn sweep(&mut self, vertical: bool, reverse: bool) {
        let len = self.count;
        let mut prev = vec![0u16; len + 2];
        let mut next = prev.clone();
        prev[0] = 1000;
        prev[len + 1] = 1000;
        next[0] = 1000;
        next[len + 1] = 1000;
        for line in 0..N {
            let mut last = None;
            let mut best = 0u16;
            for k in 0..N {
                let x = if reverse { N - 1 - k } else { k };
                let i = if vertical { x * N + line } else { line * N + x };
                let start = i * len;
                if self.costs[start] == 255 {
                    last = None;
                    continue;
                }
                let intensity = self.guides[i].mean;
                let penalty = match last {
                    Some(v) if intensity.abs_diff(v) < 25 => 35,
                    Some(_) => 14,
                    None => {
                        prev[1..=len].fill(0);
                        best = 0;
                        0
                    }
                };
                last = Some(intensity);
                let mut low = u16::MAX;
                for d in 0..len {
                    let cost = self.costs[start + d] as u16;
                    // Small steps model a slope. Permit a larger jump at a
                    // colour boundary such as the lip of an open shelf.
                    let path = prev[d + 1]
                        .min(prev[d].min(prev[d + 2]) + 6)
                        .min(best + penalty);
                    let value = cost + (path - best);
                    next[d + 1] = value;
                    self.totals[start + d] += value;
                    low = low.min(value);
                }
                best = low;
                std::mem::swap(&mut prev, &mut next);
            }
        }
    }
}

fn sample(i: usize, a: f32, b: f32, n: u32) -> usize {
    (((a + (i as f32 + 0.5) / N as f32 * (b - a)) * n as f32) as usize).min(n as usize - 1)
}

fn interior(mask: &[u128], i: usize) -> bool {
    let (u, v) = (i % N, i / N);
    if u == 0 || u == N - 1 || v == 0 || v == N - 1 {
        return false;
    }
    let span = 7 << (u - 1);
    mask[v - 1..=v + 1].iter().all(|row| row & span == span)
}

/// Estimate small vertical camera drift using distinct scan-line features.
/// Repeated patterns get no vote. A weak consensus uses aligned rows.
fn alignment(left: &RgbaImage, right: &RgbaImage, bounds: [f32; 4], mask: &[u128]) -> i32 {
    use std::collections::HashMap;
    let [l, r, t, b] = bounds;
    let (w, h) = left.dimensions();
    let radius = (h as i32 / 50).min(14);
    let mut votes = vec![0u32; (radius * 2 + 1) as usize];
    for v in (4..N).step_by(8) {
        let y = sample(v, t, b, h) as i32;
        let a = scan(left, y);
        let mut lookup = HashMap::new();
        for u in 1..N - 1 {
            let x = sample(u, l, r, w);
            let f = a[x];
            if f.contrast >= 18 && interior(mask, v * N + u) {
                lookup
                    .entry(f.census)
                    .and_modify(|found| *found = None)
                    .or_insert(Some(x));
            }
        }
        if lookup.is_empty() {
            continue;
        }
        let mut matches = vec![None; w as usize];
        for (i, _) in votes.iter().enumerate() {
            let row = y + i as i32 - radius;
            if !(0..h as i32).contains(&row) {
                continue;
            }
            for (x, f) in scan(right, row).into_iter().enumerate() {
                if let Some(&Some(target)) = lookup.get(&f.census)
                    && (1..=w as usize / 2).contains(&target.saturating_sub(x))
                    && a[target].cost(f) <= 16
                {
                    matches[target] = if matches[target].is_some() {
                        Some(usize::MAX)
                    } else {
                        Some(i)
                    };
                }
            }
        }
        for i in matches.into_iter().flatten().filter(|&k| k != usize::MAX) {
            votes[i] += 1;
        }
    }
    let i = (0..votes.len()).max_by_key(|&i| votes[i]).unwrap();
    if votes[i] >= 9 && votes[i] * 2 > votes.iter().sum::<u32>() {
        i as i32 - radius
    } else {
        0
    }
}

pub(super) fn estimate(
    left: &RgbaImage,
    right: &RgbaImage,
    bounds: [f32; 4],
    mask: &[u128],
    calibration: (u16, u16, i16),
) -> Result<Vec<u8>> {
    let (w, h) = left.dimensions();
    if right.dimensions() != (w, h) {
        return Err("Both stereo photographs must have the same size.".into());
    }
    let (near, far, vertical) = calibration;
    let auto = near == 0 && far == 0;
    let [mut near, mut far] = if auto {
        [w as f32 * 0.5, 1.]
    } else {
        [near, far].map(|d| d as f32 * w as f32 / 10_000.)
    };
    let shift = if auto {
        alignment(left, right, bounds, mask)
    } else {
        (vertical as f32 * h as f32 / 10_000.).round() as i32
    };
    if near - far < 2. || far < 0.5 {
        return Err("Choose points with a wider difference in depth.".into());
    }
    let start = far.round().max(1.) as usize;
    let count = near.round() as usize + 1 - start;
    let mut m = Matches::new(count);
    let [l, r, t, b] = bounds;

    for (row, &bits) in mask.iter().enumerate() {
        let y = sample(row, t, b, h) as i32;
        if bits == 0 || !(0..h as i32).contains(&(y + shift)) {
            continue;
        }
        let a = scan(left, y);
        let c = scan(right, y + shift);
        for col in 0..N {
            let x = sample(col, l, r, w);
            if bits & (1u128 << col) == 0 || x < start {
                continue;
            }
            let i = row * N + col;
            m.guides[i] = a[x];
            for d in 0..count.min(x + 1 - start) {
                m.costs[i * count + d] = a[x].cost(c[x - start - d]);
            }
        }
    }
    for vertical in [false, true] {
        for reverse in [false, true] {
            m.sweep(vertical, reverse);
        }
    }
    let mut inferred = vec![None; N * N];
    let mut confident = vec![];
    let mut scores = vec![255; N * N];
    let mut costs_seen = vec![];
    for (i, costs) in m.totals.chunks_exact(count).enumerate() {
        let d = (0..count).min_by_key(|&d| costs[d]).unwrap();
        if m.costs[i * count + d] >= 32 {
            continue;
        }
        if m.guides[i].contrast >= 18
            && interior(mask, i)
            && m.costs[i * count + d] <= 16
            && costs
                .iter()
                .enumerate()
                .all(|(j, &v)| j.abs_diff(d) <= 1 || v > costs[d] + 6)
        {
            confident.push(start + d);
            scores[i] = m.costs[i * count + d];
            costs_seen.push(scores[i]);
        }
        // Refine the winning integer shift with a local parabola.
        let mut disparity = (start + d) as f32;
        if d > 0 && d + 1 < count {
            let a = costs[d - 1] as f32 - costs[d] as f32;
            let b = costs[d + 1] as f32 - costs[d] as f32;
            disparity += 0.5 * (a - b) / (a + b).max(1.);
        }
        inferred[i] = Some(disparity);
    }
    let valid = mask.iter().map(|m| m.count_ones() as usize).sum::<usize>();
    if confident.len() < 16.max(valid / 32) {
        return Err("Too few matching details. Check the stereo points or use a depth map.".into());
    }
    if auto {
        confident.sort_unstable();
        let trim = confident.len() / 14;
        near = confident[confident.len() - 1 - trim] as f32;
        far = confident[trim] as f32;
        if near - far < 2. {
            return Err("Choose points with a wider difference in depth.".into());
        }
    }
    // The lip of a recess can hide a strip from the second camera.
    // Extend only matches that agree with the texture of the same panel.
    // Limit propagation to a short horizontal distance and preserve edges.
    costs_seen.sort_unstable();
    let typical = costs_seen[costs_seen.len() / 2];
    let trusted = (typical + 2).min(16);
    for (quality, d) in scores.iter_mut().zip(inferred.iter_mut()) {
        // With automatic calibration the first pass searched up to half
        // the frame. Distant false matches cannot seed an occluded strip.
        if d.is_some_and(|x| x < far - 1. || x > near + 1.) {
            *quality = 255;
            *d = None;
        } else if *quality <= typical
            && let Some(v) = d
            && (*v - v.round()).abs() < 0.18
        {
            *v = v.round();
        }
    }
    let fill = (((near - far) / (w as f32 * (r - l)) * N as f32).ceil() as usize + 3).clamp(4, 14);
    for (i, &score) in scores.iter().enumerate() {
        let (x, y) = (i % N, i / N);
        if score <= trusted || mask[y] & (1 << x) == 0 {
            continue;
        }
        let matches = |j: usize| {
            mask[y] & (1 << (j % N)) != 0 && m.guides[i].mean.abs_diff(m.guides[j].mean) < 19
        };
        let mut choices = vec![];
        for step in [-1, 1] {
            for dx in 1..=fill {
                let col = x as i32 + step * dx as i32;
                if !(0..N as i32).contains(&col) {
                    break;
                }
                let j = y * N + col as usize;
                if !matches(j) {
                    break;
                }
                if scores[j] <= trusted
                    && let Some(v) = inferred[j]
                {
                    choices.push(v);
                    if choices.len() >= 3 {
                        break;
                    }
                }
            }
            if choices.len() >= 3 {
                break;
            }
        }
        if choices.len() >= 2 {
            choices.sort_unstable_by(f32::total_cmp);
            inferred[i] = Some(choices[choices.len() / 2]);
        }
    }
    let inferred: Vec<_> = inferred
        .into_iter()
        .map(|d| {
            d.map(|disparity| {
                let depth = far * (near - disparity) / ((near - far) * disparity);
                (depth * 255.).round().clamp(0., 255.) as u8
            })
        })
        .collect();
    // A rejected or obscured match cannot carve an unsupported hole.
    // Use a median of neighbours where a surface is well supported.
    let mut out = vec![0; N * N];
    for (i, dest) in out.iter_mut().enumerate() {
        let (x, y) = (i % N, i / N);
        let mut values = [0; 9];
        let mut n = 0;
        for v in y.saturating_sub(1)..=(y + 1).min(N - 1) {
            for u in x.saturating_sub(1)..=(x + 1).min(N - 1) {
                if let Some(depth) = inferred[v * N + u] {
                    values[n] = depth;
                    n += 1;
                }
            }
        }
        if n >= 4 {
            values[..n].sort_unstable();
            *dest = values[n / 2];
        } else {
            *dest = inferred[i].unwrap_or(0);
        }
    }
    Ok(out)
}
