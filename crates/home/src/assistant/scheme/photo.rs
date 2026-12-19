//! Extract a small editable palette without storing the reference photograph.
use super::*;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct PhotoPalette {
    /// Distinct source colours in increasing luminance.
    pub colors: Vec<Paint>,
}

#[derive(Default, Copy, Clone)]
struct Bin {
    total: [u64; 3],
    count: u64,
}

impl Bin {
    fn add(&mut self, p: Paint, n: u64) {
        for (sum, c) in self.total.iter_mut().zip(p) {
            *sum += c as u64 * n;
        }
        self.count += n;
    }
    fn mean(self) -> Paint {
        self.total
            .map(|v| ((v + self.count / 2) / self.count) as u8)
    }
}
fn distance(a: Paint, b: Paint) -> u64 {
    let [r, g, b] = std::array::from_fn(|i| (a[i].abs_diff(b[i]) as u64).pow(2));
    3 * r + 6 * g + 2 * b
}
fn lightness([r, g, b]: Paint) -> u32 {
    2126 * r as u32 + 7152 * g as u32 + 722 * b as u32
}
fn mix(ink: Paint, base: Paint, strength: u32) -> Paint {
    std::array::from_fn(|i| {
        ((ink[i] as u32 * strength + base[i] as u32 * (100 - strength) + 50) / 100) as u8
    })
}

impl PhotoPalette {
    pub fn from_path(path: &Path) -> Result<Self> {
        Self::from_image(&storage::read_bytes(path, storage::ASSET_LIMIT)?)
    }
    pub fn from_image(bytes: &[u8]) -> Result<Self> {
        let image = exchange::decode_image(bytes)?;
        let mut bins = vec![Bin::default(); 4096];
        for p in image.pixels() {
            let [r, g, b, a] = p.0;
            if a < 96 {
                continue;
            }
            let i = (r as usize / 16) * 256 + (g as usize / 16) * 16 + b as usize / 16;
            bins[i].add([r, g, b], a as u64);
        }
        let samples = bins
            .into_iter()
            .filter(|v| v.count > 0)
            .map(|v| (v.mean(), v.count))
            .collect::<Vec<_>>();
        let &(first, _) = samples
            .iter()
            .max_by_key(|sample| sample.1)
            .ok_or("Choose a photo with visible colours.")?;
        let mut colors = vec![first];
        // Seed the most common colour, then prefer distant hues with
        // meaningful area. Identical images always give identical palettes.
        while colors.len() < 7 {
            let Some((c, _)) = samples
                .iter()
                .map(|&(c, n)| {
                    let d = colors.iter().map(|&v| distance(c, v)).min().unwrap();
                    (c, n * d, d)
                })
                .filter(|sample| sample.2 > 1100)
                .map(|(c, score, _)| (c, score))
                .max_by_key(|v| v.1)
            else {
                break;
            };
            colors.push(c);
        }
        for _ in 0..15 {
            let mut groups = [Bin::default(); 7];
            for &(p, n) in &samples {
                let i = colors
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, c)| distance(**c, p))
                    .unwrap()
                    .0;
                groups[i].add(p, n);
            }
            let mut changed = false;
            for (p, g) in colors.iter_mut().zip(groups) {
                if g.count != 0 && *p != g.mean() {
                    *p = g.mean();
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        colors.sort_by_key(|&c| lightness(c));
        colors.dedup();
        Ok(Self { colors })
    }

    pub fn apply(&self, scheme: &mut Scheme) {
        use Element::*;
        let n = self.colors.len();
        if n == 0 {
            return;
        }
        let at = |i: usize| self.colors[((n - 1) * i + 3) / 6];
        let bright = at(6);
        let accent = self
            .colors
            .iter()
            .copied()
            .max_by_key(|p| {
                let spread = p.iter().max().unwrap() - p.iter().min().unwrap();
                (spread, distance(*p, bright))
            })
            .unwrap();
        let upholstery = self
            .colors
            .iter()
            .copied()
            .filter(|p| *p != accent && *p != bright)
            .min_by_key(|p| lightness(*p).abs_diff(1_200_000))
            .unwrap_or(at(3));
        for (role, color) in [
            (Walls, mix(bright, [255; 3], 80)),
            (Ceiling, mix(bright, [255; 3], 38)),
            (Floor, at(4)),
            (Wood, at(2)),
            (Fabric, upholstery),
            (Accent, accent),
            (Metal, mix(at(0), [0; 3], 83)),
        ] {
            scheme.choice_mut(role).color = color;
        }
    }
}
