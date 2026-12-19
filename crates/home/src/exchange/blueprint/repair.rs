//! Recover interrupted strokes before ranking them. A fit ending early
//! under raster noise may continue to a junction along uninterrupted ink.
//! A blank gap needs actual evidence of a fitting before it can be joined.
use super::*;
use features::Page;
mod jambs;

#[derive(Clone, Debug)]
struct Stroke {
    a: Point,
    b: Point,
    weight: f64,
    cuts: Vec<WallCut>,
}

impl Stroke {
    fn len(&self) -> f64 {
        self.a.distance(self.b)
    }
    fn dir(&self) -> Point {
        (self.b - self.a).normalize_or_zero()
    }
    fn project(&self, p: Point) -> f64 {
        (p - self.a).dot(self.dir())
    }
    fn distance(&self, p: Point) -> f64 {
        segment_projection(p, self.a, self.b).1
    }
    fn at(&self, t: f64) -> Point {
        self.a + self.dir() * t
    }
    fn intersection(&self, other: &Self) -> Option<(f64, f64)> {
        let cross = self.dir().perp_dot(other.dir());
        if cross.abs() < 0.25 {
            return None;
        }
        let d = other.a - self.a;
        Some((
            d.perp_dot(other.dir()) / cross,
            d.perp_dot(self.dir()) / cross,
        ))
    }
    fn contains_cut(&self, t: f64) -> bool {
        self.cuts
            .iter()
            .any(|c| (c.offset - t).abs() < c.width / 2. - 0.01)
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
    fn command(self) -> Command {
        Command::AddWall {
            a: self.a,
            b: self.b,
            thickness: (self.weight >= 45.).then_some(self.weight),
            openings: self.cuts,
        }
    }
    fn valid(&self) -> bool {
        let mut end = 0.;
        let len = self.len();
        len >= 10.
            && self.cuts.iter().all(|cut| {
                let ok = cut.offset - cut.width * 0.5 >= end - 0.0001;
                end = cut.offset + cut.width * 0.5;
                ok && end <= len + 0.0001
            })
    }
}

impl Scan {
    fn continuous(&self, page: &Page, a: Point, b: Point, width: f64) -> bool {
        let count = (a.distance(b) / self.scale.max(10.)).ceil().clamp(8., 192.) as usize;
        let normal = (b - a).normalize_or_zero().perp() * width * 0.22;
        let limit = 1. - self.options.threshold as f32 / 255.;
        let mut missing = 0;
        let mut consecutive = 0;
        for i in 0..count {
            let at = a.lerp(b, (i as f64 + 0.5) / count as f64);
            let ink = [at, at + normal, at - normal]
                .into_iter()
                .filter(|&p| page.ink(p) > limit)
                .count();
            if ink >= 2 {
                consecutive = 0;
            } else {
                consecutive += 1;
                missing += 1;
                if consecutive >= 4 || missing * 8 > count {
                    return false;
                }
            }
        }
        true
    }

