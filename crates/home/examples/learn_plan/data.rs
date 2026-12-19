//! Synthetic plans. The reference label is defined by the drawn centreline,
//! independent of the scan result. All coordinates here are millimetres.
use super::*;
use image::{Luma, Rgba, RgbaImage};

struct Paper {
    gray: GrayImage,
    scale: f64,
    paper: u8,
}

impl Paper {
    fn new(w: f64, h: f64, scale: f64, paper: u8) -> Self {
        Self {
            gray: GrayImage::from_pixel(
                (w / scale).ceil() as u32,
                (h / scale).ceil() as u32,
                Luma([paper]),
            ),
            scale,
            paper,
        }
    }
    fn page(&self) -> Page<'_> {
        Page {
            gray: &self.gray,
            scale: self.scale,
            origin: Point::ZERO,
        }
    }
    fn rect(&mut self, a: Point, b: Point, color: u8) {
        let start = (a.min(b) / self.scale).round();
        let end = (a.max(b) / self.scale).round();
        for y in start.y as u32..(end.y as u32).min(self.gray.height()) {
            for x in start.x as u32..(end.x as u32).min(self.gray.width()) {
                self.gray[(x, y)][0] = color;
            }
        }
    }
    fn line(&mut self, a: Point, b: Point, width: f64, color: u8) {
        let half = width.max(self.scale) * 0.5;
        let delta = b - a;
        if delta.x == 0. || delta.y == 0. {
            let r = Point::splat(half);
            self.rect(a.min(b) - r, a.max(b) + r, color);
            return;
        }
        let steps = (delta.length() / self.scale * 1.5).ceil() as usize;
        let r = Point::splat(half);
        for k in 0..=steps {
            let p = a.lerp(b, k as f64 / steps as f64);
            self.rect(p - r, p + r, color);
        }
    }
    fn frame(&mut self, a: Point, b: Point, width: f64, color: u8) {
        let corners = [a, pt(b.x, a.y), b, pt(a.x, b.y)];
        for j in 0..4 {
            self.line(corners[j], corners[(j + 1) % 4], width, color);
        }
    }

    fn symbol(&mut self, a: Point, b: Point, width: f64, class: usize, r: &mut Random) {
        let length = a.distance(b);
        let u = (b - a) / length;
        let n = u.perp();
        let color = r.between(10., 155.) as u8;
        let pen = r.between(6., 28.);
        self.rect(a - n * width * 0.54, b + n * width * 0.54, self.paper);
        if r.chance(0.52) {
            for sign in [-1., 1.] {
                let d = n * (width * 0.53 * sign);
                self.line(a + d, b + d, pen * 0.6, color);
            }
        }
        for end in [a, b] {
            self.line(end - n * width * 0.5, end + n * width * 0.5, pen, color);
        }
        match class {
            0 => {
                let double = length > 1180. && r.chance(0.58);
                if length <= 1150. && r.chance(0.18) {
                    return;
                }
                let side = if r.chance(0.5) { -1. } else { 1. };
                let inset = if r.chance(0.48) {
                    0.
                } else {
                    r.between(20., 62.)
                };
                let radius = (length - 2. * inset) / if double { 2. } else { 1. };
                let shift = r.between(-0.5, 0.5);
                let reverse = r.chance(0.5);
                let swung = r.chance(0.82);
                let angle = if r.chance(0.88) {
                    std::f64::consts::FRAC_PI_2
                } else {
                    r.between(0.9, 1.52)
                };
                for (i, (start, direction)) in [(a, u), (b, -u)].into_iter().enumerate() {
                    if !double && (i == 1) != reverse {
                        continue;
                    }
                    let origin = start + direction * inset + n * (width * shift);
                    let at = |t: f64| {
                        origin
                            + radius
                                * (direction * (t * angle).cos() + n * (side * (t * angle).sin()))
                    };
                    self.line(origin, at(1.), pen * 1.3, color);
                    if swung {
                        for i in 0..48 {
                            self.line(
                                at(i as f64 / 48.),
                                at((i + 1) as f64 / 48.),
                                pen * 0.7,
                                color,
                            );
                        }
                    }
                }
            }
            1 => {
                let shift = n * r.between(-0.23, 0.23) * width;
                self.line(a + shift, b + shift, pen, color);
                if r.chance(0.4) {
                    let offset = if shift.dot(n) > 0. { -0.24 } else { 0.24 };
                    self.line(a + n * width * offset, b + n * width * offset, pen, color);
                }
                let panes = r.below(5) + 1;
                for k in 1..panes {
                    let p = a.lerp(b, k as f64 / panes as f64);
                    self.line(p - n * width * 0.5, p + n * width * 0.5, pen, color);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn symbols(r: &mut Random) -> Vec<Example> {
    let mut samples = vec![];
    for k in 0..15000 {
        let class = k % 3;
        let width = r.between(65., 280.);
        let len = match class {
            0 => {
                if r.chance(0.64) {
                    r.between(610., 1100.)
                } else {
                    r.between(1200., 2170.)
                }
            }
            1 => r.between(580., 3120.),
            _ => r.between(1160., 3070.),
        };
        let scale = r.between(4., 24.);
        let mut paper = Paper::new(
            len + 800.,
            len * 2.35 + 500.,
            scale,
            r.between(198., 256.) as u8,
        );
        let a = pt(400., len * 1.17 + 250.);
        let b = a + Point::X * len;
        let dark = r.between(5., 114.) as u8;
        paper.line(a - Point::X * 400., b + Point::X * 400., width, dark);
        if class == 0 && len <= 1150. && r.chance(0.27) {
            // A partially slid panel runs along the wall like a window rail,
            // but leaves part of the opening clear.
            paper.rect(
                a - Point::Y * width * 0.6,
                b + Point::Y * width * 0.6,
                paper.paper,
            );
            let d = Point::Y * (width * r.between(-0.3, 0.3));
            let (start, end) = if r.chance(0.5) { (a, b) } else { (b, a) };
            paper.line(
                start + d,
                start.lerp(end, r.between(0.15, 0.79)) + d,
                r.between(8., 26.),
                dark,
            );
        } else {
            paper.symbol(a, b, width, class, r);
        }
        // Stray hatch lines, text-like ticks or objects beside the opening.
        for _ in 0..r.below(14) {
            let t = a.lerp(b, r.unit()) + Point::Y * r.between(-len, len);
            let d = Point::from_angle(r.unit() * std::f64::consts::TAU) * r.between(100., 1200.);
            paper.line(t, t + d, r.between(8., 40.), r.between(20., 160.) as u8);
        }
        let mut jitter = || pt(r.between(-1.3, 1.3), r.between(-0.55, 0.55)) * scale;
        let x = paper
            .page()
            .symbol(a + jitter(), b + jitter(), width * r.between(0.88, 1.12));
        samples.push((x.0, class));
    }
    samples
}

pub(super) fn plans(r: &mut Random) -> Vec<Example> {
    let mut samples = vec![];
    for _ in 0..540 {
        let w = r.between(5700., 13900.);
        let h = r.between(4700., 8400.);
        let a = pt(1050., 1050.);
        let b = a + pt(w, h);
        let width = r.between(75., 255.);
        let scale = r.between(9., 31.);
        let mut paper = Paper::new(w + 2100., h + 2100., scale, r.between(205., 256.) as u8);
        let ink = r.between(3., 96.) as u8;
        let pen = r.between(5., 30.);
        let outlined = r.chance(0.18);
        let mut edges = vec![
            (a, pt(b.x, a.y)),
            (pt(b.x, a.y), b),
            (pt(a.x, b.y), b),
            (a, pt(a.x, b.y)),
        ];
        let split = a.x + w * r.between(0.33, 0.64);
        if r.chance(0.88) {
            edges.push((pt(split, a.y), pt(split, b.y)));
            if r.chance(0.72) {
                let y = a.y + h * r.between(0.32, 0.66);
                edges.push((pt(split, y), pt(b.x, y)));
            }
        }
        // Thin outboard dimensions and a page frame are not walls.
        if r.chance(0.88) {
            for (p, q) in [(a, pt(b.x, a.y)), (pt(a.x, b.y), a)] {
                let offset = (p - q).normalize().perp() * 620.;
                paper.line(p + offset, q + offset, pen, ink);
                for c in [p, q] {
                    paper.line(c, c + offset * 1.3, pen, ink);
                }
            }
        }
        if r.chance(0.46) {
            paper.frame(pt(120., 120.), b + Point::splat(940.), pen, ink);
        }
        for _ in 0..r.below(12) + 2 {
            let size = pt(r.between(450., 2700.), r.between(200., 1200.));
            let start = pt(
                r.between(a.x + 150., b.x - size.x - 150.),
                r.between(a.y + 180., b.y - size.y - 150.),
            );
            let color = r.between(ink as f64, 183.) as u8;
            if r.chance(0.7) {
                paper.rect(start, start + size, color);
            }
            paper.frame(start, start + size, pen, ink);
            if r.chance(0.65) {
                let mid = start + size * 0.5;
                paper.line(pt(start.x, mid.y), pt(start.x + size.x, mid.y), pen, color);
            }
        }
        let mut labels = vec![];
        for (k, &(p, q)) in edges.iter().enumerate() {
            let u = (q - p).normalize();
            let thick = if k < 4 {
                width
            } else {
                width * r.between(0.55, 1.05)
            };
            if outlined {
                for s in [-0.5, 0.5] {
                    let n = u.perp() * (s * thick);
                    paper.line(p + n, q + n, pen, ink);
                }
            } else {
                paper.line(p, q, thick, ink);
            }
            if r.chance(0.76) {
                let middle = p.lerp(q, r.between(0.3, 0.7));
                let gap = r.between(740., 2000.).min(p.distance(q) * 0.45);
                paper.symbol(
                    middle - u * gap / 2.,
                    middle + u * gap / 2.,
                    thick,
                    r.below(3),
                    r,
                );
            }
            labels.push((p, q, thick));
        }
        let mut home = Project::blank();
        let pixels = RgbaImage::from_fn(paper.gray.width(), paper.gray.height(), |x, y| {
            let value = paper.gray[(x, y)][0];
            Rgba([value, value, value, 255])
        });
        let key = home
            .asset(png(&pixels).unwrap(), "sample".into(), "image/png", "", "")
            .unwrap();
        home.levels[0].blueprint = Some(Blueprint {
            pdf: None,
            correction: None,
            asset: key,
            original: None,
            origin: Point::ZERO,
            width: f64::from(pixels.width()) * scale,
            opacity: 1.,
        });
        let options = TraceOptions {
            recognize: false,
            openings: r.chance(0.68),
            threshold: r.between(108., 182.) as u8,
            angles: false,
            ..Default::default()
        };
        let Ok(cmds) = trace_plan(&home, 0, options) else {
            continue;
        };
        let inputs = paper.page().lines(&cmds);
        for (cmd, x) in cmds.iter().zip(inputs) {
            let Command::AddWall { a: from, b: to, .. } = cmd else {
                unreachable!()
            };
            let mid = from.lerp(*to, 0.5);
            let aligned = labels.iter().any(|&(p, q, weight)| {
                let u = (q - p).normalize();
                let t = (mid - p).dot(u);
                (-90. ..=p.distance(q) + 90.).contains(&t)
                    && (mid - p).perp_dot(u).abs()
                        < if outlined {
                            weight * 0.57 + scale
                        } else {
                            (weight * 0.3).max(25.)
                        }
                    && (from - to).perp_dot(u).abs() < 10.
            });
            let class = if aligned {
                0
            } else if mid.x < a.x || mid.y < a.y || mid.x > b.x || mid.y > b.y {
                2
            } else {
                1
            };
            samples.push((x, class));
        }
    }
    samples
}
