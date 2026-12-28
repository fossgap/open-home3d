//! A door between two returns may leave only a few centimetres of wall.
//! Search the negative space instead of requiring a long stroke on each side.
use super::*;

struct Gap {
    left: u32,
    right: u32,
    first: u32,
    last: u32,
    before: u32,
    after: u32,
}

impl Scan {
    fn gaps(&self, vertical: bool) -> Vec<Gap> {
        let (w, h) = self.gray.dimensions();
        let (w, h) = if vertical { (h, w) } else { (w, h) };
        let mask = self.mask(vertical, w, h, (45. / self.scale).ceil().max(1.) as u32);
        let mut groups = Vec::<Gap>::new();
        let tolerance = (25. / self.scale).ceil().clamp(1., 5.) as u32;
        for (row, data) in mask.chunks_exact(w as usize).enumerate() {
            let y = row as u32;
            let mut last = None;
            let mut x = 0;
            while x < w {
                while x < w && !data[x as usize] {
                    x += 1;
                }
                let start = x;
                while x < w && data[x as usize] {
                    x += 1;
                }
                let depth = x - start;
                if depth as f64 * self.scale < 40. {
                    continue;
                }
                if let Some((left, before)) = last
                    && (550.0..=3200.).contains(&((start - left) as f64 * self.scale))
                {
                    if let Some(g) = groups.iter_mut().rev().take(80).find(|g| {
                        g.last + 1 == y
                            && g.left.abs_diff(left) <= tolerance
                            && g.right.abs_diff(start) <= tolerance
                    }) {
                        g.last = y;
                        g.before = g.before.min(before);
                        g.after = g.after.min(depth);
                    } else if groups.len() < 8192 {
                        groups.push(Gap {
                            left,
                            right: start,
                            first: y,
                            last: y,
                            before,
                            after: depth,
                        });
                    }
                }
                last = Some((x, depth));
            }
        }
        groups
    }