    fn extend(&self, page: &Page, lines: &mut [Stroke]) {
        for i in 0..lines.len() {
            let s = &lines[i];
            if s.weight < 45. {
                continue;
            }
            let delta = |at: f64, sign: f64| {
                let mut possible = vec![];
                for other in lines.iter() {
                    if other.weight < 45. {
                        continue;
                    }
                    let Some((x, y)) = s.intersection(other) else {
                        continue;
                    };
                    let d = (x - at) * sign;
                    let near = (other.weight.max(s.weight) * 0.55 + 30.).min(320.);
                    if (-near..=5500.).contains(&d)
                        && y >= -JOIN
                        && y <= other.len() + JOIN
                        && !other.contains_cut(y)
                        && !s.contains_cut(x)
                    {
                        possible.push(d);
                    }
                }
                possible.sort_unstable_by(|a, b| a.abs().total_cmp(&b.abs()));
                if let Some(&d) = possible.first() {
                    if d.abs() <= JOIN {
                        return 0.;
                    }
                    let goal = s.at(at + d * sign);
                    if d.abs() <= self.scale.max(10.) * 1.6
                        || self.continuous(page, s.at(at), goal, s.weight)
                    {
                        // Stop when another detected line already accounts
                        // for the continuation. Never extend across a cut.
                        if d > 0.
                            && lines.iter().enumerate().any(|(j, o)| {
                                i != j
                                    && s.dir().dot(o.dir()).abs() > 0.98
                                    && o.weight >= 45.
                                    && o.distance(s.at(at + sign * d * 0.6)) < s.weight * 0.36
                            })
                        {
                            return 0.;
                        }
                        return d;
                    }
                }
                0.
            };
            let (left, right) = (delta(0., -1.), delta(s.len(), 1.));
            if left == 0. && right == 0. {
                continue;
            }
            let mut adjusted = s.clone();
            adjusted.a = s.at(-left);
            adjusted.b = s.at(s.len() + right);
            for c in &mut adjusted.cuts {
                c.offset += left;
            }
            if adjusted.valid() {
                lines[i] = adjusted;
            }
        }
    }

    fn join_split(&self, page: &Page, lines: &mut Vec<Stroke>) {
        let mut i = 0;
        while i < lines.len() {
            let mut found = false;
            for j in i + 1..lines.len() {
                let (s, t) = (&lines[i], &lines[j]);
                if s.weight < 45.
                    || t.weight < 45.
                    || s.dir().perp_dot(t.dir()).abs() > 0.05
                    || (s.weight - t.weight).abs() > s.weight * 0.28
                {
                    continue;
                }
                let (m, k, p, q) = [
                    (false, false, s.b, t.a),
                    (true, false, s.a, t.a),
                    (false, true, s.b, t.b),
                    (true, true, s.a, t.b),
                ]
                .into_iter()
                .min_by(|a, b| a.2.distance(a.3).total_cmp(&b.2.distance(b.3)))
                .unwrap();
                let span = p.distance(q);
                if !(550.0..=3200.).contains(&span)
                    || (p - q).perp_dot(s.dir()).abs() > s.weight * 0.34
                {
                    continue;
                }
                let u = if m { s.clone().reversed() } else { s.clone() };
                let v = if k { t.clone().reversed() } else { t.clone() };
                if u.dir().dot(q - p) < 0. || v.dir().dot(q - p) < 0. {
                    continue;
                }
                let weight = (u.weight + v.weight) / 2.;
                let (x, swing) = page.symbol(p, q, weight);
                let scores = weights::OPENING.predict(&x).1;
                if !(scores[1] > 0.85 && x[9] > 0.12 || swing.is_some() && scores[0] > 0.75) {
                    continue;
                }
                let mut joined = Stroke {
                    a: u.a,
                    b: v.b,
                    weight,
                    cuts: vec![],
                };
                for piece in [&u, &v] {
                    for c in &piece.cuts {
                        joined.cuts.push(WallCut {
                            offset: joined.project(piece.at(c.offset)),
                            ..c.clone()
                        });
                    }
                }
                joined.cuts.push(WallCut {
                    height: None,
                    sill: None,
                    offset: joined.project((p + q) * 0.5),
                    width: span,
                    kind: OpeningKind::Door,
                    swing: None,
                });
                joined.cuts.sort_by(|a, b| a.offset.total_cmp(&b.offset));
                if !joined.valid() {
                    continue;
                }
                lines[i] = joined;
                lines.remove(j);
                found = true;
                break;
            }
            if !found {
                i += 1;
            }
        }
    }

