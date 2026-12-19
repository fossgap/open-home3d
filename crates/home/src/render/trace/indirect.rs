//! Low-frequency diffuse lighting for interior cameras. Sample two extra
//! surface bounces on a sparse grid. The final pass still traces full-resolution
//! visibility, contact shadows, direct lights, glass and reflections.
use super::*;
use crate::render::{Media, Progress, Settings};
use rayon::prelude::*;
use std::f32::consts::TAU;

pub(super) fn hemisphere(n: Vec3, disk: Vec2) -> Vec3 {
    let reference = if n.y.abs() > 0.92 { Vec3::Z } else { Vec3::Y };
    let u = n.cross(reference).normalize_or_zero();
    let v = n.cross(u);
    let (s, c) = (disk.y * TAU).sin_cos();
    (u * c + v * s) * disk.x.sqrt() + n * (1. - disk.x).max(0.).sqrt()
}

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
        let phase = rng.next();
        let seed = rng.0;
        let extra = count / 3;
        let ratio = extra as f32 / count as f32;
        let origin = pos + n * (EPS * 3.);
        let mut sum = Vec3::ZERO;
        for i in 0..count {
            // A rotated golden-angle disk projected onto a hemisphere
            // gives a cosine-weighted distribution for Lambertian surfaces.
            let r2 = (i as f32 + 0.5) / count as f32;
            let ray = hemisphere(n, Vec2::new(r2, phase + i as f32 * 0.618034));
            rng.0 = seed ^ i.wrapping_mul(0x85ebca6b);
            let reflected = self.sample(origin, ray, rng, Path::Diffuse(n, ratio));
            sum += reflected.min(Vec3::splat(5.2));
            if i < extra {
                sum += self.window_sample(origin, n, ratio, rng);
            }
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
                let distance2 = (fx - x as f32).powi(2) + (fy - y as f32).powi(2);
                let spatial = 1. - distance2 * scale;
                if spatial <= 0. {
                    continue;
                }
                let probe = self.probes[(y * self.cols + col) as usize];
                let cosine = probe.normal.dot(n);
                let offset = pos - probe.pos;
                if cosine < 0.83 {
                    // A shelf lip or the 13 mm top of a baseboard can be
                    // narrower than the grid. In a concave junction, allow a
                    // nearby inward-facing surface to supply low-frequency
                    // fill. Keep parallel layers and back faces separate.
                    let d = offset.length_squared();
                    if cosine >= -0.15
                        && d < 0.0081
                        && probe.normal != Vec3::ZERO
                        && n.dot(offset) < 0.015
                        && probe.normal.dot(offset) > -0.015
                    {
                        let w = spatial.powi(2) * (1. - d / 0.0081) * (0.26 + 0.21 * cosine);
                        sum += probe.light * w * (1. + 0.16 * (n.y - probe.normal.y));
                        weight += w;
                    }
                    continue;
                }
                // Reject lighting across depth discontinuities, including
                // parallel walls and chair backs just in front of a wall.
                let plane = offset.dot(n).abs().max(offset.dot(probe.normal).abs());
                if plane >= 0.025 || offset.length_squared() > 0.36 {
                    continue;
                }
                let w = spatial.powi(2) * (1. - plane * 40.) * cosine.powi(8);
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
    fn sub_grid_trim_receives_fill_from_a_visible_corner_only() {
        let grid = Grid {
            cols: 1,
            rows: 1,
            wrap: false,
            probes: vec![Probe {
                pos: Vec3::Y * 0.019,
                normal: Vec3::X,
                light: Vec3::splat(0.55),
            }],
        };
        let at = Vec2::splat(0.5);
        let fill = grid.estimate(at, Vec3::X * 0.013, Vec3::Y).unwrap();
        assert!(fill.abs_diff_eq(Vec3::splat(0.638), 0.0001));
        for point in [-Vec3::X * 0.04, Vec3::X * 0.10, Vec3::Y * 0.06] {
            assert!(grid.estimate(at, point, Vec3::Y).is_none());
        }
    }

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