    fn anchorage(
        &self,
        page: &Page,
        lines: &[Stroke],
        end: Point,
        direction: Point,
        reach: f64,
        thickness: f64,
    ) -> Option<(Point, Option<Stroke>)> {
        let axis = Stroke {
            a: end,
            b: end + direction * reach,
            weight: thickness,
            cuts: vec![],
        };
        let candidate = lines
            .iter()
            .filter(|v| v.weight >= 45.)
            .filter_map(|v| {
                let (t, u) = axis.intersection(v)?;
                let margin = thickness * 0.55 + 35.;
                if !(-15. ..=reach.min(1500.) + 60.).contains(&t)
                    || !(-margin..=v.len() + margin).contains(&u)
                    || v.contains_cut(u)
                {
                    return None;
                }
                let at = if u.abs() < margin * 0.45 {
                    v.a
                } else if (u - v.len()).abs() < margin * 0.45 {
                    v.b
                } else {
                    axis.at(t)
                };
                if t > 100. && !self.continuous(page, end + direction * 20., at, thickness * 0.6) {
                    return None;
                }
                Some((t, at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, at)) = candidate {
            return Some((at, None));
        }
        // A slightly inclined return can leave the scan row before its
        // next junction. Prefer the actual fitted endpoint if it is close.
        if let Some(at) = lines
            .iter()
            .filter(|v| v.weight >= 45. && v.dir().dot(direction).abs() > 0.98)
            .flat_map(|v| [v.a, v.b])
            .filter(|&p| {
                let d = p - end;
                (20. ..=reach.min(600.) + 40.).contains(&d.dot(direction))
                    && d.perp_dot(direction).abs() < thickness * 0.7
                    && self.continuous(page, end + direction * 15., p, thickness * 0.45)
            })
            .min_by(|a, b| a.distance(end).total_cmp(&b.distance(end)))
        {
            return Some((at, None));
        }
        // A recessed entry can have a short return at right angles to
        // the opening. It must reach an existing stroke across solid ink.
        if reach < thickness * 0.6 || reach > 850. {
            return None;
        }
        let corner = end + direction * (reach - thickness / 2.);
        let arm = Stroke {
            a: corner,
            b: corner + direction.perp(),
            weight: thickness,
            cuts: vec![],
        };
        let next = lines
            .iter()
            .filter(|v| v.weight >= 45.)
            .filter_map(|v| {
                let (t, u) = arm.intersection(v)?;
                let margin = thickness * 0.55;
                if !(100. ..=900.).contains(&t.abs())
                    || !(-margin..=v.len() + margin).contains(&u)
                    || v.contains_cut(u)
                {
                    return None;
                }
                let at = arm.at(t);
                self.continuous(page, corner, at, thickness * 0.8)
                    .then_some((t.abs(), at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((corner, Some(Stroke { b: next.1, ..arm })))
    }

    pub(super) fn short_returns(&self, page: &Page, lines: &mut Vec<Stroke>) {
        let substantial = |v: &&Stroke| v.weight >= 45.;
        let total: f64 = lines.iter().filter(substantial).map(Stroke::len).sum();
        let aligned: f64 = lines
            .iter()
            .filter(substantial)
            .filter(|v| v.dir().abs().min_element() < 0.08)
            .map(Stroke::len)
            .sum();
        if aligned < 0.7 * total || total < 1200. {
            return;
        }
        let mut attempts = 0;
        for vertical in [false, true] {
            let axis = if vertical { Point::Y } else { Point::X };
            for gap in self.gaps(vertical) {
                let px = |v: u32| v as f64 * self.scale;
                let top = px(gap.first);
                let bottom = px(gap.last + 1);
                let span = bottom - top;
                let width = px(gap.right - gap.left);
                let before = px(gap.before);
                let after = px(gap.after);
                if !(30. ..=3800.).contains(&span) || gap.last - gap.first < 2 {
                    continue;
                }
                let thickness = if span < 420. {
                    span.max(60.)
                } else {
                    before.min(after).clamp(60., 250.)
                };
                let point = |u, v| page.origin + if vertical { pt(v, u) } else { pt(u, v) };
                for y in [top + thickness.min(span) * 0.5, bottom - thickness * 0.5]
                    .into_iter()
                    .take(if span >= 420. { 2 } else { 1 })
                {
                    let left = point(px(gap.left), y);
                    let right = point(px(gap.right), y);
                    let mid = (left + right) * 0.5;
                    if lines.iter().any(|v| {
                        v.dir().dot(axis).abs() > 0.93 && v.distance(mid) < thickness.max(160.)
                    }) {
                        continue;
                    }
                    if attempts > 512 || lines.len() > 253 {
                        return;
                    }
                    attempts += 1;
                    let (x, swing) = page.symbol(left, right, thickness);
                    let prediction = weights::OPENING.predict(&x).1;
                    // Two crossing walls can bound a gap with no projecting jambs.
                    // In that case a faint arc from a nearby fixture is not enough
                    // to close off a room. Keep clearly drawn full-width doors.
                    let flush = |p| {
                        lines.iter().filter(substantial).any(|v| {
                            v.dir().dot(axis).abs() < 0.25
                                && v.distance(p) <= v.weight * 0.5 + self.scale * 1.5
                        })
                    };
                    let clear_door = prediction[0] > 0.97;
                    let recessed =
                        span < 340. && before.max(after) < 400. && x[12] > 0.16 && clear_door;
                    let hinged = swing.is_some()
                        && prediction[0] > 0.75
                        && x[12].max(x[13]) > 0.18
                        && (clear_door || !flush(left) || !flush(right));
                    let sliding = span < 420. && prediction[1] > 0.94 && x[9] > 0.23;
                    if !(recessed || hinged || sliding) {
                        continue;
                    }
                    let Some((a, start)) =
                        self.anchorage(page, lines, left, -axis, before, thickness)
                    else {
                        continue;
                    };
                    let Some((b, end)) = self.anchorage(page, lines, right, axis, after, thickness)
                    else {
                        continue;
                    };
                    if a.distance(b) < self.options.min_mm {
                        continue;
                    }
                    let piece = Stroke {
                        a,
                        b,
                        weight: thickness,
                        cuts: vec![WallCut {
                            height: None,
                            sill: None,
                            offset: mid.distance(a),
                            width,
                            kind: OpeningKind::Door,
                            swing: None,
                        }],
                    };
                    if !piece.valid() {
                        continue;
                    }
                    for arm in [start, end].into_iter().flatten() {
                        if !lines.iter().any(|other| {
                            other.weight >= arm.weight * 0.65
                                && other.distance(arm.a) < 25.
                                && other.distance(arm.b) < 25.
                        }) {
                            lines.push(arm);
                        }
                    }
                    lines.push(piece);
                }
            }
        }
    }
}
