//! A broad slope can cover an entire garden and a pitched roof can span
//! many rooms. Compress the top of a bank or the underside of a vaulted
//! shell into horizontal strips for both native and offline navigation.
use super::*;
use crate::exchange::ModelVertex;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeightField {
    size: [u8; 2],
    #[serde(default)]
    overhead: bool,
    /// Local half-open X and Z ranges, then surface as a fraction of 255.
    strips: Vec<[u8; 5]>,
}

impl HeightField {
    pub(crate) fn valid(&self) -> bool {
        self.size.iter().all(|n| (2..=96).contains(n))
            && (2..=512).contains(&self.strips.len())
            && self
                .strips
                .iter()
                .all(|&[x, y, r, b, _]| x < r && r <= self.size[0] && y < b && b <= self.size[1])
    }
    pub(crate) fn candidate(i: &Item) -> bool {
        i.mount.is_none()
            && i.shaft.is_none()
            && i.width * i.depth >= 16_000_000.
            && i.height >= 150.
            && i.width.max(i.depth) > 2. * i.height
    }
    pub(crate) fn read(i: &Item, mesh: &[ModelVertex]) -> Option<Box<Self>> {
        if !Self::candidate(i) {
            return None;
        }
        let [nx, ny] = [i.width, i.depth].map(|d| (d / 135.).ceil().clamp(8., 96.) as usize);
        let dims = pt(nx as f64, ny as f64);
        let mut heights = vec![-1_f64; nx * ny];
        let mut bottom = vec![2_f64; nx * ny];
        let mut budget = 2_000_000usize;
        for face in mesh.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|n| face[n].point.as_dvec3());
            let [p, q, r] = [a, b, c].map(|v| (pt(v.x, v.z) + Point::splat(0.5)) * dims);
            let area = (q - p).perp_dot(r - p);
            let start = (p.min(q).min(r) - Point::splat(1e-8))
                .floor()
                .max(Point::ZERO);
            let end = (p.max(q).max(r) + Point::splat(1e-8)).ceil().min(dims);
            // Reject cells outside any edge of the projected triangle,
            // including the thin projections of posts and vertical panels.
            let axes = [(p, q, r), (q, r, p), (r, p, q)].map(|(a, b, c)| {
                let normal = (b - a).perp();
                let (x, y) = (normal.dot(a), normal.dot(c));
                let half = normal.abs().element_sum() * 0.5 + 1e-8;
                (normal, x.min(y) - half, x.max(y) + half)
            });
            let low = a.y.min(b.y).min(c.y).clamp(0., 1.);
            let vertical = area.abs() < 1e-10;
            let gradient = if vertical {
                Point::ZERO
            } else {
                ((q - p).perp() * (c.y - a.y) - (r - p).perp() * (b.y - a.y)) / area
            };
            let fall = gradient.abs().element_sum() * 0.5;
            for y in start.y as usize..end.y as usize {
                for x in start.x as usize..end.x as usize {
                    budget = budget.checked_sub(1)?;
                    let center = pt(x as f64 + 0.5, y as f64 + 0.5);
                    if !axes.iter().all(|&(axis, lo, hi)| {
                        let dot = center.dot(axis);
                        (lo..=hi).contains(&dot)
                    }) {
                        continue;
                    }
                    let at = center - p;
                    let min = if vertical {
                        low
                    } else {
                        (a.y + at.dot(gradient) - fall).clamp(low, 1.)
                    };
                    let cell = &mut bottom[y * nx + x];
                    *cell = cell.min(min);
                    if vertical {
                        continue;
                    }
                    let u = at.perp_dot(r - p) / area;
                    let v = (q - p).perp_dot(at) / area;
                    if u >= -1e-8 && v >= -1e-8 && u + v <= 1.00000001 {
                        let h = a.y + (b.y - a.y) * u + (c.y - a.y) * v;
                        let cell = &mut heights[y * nx + x];
                        *cell = cell.max(h.clamp(0., 1.));
                    }
                }
            }
        }
        // A bank has a continuous, full-coverage surface. For an overhead
        // shell require an interior ridge higher than both its ends. This
        // keeps a single uphill garden and a tall ledge solid underneath.
        let min = heights.iter().copied().fold(1., f64::min);
        let max = heights.iter().copied().fold(0., f64::max);
        let bank = (0. ..=0.15).contains(&min)
            && max - min >= 0.6
            && heights.iter().enumerate().all(|(k, &h)| {
                (k % nx == 0 || (h - heights[k - 1]).abs() * i.height <= 1.5 * i.width / nx as f64)
                    && (k < nx
                        || (h - heights[k - nx]).abs() * i.height <= 1.5 * i.depth / ny as f64)
            });
        let ridge = |rows: usize, n: usize, stride: usize, step: usize| {
            (0..rows)
                .filter(|k| {
                    let at = |j| k * stride + j * step;
                    // The sides of a bank may extend down to its base.
                    // Compare the underside of a ridge to the *tops* of
                    // the eaves so these side panels cannot form a vault.
                    let inset = (n / 16).max(1);
                    let left = heights[at(inset)];
                    let right = heights[at(n - 1 - inset)];
                    left >= 0.
                        && right >= 0.
                        && (n / 5..n - n / 5)
                            .any(|x| (left.max(right) + 0.35..=1.).contains(&bottom[at(x)]))
                })
                .count()
                * 4
                >= rows
        };
        let overhead = bottom.iter().filter(|&&b| b <= 1.).count() * 4 >= nx * ny * 3
            && (ridge(ny, nx, nx, 1) || ridge(nx, ny, 1, nx));
        let cells: Vec<_> = if overhead {
            // Unknown cells stay solid. Quantise toward the room so a
            // threshold error never grants extra headroom.
            bottom
                .iter()
                .map(|&h| if h > 1. { 0 } else { (h * 255.).floor() as u8 })
                .collect()
        } else if bank {
            heights
                .into_iter()
                .map(|h| (h * 255.).ceil() as u8)
                .collect()
        } else {
            return None;
        };
        // Fine strips collapse naturally for straight slopes. A rotated
        // two-axis roof can use coarser clearance bands within the cap.
        for shift in 0..=4 {
            let bands: Vec<_> = cells
                .iter()
                .map(|v| {
                    if overhead {
                        *v & (255u8 << shift)
                    } else {
                        *v | !(255u8 << shift)
                    }
                })
                .collect();
            if let Some(strips) = Self::compress(&bands, nx) {
                let field = Self {
                    size: [nx as u8, ny as u8],
                    overhead,
                    strips,
                };
                return field.valid().then(|| Box::new(field));
            }
        }
        None
    }
    fn compress(cells: &[u8], nx: usize) -> Option<Vec<[u8; 5]>> {
        let mut strips: Vec<[u8; 5]> = vec![];
        for (y, row) in cells.chunks(nx).enumerate() {
            let mut x = 0;
            while x < nx {
                let top = row[x];
                let end = (x + 1..nx).find(|&n| row[n] != top).unwrap_or(nx);
                if let Some(tile) = strips.iter_mut().rev().find(|t| {
                    t[0] == x as u8 && t[2] == end as u8 && t[3] == y as u8 && t[4] == top
                }) {
                    tile[3] = y as u8 + 1;
                } else {
                    strips.push([x as u8, y as u8, end as u8, y as u8 + 1, top]);
                    if strips.len() > 512 {
                        return None;
                    }
                }
                x = end;
            }
        }
        Some(strips)
    }
    pub(super) fn pads<'a>(&'a self, i: &Item) -> impl Iterator<Item = (Pad, f64, f64)> + 'a {
        let full = pt(i.width, i.depth);
        let cell = full / pt(self.size[0] as f64, self.size[1] as f64);
        let axis = Point::from_angle(i.angle.to_radians());
        let pos = i.pos;
        let (height, base) = (i.height, i.elevation);
        self.strips.iter().map(move |&[x, y, r, b, h]| {
            let lo = cell * pt(x as f64, y as f64);
            let hi = cell * pt(r as f64, b as f64);
            let surface = base + height * h as f64 / 255.;
            (
                Pad {
                    center: pos + axis.rotate((lo + hi - full) * 0.5),
                    axis,
                    half: (hi - lo) * 0.5,
                    ellipse: false,
                },
                if self.overhead { surface } else { base },
                if self.overhead {
                    base + height
                } else {
                    surface
                },
            )
        })
    }
}