    pub(super) fn repair(&self, commands: Vec<Command>, page: &Page) -> (Vec<Command>, usize) {
        if commands.is_empty() || commands.len() > 256 {
            return (commands, usize::MAX);
        }
        let mut lines = commands
            .into_iter()
            .map(|cmd| {
                let Command::AddWall {
                    a,
                    b,
                    thickness,
                    openings,
                } = cmd
                else {
                    unreachable!()
                };
                Stroke {
                    a,
                    b,
                    weight: thickness.unwrap_or(20.),
                    cuts: openings,
                }
            })
            .collect::<Vec<_>>();
        if self.options.openings {
            self.join_split(page, &mut lines);
        }
        // A slightly inclined stroke can be reported by both the axial
        // and oblique passes. Keep a single centreline through the joint.
        let prior = lines.clone();
        let mut i = 0;
        lines.retain(|s| {
            let index = i;
            i += 1;
            !s.cuts.is_empty()
                || !prior.iter().enumerate().any(|(j, o)| {
                    let margin = s.weight.min(o.weight) * 0.22;
                    j != index
                        && (o.len() > s.len() || o.len() == s.len() && j < index)
                        && o.dir().perp_dot(s.dir()).abs() < 0.035
                        && o.distance(s.a) <= margin
                        && o.distance(s.b) <= margin
                })
        });
        self.extend(page, &mut lines);
        let first_return = lines.len();
        if self.options.openings {
            self.short_returns(page, &mut lines);
        }
        self.extend(page, &mut lines);
        for s in &mut lines {
            page.refine(s);
        }
        (
            lines.into_iter().map(Stroke::command).collect(),
            first_return,
        )
    }
}

impl Page<'_> {
    /// JPEG ringing can move a fixed threshold several pixels inside a
    /// solid jamb. Locate the transition between solid ink and paper from
    /// the median of transverse samples, ignoring a narrow pane or leaf.
    fn edge_shift(&self, edge: Point, inward: Point, weight: f64) -> f64 {
        let step = self.scale / 2.;
        let reach = (weight * 0.72 / step).round().clamp(5., 46.) as i32;
        let normal = inward.perp() * weight * 0.04;
        let samples = (-reach..reach)
            .map(|i| {
                let p = edge + inward * ((i as f64 + 0.5) * step);
                let mut ink =
                    std::array::from_fn::<_, 17, _>(|k| self.ink(p + normal * (k as f64 - 8.)));
                *ink.select_nth_unstable_by(8, f32::total_cmp).1
            })
            .collect::<Vec<_>>();
        let half = reach as usize;
        let dark = samples[..half / 2].iter().sum::<f32>() / (half / 2) as f32;
        let light = samples[2 * half - half / 2..].iter().sum::<f32>() / (half / 2) as f32;
        if dark - light < 0.24 {
            return 0.;
        }
        let threshold = (dark + light) * 0.5;
        // Only the first transition out of the solid wall is the jamb.
        // Another dark stroke a few centimetres later can be the door leaf.
        let Some((i, pair)) = samples
            .windows(4)
            .enumerate()
            .find(|(_, s)| s[0] >= threshold && s[1] < threshold && s[2].min(s[3]) < threshold)
        else {
            return 0.;
        };
        let fraction = (pair[0] - threshold) / (pair[0] - pair[1]);
        let offset = (i as f64 + 0.5 - reach as f64 + f64::from(fraction)) * step;
        if offset.abs() < 0.22 * self.scale {
            0.
        } else {
            offset
        }
    }
    fn refine(&self, line: &mut Stroke) {
        if line.cuts.is_empty() || line.weight < 45. {
            return;
        }
        let dir = line.dir();
        let mut measured = line.clone();
        for c in &mut measured.cuts {
            let from = self.edge_shift(line.at(c.offset - c.width / 2.), dir, line.weight);
            let to = self.edge_shift(line.at(c.offset + c.width / 2.), -dir, line.weight);
            if (from.abs() + to.abs()) < 0.19 * c.width {
                c.width -= from + to;
                c.offset += (from - to) / 2.;
            }
        }
        if measured.valid() {
            *line = measured;
        }
    }
}
