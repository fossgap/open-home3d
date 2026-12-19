use super::V;

struct Level {
    w: usize,
    h: usize,
    pixels: Vec<[u8; 4]>,
}
impl Level {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            pixels: vec![[0; 4]; w * h],
        }
    }
    #[inline]
    fn sample(&self, u: f32, v: f32, repeat: bool) -> V {
        let x = (u - u.floor()) * self.w as f32 - 0.5;
        let y = if repeat {
            (v - v.floor()) * self.h as f32 - 0.5
        } else {
            (v * self.h as f32 - 0.5).clamp(0., (self.h - 1) as f32)
        };
        let x0 = x.floor();
        let y0 = y.floor();
        let dx = x - x0;
        let dy = y - y0;
        let i = if x0 < 0. {
            self.w - 1
        } else {
            (x0 as usize).min(self.w - 1)
        };
        let j = if y0 < 0. {
            self.h - 1
        } else {
            (y0 as usize).min(self.h - 1)
        };
        let k = if i + 1 == self.w { 0 } else { i + 1 };
        let m = if j + 1 == self.h { 0 } else { j + 1 };
        let a = self.pixels[j * self.w + i];
        let b = self.pixels[j * self.w + k];
        let c = self.pixels[m * self.w + i];
        let d = self.pixels[m * self.w + k];
        [0, 1, 2].map(|n| {
            let p = a[n] as f32 + (b[n] as f32 - a[n] as f32) * dx;
            let q = c[n] as f32 + (d[n] as f32 - c[n] as f32) * dx;
            (p + (q - p) * dy) / 255.
        })
    }
}
pub(super) struct Image {
    levels: Vec<Level>,
    filter: bool,
}
impl Image {
    pub fn new(w: usize, h: usize, filter: bool) -> Self {
        Self {
            levels: vec![Level::new(w, h)],
            filter,
        }
    }
    pub fn pixels_mut(&mut self) -> *mut u8 {
        self.levels[0].pixels.as_mut_ptr().cast()
    }
    pub fn area(&self) -> f32 {
        self.levels[0].pixels.len() as f32
    }
    pub fn filter(&mut self, linear: bool) {
        if !self.filter {
            return;
        }
        loop {
            let prev = self.levels.last().unwrap();
            if prev.w == 1 && prev.h == 1 {
                return;
            }
            let mut next = Level::new(prev.w.div_ceil(2), prev.h.div_ceil(2));
            for y in 0..next.h {
                for x in 0..next.w {
                    let mut sum = [0_u32; 4];
                    for j in [2 * y, (2 * y + 1).min(prev.h - 1)] {
                        for i in [2 * x, (2 * x + 1).min(prev.w - 1)] {
                            let p = prev.pixels[j * prev.w + i];
                            for k in 0..4 {
                                let v = u32::from(p[k]);
                                sum[k] += if linear { v } else { v * v }
                            }
                        }
                    }
                    next.pixels[y * next.w + x] = sum.map(|s| {
                        if linear {
                            ((s + 2) / 4) as u8
                        } else {
                            ((s as f32 * 0.25).sqrt() + 0.5) as u8
                        }
                    });
                }
            }
            self.levels.push(next)
        }
    }
    #[inline]
    pub fn material(&self, uv: [f32; 2], density: f32) -> V {
        let density = density * self.area().sqrt();
        // floor(log2) via the exponent avoids a transcendental per pixel.
        let level = ((density.max(1.).to_bits() >> 23).saturating_sub(127) as usize)
            .min(self.levels.len() - 1);
        self.levels[level].sample(uv[0], uv[1], true)
    }
    #[inline]
    pub fn environment(&self, u: f32, v: f32, roughness: f32) -> V {
        let level = ((roughness * 8.) as usize).min(self.levels.len() - 1);
        self.levels[level].sample(u, v, false)
    }
    #[inline]
    pub fn sky(&self, u: f32, v: f32) -> V {
        self.levels[0].sample(u, v, false)
    }
    #[inline]
    pub fn opacity(&self, u: f32, v: f32) -> f32 {
        if !(0.0..=1.).contains(&u) || !(0.0..=1.).contains(&v) {
            return 0.;
        }
        let l = &self.levels[0];
        let i = ((u * l.w as f32) as usize).min(l.w - 1);
        let j = ((v * l.h as f32) as usize).min(l.h - 1);
        l.pixels[j * l.w + i][3] as f32 / 255.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeat_handles_negative_coords_and_keeps_odd_edges() {
        let mut tex = Image::new(3, 1, true);
        tex.levels[0].pixels = vec![[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 128]];
        tex.filter(false);
        assert_eq!(tex.levels.len(), 3);
        assert!(tex.material([-1. / 6., 0.5], 1.)[2] > 0.999);
        assert!(tex.material([0.5, 0.5], 1.)[1] > 0.999);
        assert!(tex.material([0.5, 0.5], 16.)[2] > 0.7);
        assert_eq!(tex.opacity(1., 0.5), 128. / 255.);
        assert_eq!(tex.opacity(-1., 0.5), 0.);
    }
}
