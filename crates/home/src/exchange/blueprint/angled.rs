//! Estimate line direction from the midpoints of successive cross sections.
//! The sweeps overlap near 45° to recover corners obscured in one direction.
//! Everything after fitting uses millimetres in the original raster frame.
use super::*;

#[derive(Clone, Copy)]
struct Slice {
    centre: f64,
    width: f64,
}
impl Slice {
    fn adjacent(self, next: Self) -> bool {
        (self.centre - next.centre).abs() <= 1.65
            && (self.width - next.width).abs() <= (0.25 * self.width.min(next.width)).max(1.5)
    }
}
#[derive(Default)]
struct Track {
    samples: Vec<Slice>,
}
impl Track {
    fn finish(
        &mut self,
        end: u32,
        vertical: bool,
        scan: &Scan,
        out: &mut Vec<Segment>,
    ) -> Result<()> {
        Self::fit(&self.samples, end, vertical, scan, out, 0)
    }
    fn fit(
        samples: &[Slice],
        mut end: u32,
        vertical: bool,
        scan: &Scan,
        out: &mut Vec<Segment>,
        depth: u8,
    ) -> Result<()> {
        if samples.len() < 9 || depth > 10 {
            return Ok(());
        }
        // Near a T-junction the adjacent wall widens the first few cross
        // sections. Exclude these from the centreline regression.
        let mut widths: Vec<_> = samples.iter().map(|s| s.width).collect();
        let mid = widths.len() / 2;
        let typical = *widths.select_nth_unstable_by(mid, f64::total_cmp).1;
        let outlier = |x: &&Slice| (x.width - typical).abs() > (typical * 0.18).max(1.5);
        let back = samples.iter().rev().take_while(outlier).count();
        let front = samples.iter().take_while(outlier).count();
        // A sustained change of width may be an angled continuation.
        // Leave that interval for the corner splitter below.
        let limit = (typical * 1.6).ceil() as usize;
        let front = if front > limit { 0 } else { front };
        let back = if back > limit { 0 } else { back };
        let samples = &samples[front..samples.len() - back];
        end -= back as u32;
        let n = samples.len() as f64;
        let scale = scan.scale;
        let minimum = scan
            .options
            .min_mm
            .min(if scan.options.openings { 230. } else { 400. });
        if n < 9. || n * 1.85 * scale < minimum {
            return Ok(());
        }
        // A 45-degree corner can be one continuous run of constant
        // width. Split on the greatest deviation from the end chord.
        let chord = (samples[samples.len() - 1].centre - samples[0].centre) / (n - 1.);
        let deviation = |i: usize| (samples[i].centre - samples[0].centre - chord * i as f64).abs();
        let k = (1..samples.len() - 1)
            .max_by(|a, b| deviation(*a).total_cmp(&deviation(*b)))
            .unwrap();
        if deviation(k) > 2.25 {
            Self::fit(
                &samples[..k],
                end - (samples.len() - k) as u32,
                vertical,
                scan,
                out,
                depth + 1,
            )?;
            return Self::fit(&samples[k..], end, vertical, scan, out, depth + 1);
        }
        let mean = samples.iter().map(|s| s.centre).sum::<f64>() / n;
        let x0 = (n - 1.) * 0.5;
        let slope = samples
            .iter()
            .enumerate()
            .map(|(i, s)| (i as f64 - x0) * (s.centre - mean))
            .sum::<f64>()
            * 12.
            / (n * (n * n - 1.));
        if slope.abs() > 1.55 || (slope * n).abs() < 0.62 {
            return Ok(());
        }
        let width = samples.iter().map(|s| s.width).sum::<f64>() / n;
        let rms = samples
            .iter()
            .enumerate()
            .map(|(i, s)| (s.centre - mean - slope * (i as f64 - x0)).powi(2))
            .sum::<f64>()
            / n;
        let width_error = samples.iter().map(|s| (s.width - width).abs()).sum::<f64>() / n;
        if rms > 0.6 || width_error > (width * 0.15).max(0.9) {
            return Ok(());
        }
        let scale_along = slope.hypot(1.);
        let mut coverage = 0.;
        // Include partial ink at anti-aliased boundaries. A 45° line can
        // otherwise be rounded down by the same pixel in every column.
        for (i, s) in samples.iter().enumerate() {
            if s.width < 3. {
                continue;
            }
            let x = end - samples.len() as u32 + i as u32;
            let value = |y: i32| -> Option<f64> {
                let v = u32::try_from(y).ok()?;
                let (x, y) = if vertical { (v, x) } else { (x, v) };
                (x < scan.gray.width() && y < scan.gray.height())
                    .then(|| f64::from(scan.gray[(x, y)][0]))
            };
            let edge = |at: i32, step: i32| -> Option<f64> {
                let inside = value(at)?;
                let outside = value(at + step)?;
                let dark = value(at - step)?.min(inside);
                let light = value(at + step * 2)?.max(outside);
                (light - dark >= 35.)
                    .then(|| ((light - outside) - (inside - dark)) / (light - dark))
            };
            coverage += edge((s.centre - 0.5 * s.width) as i32, -1).unwrap_or_default()
                + edge((s.centre + 0.5 * s.width) as i32 - 1, 1).unwrap_or_default();
        }
        let weight = (width + coverage / n) * scale / scale_along;
        let length = n * scale * scale_along;
        if weight > 700. || length < minimum || length < weight * 1.6 {
            return Ok(());
        }
        let position = |u: f64| {
            let at = end as f64 - n * 0.5 + u;
            let across = mean + slope * u;
            if vertical {
                pt(across, at) * scale
            } else {
                pt(at, across) * scale
            }
        };
        if out.len() >= 1024 {
            return Err(TOO_MANY.into());
        }
        out.push(Segment {
            a: position(-n * 0.5),
            b: position(n * 0.5),
            weight,
            cuts: vec![],
        });
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(super) struct Segment {
    a: Point,
    b: Point,
    weight: f64,
    cuts: Vec<WallCut>,
}
impl Segment {
    fn len(&self) -> f64 {
        self.a.distance(self.b)
    }
    fn dir(&self) -> Point {
        (self.b - self.a).normalize()
    }
    fn at(&self, p: Point) -> f64 {
        (p - self.a).dot(self.dir())
    }
    fn offset(&self, p: Point) -> f64 {
        self.dir().perp_dot(p - self.a)
    }
    fn reversed(mut self) -> Self {
        let len = self.len();
        self.cuts.reverse();
        for c in &mut self.cuts {
            c.offset = len - c.offset;
        }
        std::mem::swap(&mut self.a, &mut self.b);
        self
    }
    // A diagonal can also give short stair-step rows in an axis scan, or
    // appear in both sweeps at ±45°. Remove only the part already explained.
    fn covers(&self, a: Point, b: Point, scale: f64) -> bool {
        let margin = self.weight * 0.7 + 2.5 * scale;
        let reach = self.weight * 1.6 + 3. * scale;
        self.offset(a).abs().max(self.offset(b).abs()) <= margin
            && self.at(a).min(self.at(b)) >= -reach
            && self.at(a).max(self.at(b)) <= self.len() + reach
            && (a - b).normalize_or_zero().dot(self.dir()).abs() > 0.69
    }
    fn intersection(&self, other: &Self) -> Option<(f64, f64)> {
        let (u, v) = (self.dir(), other.dir());
        let cross = u.perp_dot(v);
        let d = other.a - self.a;
        (cross.abs() > 0.12).then(|| (d.perp_dot(v) / cross, d.perp_dot(u) / cross))
    }
}

impl Scan {
    fn sweep(&self, vertical: bool, out: &mut Vec<Segment>) -> Result<()> {
        let (w, h) = self.gray.dimensions();
        let (along, across) = if vertical { (h, w) } else { (w, h) };
        let mut active = Vec::<Track>::new();
        let mut next = vec![];
        for x in 0..=along {
            let mut slot = 0;
            let mut y = 0;
            while x < along && y < across {
                if !self.ink(vertical, x, y) {
                    y += 1;
                    continue;
                }
                let start = y;
                while y < across && self.ink(vertical, x, y) {
                    y += 1
                }
                let slice = Slice {
                    centre: (start + y) as f64 / 2.,
                    width: (y - start) as f64,
                };
                if slice.width * self.scale > 1040. {
                    continue;
                }
                // Both lists are sorted and disjoint. A junction ends a
                // track and is joined using the two fitted directions later.
                while slot < active.len()
                    && active[slot].samples.last().unwrap().centre < slice.centre - 1.65
                {
                    slot += 1;
                }
                let mut track = Track::default();
                if let Some(old) = active.get_mut(slot)
                    && old.samples.last().unwrap().adjacent(slice)
                {
                    track = std::mem::take(old);
                    slot += 1;
                }
                track.samples.push(slice);
                next.push(track)
            }
            for old in &mut active {
                old.finish(x, vertical, self, out)?;
            }
            active.clear();
            std::mem::swap(&mut next, &mut active);
        }
        Ok(())
    }
}

impl Scan {
    /// Count samples with uninterrupted ink anywhere across the stroke,
    /// and on its centreline, respectively. Test the actual source pixels.
    fn evidence(&self, a: Point, b: Point, weight: f64) -> (usize, usize) {
        let normal = (b - a).normalize_or_zero().perp();
        let half = (weight * 0.5 / self.scale).ceil().clamp(1., 64.) as i32;
        let ink = |p: Point| {
            let px = p / self.scale;
            px.x >= 0.
                && px.y >= 0.
                && px.x < self.gray.width() as f64
                && px.y < self.gray.height() as f64
                && self.ink(false, px.x as u32, px.y as u32)
        };
        let mut count = 0;
        let mut solid = 0;
        for i in 0..32 {
            let p = a.lerp(b, 0.1 + 0.8 * (i as f64 + 0.5) / 32.);
            if ink(p) && ink(p + normal * weight * 0.29) && ink(p - normal * weight * 0.29) {
                solid += 1;
                count += 1;
            } else if (-half..=half)
                .any(|j| ink(p + normal * (weight * 0.5 * j as f64 / half as f64)))
            {
                count += 1;
            }
        }
        (count, solid)
    }
    // A diagonal slice tapers before the true edge of a doorway. Measure
    // the end again perpendicular to the fitted wall, so the inferred span
    // does not grow with wall thickness or scan rotation.
    fn jamb(&self, end: Point, towards: Point, weight: f64) -> f64 {
        if weight < self.scale * 1.9 {
            return 0.;
        }
        let step = self.scale * 0.25;
        let limit = (weight / step).ceil().min(180.) as i32;
        for i in -limit..=limit * 3 {
            let at = end + towards * (step * (i as f64 + 0.5));
            let ink = (-6..=6)
                .filter(|j| {
                    let p = (at + towards.perp() * (*j as f64 * weight / 14.)) / self.scale;
                    p.x >= 0.
                        && p.y >= 0.
                        && p.x < self.gray.width() as f64
                        && p.y < self.gray.height() as f64
                        && self.ink(false, p.x as u32, p.y as u32)
                })
                .count();
            if ink < 7 {
                return step * i as f64;
            }
        }
        0.
    }
    fn fit_angles(&self) -> Result<Vec<Segment>> {
        let mut segments = vec![];
        self.sweep(false, &mut segments)?;
        self.sweep(true, &mut segments)?;
        if self.options.openings
            && segments
                .iter()
                .any(|s| s.weight >= 45. && s.len() >= self.options.min_mm)
        {
            segments.retain(|s| s.weight >= 45.);
        }
        segments.sort_by(|a, b| b.len().total_cmp(&a.len()));
        let mut unique: Vec<Segment> = vec![];
        for mut s in segments {
            if unique.iter().any(|u| u.covers(s.a, s.b, self.scale)) {
                continue;
            }
            // Two thin edges covering the same interval form an outlined wall.
            if self.options.thickness
                && s.weight < 45.
                && let Some(partner) = unique.iter_mut().find(|r| {
                    let span = r.offset(s.a).abs();
                    let (a, b) = (r.at(s.a), r.at(s.b));
                    r.weight < 45.
                        && (55.0..=350.).contains(&span)
                        && (r.offset(s.b) - r.offset(s.a)).abs() <= 2.5 * self.scale
                        && a.min(b).abs() <= span + 15.
                        && (a.max(b) - r.len()).abs() <= span + 15.
                })
            {
                if partner.dir().dot(s.dir()) < 0. {
                    s = s.reversed()
                }
                partner.weight =
                    partner.offset(s.a.lerp(s.b, 0.5)).abs() + (partner.weight + s.weight) * 0.5;
                partner.a = partner.a.lerp(s.a, 0.5);
                partner.b = partner.b.lerp(s.b, 0.5);
            } else {
                unique.push(s)
            }
        }
        Ok(unique)
    }
    fn fuse(&self, segments: Vec<Segment>, others: &[Segment]) -> Vec<Segment> {
        let forward = segments;
        // Joining only immediate neighbours prevents a wide gap from
        // consuming another, shorter wall in the middle.
        let mut result = vec![];
        let mut used = vec![false; forward.len()];
        let in_line = |a: &Segment, b: &Segment| {
            let (long, short) = if a.len() > b.len() { (a, b) } else { (b, a) };
            let tolerance = (self.scale * 2.).clamp(12., 60.);
            a.dir().dot(b.dir()).abs() > 0.998
                && (a.weight - b.weight).abs() <= (a.weight * 0.25).max(self.scale * 1.5)
                && long.offset(short.a).abs().max(long.offset(short.b).abs()) <= tolerance
        };
        for i in 0..forward.len() {
            if used[i] {
                continue;
            }
            used[i] = true;
            let mut s = forward[i].clone();
            // Start from the longest fit. Extend both ends by their
            // projected coordinates, independent of the sweep direction.
            for _ in 0..2 {
                while let Some((j, next)) = forward
                    .iter()
                    .enumerate()
                    .filter(|(j, b)| {
                        !used[*j] && s.at(b.b).max(s.at(b.a)) > s.len() && in_line(&s, b)
                    })
                    .min_by(|(_, a), (_, b)| {
                        s.at(a.a)
                            .min(s.at(a.b))
                            .total_cmp(&s.at(b.a).min(s.at(b.b)))
                    })
                {
                    let next = if s.dir().dot(next.dir()) < 0. {
                        next.clone().reversed()
                    } else {
                        next.clone()
                    };
                    let gap = s.at(next.a) - s.len();
                    if gap > 3200. + s.weight + next.weight {
                        break;
                    }
                    let (ink, solid) = self.evidence(s.b, next.a, s.weight);
                    if gap > 40. && solid < 26 {
                        let from = self.jamb(s.b, s.dir(), s.weight);
                        let to = self.jamb(next.a, -next.dir(), next.weight);
                        let gap = gap - from - to;
                        if !self.options.openings
                            || !(550.0..=3200.).contains(&gap)
                            || forward.iter().chain(others).any(|c| {
                                s.intersection(c).is_some_and(|(t, u)| {
                                    (s.len() - 95. ..=s.len() + gap + 95.).contains(&t)
                                        && (-95. ..=c.len() + 95.).contains(&u)
                                })
                            })
                        {
                            break;
                        }
                        s.cuts.push(WallCut {
                            height: None,
                            sill: None,
                            swing: None,
                            offset: s.len() + from + gap * 0.5,
                            width: gap,
                            kind: if ink >= 29 {
                                OpeningKind::Window
                            } else if gap <= 1150. {
                                OpeningKind::Door
                            } else {
                                OpeningKind::Passage
                            },
                        });
                    }
                    s.weight =
                        (s.weight * s.len() + next.weight * next.len()) / (s.len() + next.len());
                    s.b = next.b;
                    used[j] = true;
                }
                s = s.reversed();
            }
            if s.len() >= self.options.min_mm {
                result.push(s)
            }
        }
        result
    }
    pub(super) fn walls(&self, mut lines: Vec<Run>, origin: Point) -> Result<Vec<Command>> {
        let mut diagonal = if self.options.angles {
            self.fit_angles()?
        } else {
            vec![]
        };
        // A plan with only axis-aligned solid walls can still have diagonal
        // section guides. Don't fuse short pen dashes into a row of doors.
        // Paired outlines have already been combined by fit_angles.
        if self.options.openings
            && lines
                .iter()
                .any(|r| r.weight >= 45. && r.end - r.start >= self.options.min_mm)
        {
            diagonal.retain(|s| s.weight >= 45. || s.len() >= self.options.min_mm);
        }
        if diagonal.is_empty() {
            return Ok(self
                .link(lines)
                .into_iter()
                .filter(|r| r.end - r.start > 100.)
                .map(|r| r.command(origin, self.options.thickness || self.options.recognize))
                .collect());
        }
        lines.retain(|r| {
            !diagonal
                .iter()
                .any(|d| d.covers(r.point(r.start), r.point(r.end), self.scale))
        });
        let mut all: Vec<_> = self
            .link(lines)
            .into_iter()
            .map(|mut r| {
                for c in &mut r.cuts {
                    c.offset -= r.start;
                }
                Segment {
                    a: r.point(r.start),
                    b: r.point(r.end),
                    weight: r.weight,
                    cuts: r.cuts,
                }
            })
            .collect();
        let angled = self.fuse(diagonal, &all);
        all.retain(|r| !angled.iter().any(|d| d.covers(r.a, r.b, self.scale)));
        let axis_count = all.len();
        all.extend(angled);
        if all.len() > 256 {
            return Err(TOO_MANY.into());
        }
        let mut out = vec![];
        for (i, s) in all.iter().enumerate() {
            let snap = |t: f64| {
                all.iter()
                    .enumerate()
                    .filter_map(|(j, v)| {
                        if i < axis_count && j < axis_count {
                            return None;
                        }
                        let (x, y) = s.intersection(v)?;
                        let sin = s.dir().perp_dot(v.dir()).abs();
                        // Allow for stroke half widths, antialiasing and the
                        // missing cross sections at a T junction or corner.
                        let radius = (((v.weight + s.weight) * 0.65 + 3. * self.scale) / sin)
                            .clamp(95., 560.);
                        ((x - t).abs() <= radius
                            && (-radius..=v.len() + radius).contains(&y)
                            && !v.cuts.iter().any(|c| (c.offset - y).abs() < c.width * 0.5))
                        .then_some(x)
                    })
                    .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
                    .unwrap_or(t)
            };
            let (mut a, mut b) = (snap(0.), snap(s.len()));
            if s.cuts.first().is_some_and(|c| a > c.offset - c.width / 2.) {
                a = 0.
            }
            if s.cuts.last().is_some_and(|c| b < c.offset + c.width / 2.) {
                b = s.len()
            }
            if b - a <= 100. {
                continue;
            }
            let mut openings = s.cuts.clone();
            for c in &mut openings {
                c.offset -= a
            }
            out.push(Command::AddWall {
                a: origin + s.a + s.dir() * a,
                b: origin + s.a + s.dir() * b,
                thickness: ((self.options.thickness || self.options.recognize)
                    && (45.0..=700.).contains(&s.weight))
                .then(|| s.weight.round()),
                openings,
            });
        }
        Ok(out)
    }
}
