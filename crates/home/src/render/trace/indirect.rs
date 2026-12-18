//! Low-frequency diffuse lighting for interior cameras. Sample one extra
//! surface bounce on a sparse grid. The final pass still traces full-resolution
//! visibility, contact shadows, direct lights, glass and reflections.
use super::*;
use crate::render::{Media, Progress, Settings};
use rayon::prelude::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Default)]
struct Probe {
    pos: Vec3,
    normal: Vec3,
    light: Vec3,
}

pub(in crate::render) struct Grid {
    cols: i32,
    rows: i32,
    wrap: bool,
    probes: Vec<Probe>,
}

impl View<'_> {
    pub(in crate::render) fn indirect(
        &self,
        eye: Vec3,
        project_ray: impl Fn(f32, f32) -> Vec3 + Sync,
        cfg: Settings,
        progress: &Progress,
    ) -> Result<Option<Grid>> {
        // An open cutaway is lit like a model in the studio. The single
        // sample path remains a quick way to preview interior camera moves.
        if self.studio || cfg.samples < 4 {
            return Ok(None);
        }
        let cols = cfg.width.div_ceil(6);
        let rows = cfg.height.div_ceil(6);
        let count = (cfg.samples * 2).clamp(24, 72);
        let mut probes = vec![Probe::default(); (cols * rows) as usize];
        probes
            .par_chunks_mut(cols as usize)
            .enumerate()
            .try_for_each(|(y, row)| -> Result<()> {
                progress.check()?;
                for (x, probe) in row.iter_mut().enumerate() {
                    let dir = project_ray(
                        (x as f32 + 0.5) / cols as f32,
                        (y as f32 + 0.5) / rows as f32,
                    );
                    let Some(hit) = self.cast(eye, dir, 5000., Ray::Nearest) else {
                        continue;
                    };
                    let face = self.world.tris[hit.index];
                    if self.world.material[face.part].glass {
                        continue;
                    }
                    let n = self.normal(hit, dir);
                    let pos = eye + dir * hit.depth;
                    let mut rng = Rng((y as u32 * cols + x as u32).wrapping_mul(0x7f4a7c15));
                    let light = self.bounce(pos, n, count, &mut rng);
                    *probe = Probe {
                        pos,
                        normal: n,
                        light,
                    };
                }
                Ok(())
            })?;
        let mut grid = Grid {
            cols: cols as i32,
            rows: rows as i32,
            wrap: cfg.media == Media::Panorama,
            probes,
        };
        // Smooth only lighting estimates on compatible surfaces. Filtering
        // this small grid once keeps the per-sample gather inexpensive.
        let filtered: Vec<_> = grid
            .probes
            .par_iter()
            .enumerate()
            .map(|(i, probe)| {
                let mut probe = *probe;
                if probe.normal != Vec3::ZERO {
                    let x = i as i32 % grid.cols;
                    let y = i as i32 / grid.cols;
                    if let Some(light) = grid.gather(x as f32, y as f32, probe.pos, probe.normal, 4)
                    {
                        probe.light = light;
                    }
                }
                probe
            })
            .collect();
        grid.probes = filtered;
        Ok(Some(grid))
    }
    fn bounce(&self, pos: Vec3, n: Vec3, count: u32, rng: &mut Rng) -> Vec3 {
        if n == Vec3::ZERO {
            return Vec3::ZERO;
        }
        let (u, v) = n.any_orthonormal_pair();
        let phase = rng.next();
        let origin = pos + n * (EPS * 3.);
        let mut sum = Vec3::ZERO;
        for i in 0..count {
            // A rotated golden-angle disk projected onto a hemisphere
            // gives a cosine-weighted distribution for Lambertian surfaces.
            let r2 = (i as f32 + 0.5) / count as f32;
            let (s, c) = ((phase + i as f32 * 0.618034) * TAU).sin_cos();
            let ray = (u * c + v * s) * r2.sqrt() + n * (1. - r2).sqrt();
            let reflected = self.sample(origin, ray, rng, Path::Diffuse);
            sum += reflected.min(Vec3::splat(2.5));
        }
        sum / count as f32
    }
}

impl Grid {
    pub(super) fn estimate(&self, uv: Vec2, pos: Vec3, n: Vec3) -> Option<Vec3> {
        let fx = uv.x * self.cols as f32 - 0.5;
        let fy = uv.y * self.rows as f32 - 0.5;
        self.gather(fx, fy, pos, n, 1)
    }
    fn gather(&self, fx: f32, fy: f32, pos: Vec3, n: Vec3, span: i32) -> Option<Vec3> {
        let scale = 1. / (span as f32 + 1.).powi(2);
        let cx = fx.floor() as i32;
        let cy = fy.floor() as i32;
        let mut sum = Vec3::ZERO;
        let mut weight = 0.;
        for y in (cy - span).max(0)..=(cy + span + 1).min(self.rows - 1) {
            for x in cx - span..=cx + span + 1 {
                let col = if self.wrap {
                    x.rem_euclid(self.cols)
                } else {
                    x
                };
                if !(0..self.cols).contains(&col) {
                    continue;
                }
                let probe = self.probes[(y * self.cols + col) as usize];
                let cosine = probe.normal.dot(n);
                if cosine < 0.83 {
                    continue;
                }
                let offset = pos - probe.pos;
                // Reject lighting across depth discontinuities, including
                // parallel walls and chair backs just in front of a wall.
                let plane = offset.dot(n).abs().max(offset.dot(probe.normal).abs());
                if plane >= 0.025 || offset.length_squared() > 0.36 {
                    continue;
                }
                let distance2 = (fx - x as f32).powi(2) + (fy - y as f32).powi(2);
                let w =
                    (1. - distance2 * scale).max(0.).powi(2) * (1. - plane * 40.) * cosine.powi(8);
                sum += probe.light * w;
                weight += w;
            }
        }
        (weight > 0.001).then(|| sum / weight)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panorama_wraps_but_opposite_and_offset_surfaces_remain_separate() {
        let mut grid = Grid {
            cols: 8,
            rows: 1,
            wrap: false,
            probes: vec![Probe::default(); 8],
        };
        grid.probes[7] = Probe {
            pos: Vec3::ZERO,
            normal: Vec3::Y,
            light: Vec3::X,
        };
        let sample = Vec2::new(0., 0.5);
        assert!(grid.estimate(sample, Vec3::ZERO, Vec3::Y).is_none());
        grid.wrap = true;
        assert_eq!(grid.estimate(sample, Vec3::ZERO, Vec3::Y), Some(Vec3::X));
        assert!(grid.estimate(sample, Vec3::ZERO, -Vec3::Y).is_none());
        assert!(grid.estimate(sample, Vec3::Y * 0.06, Vec3::Y).is_none());
        assert_eq!(
            grid.estimate(Vec2::new(1., 0.5), Vec3::ZERO, Vec3::Y),
            Some(Vec3::X)
        );
    }
}
