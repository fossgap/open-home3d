use super::*;
use features::Page;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanMark {
    Wall,
    Furniture,
    Dimension,
}

/// The scores describe the source pixels, including after a human has
/// corrected a wall. They never enter the editable or saved geometry.
#[derive(Clone, Debug, Serialize)]
pub struct Recognition {
    pub mark: ScanMark,
    pub wall_score: f32,
    pub opening_scores: Vec<f32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TraceCandidate {
    pub enabled: bool,
    pub command: Command,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recognition: Option<Recognition>,
}

/// Offer a second pass without automatically filling an intentional break.
/// The real scan still checks neighbouring junctions, ink and fitted widths.
pub fn has_opening_gaps(candidates: &[TraceCandidate]) -> bool {
    let segments = candidates
        .iter()
        .filter(|c| c.enabled)
        .filter_map(|c| {
            let Command::AddWall { a, b, .. } = c.command else {
                return None;
            };
            Some((a, b, (b - a).normalize_or_zero()))
        })
        .collect::<Vec<_>>();
    for (i, &(a, b, axis)) in segments.iter().enumerate() {
        for &(c, d, next) in &segments[i + 1..] {
            if axis.perp_dot(next).abs() > 0.045 {
                continue;
            }
            // Either endpoint can face the gap on a turned drawing.
            let (start, end) = if axis.dot(next) > 0. { (c, d) } else { (d, c) };
            for gap in [start - b, a - end] {
                if (550. ..=3200.).contains(&gap.dot(axis)) && gap.perp_dot(axis).abs() <= 45. {
                    return true;
                }
            }
        }
    }
    false
}

fn best(output: [f32; 3]) -> usize {
    (0..3)
        .max_by(|a, b| output[*a].total_cmp(&output[*b]))
        .unwrap()
}

impl Page<'_> {
    /// With opening inference, a three-block scale can look like a short
    /// wall with a doorway. Require continuous fine rails across the gap,
    /// an empty centre and a location in the page margin before excluding it.
    fn framed_gap(&self, a: Point, along: Point, width: f64, cut: &WallCut) -> bool {
        let centre = a + along * cut.offset;
        let px = (centre - self.origin) / self.scale;
        let u = px.x / f64::from(self.gray.width());
        let v = px.y / f64::from(self.gray.height());
        if (0.12..0.88).contains(&u) && (0.12..0.88).contains(&v) {
            return false;
        }
        let normal = along.perp();
        let radius = width * 0.45;
        let pixels = (width * 0.13 / self.scale).ceil().clamp(1., 12.) as i32;
        [-0.38, -0.19, 0., 0.19, 0.38].into_iter().all(|t| {
            let p = centre + along * (cut.width * t);
            self.ink(p) < 0.25
                && [-radius, radius].into_iter().all(|edge| {
                    (-pixels..=pixels)
                        .any(|i| self.ink(p + normal * (edge + self.scale * f64::from(i))) > 0.4)
                })
        })
    }

    /// Scale bars have rails like a double-outline wall, but the interiors
    /// of equally spaced blocks alternate between paper and solid ink.
    /// Test both directions without assuming a page size, border or units.
    fn scale_bar_contrast(&self, a: Point, b: Point, width: f64) -> f32 {
        let length = a.distance(b);
        if width < self.scale * 4. || length < width * 8. {
            return 0.;
        }
        let axis = b - a;
        let across = axis.normalize_or_zero().perp() * (width * 0.19);
        let mut contrast = 0_f32;
        for steps in 3..=10 {
            if length < f64::from(steps) * width * 1.5 {
                break;
            }
            let mut light = [1_f32; 2];
            let mut dark = [0_f32; 2];
            for block in 0..steps {
                let i = (block % 2) as usize;
                for t in [0.2, 0.5, 0.8] {
                    let p = a + axis * ((f64::from(block) + t) / f64::from(steps));
                    let value = (self.ink(p) + self.ink(p + across) + self.ink(p - across)) / 3.;
                    light[i] = light[i].min(value);
                    dark[i] = dark[i].max(value);
                }
            }
            // The lightest sample of one group must be distinctly darker
            // than the darkest sample of the other, including the end cells.
            contrast = contrast.max(light[0] - dark[1]).max(light[1] - dark[0]);
        }
        contrast
    }
}

impl Scan {
    pub(super) fn recognize(&self, commands: Vec<Command>, origin: Point) -> Vec<TraceCandidate> {
        let page = Page {
            gray: &self.gray,
            origin,
            scale: self.scale,
        };
        let (commands, first_return) = if self.options.recognize {
            self.repair(commands, &page)
        } else {
            (commands, usize::MAX)
        };
        // With less than a four-sided enclosure there may be no useful
        // context. Keep sparse marks such as unpaired parallel outlines.
        let sparse = commands.len() < 4;
        let inputs = if self.options.recognize {
            page.lines(&commands)
        } else {
            vec![]
        };
        let mut candidates = commands
            .into_iter()
            .enumerate()
            .map(|(i, mut command)| {
                let mut enabled = true;
                let recognition = self.options.recognize.then(|| {
                    let p = weights::WALL.predict(&inputs[i]).1;
                    let mut mark =
                        [ScanMark::Wall, ScanMark::Furniture, ScanMark::Dimension][best(p)];
                    let mut wall_score = p[0];
                    // Keep borderline candidates. A missed wall can open several
                    // rooms at once, so err on the side of letting users decide.
                    // Reject a second stroke entirely inside an existing
                    // thicker run, including the edge of a filled wall.
                    let duplicate = inputs[i][15] > 0.5;
                    // Jambs supported by a recognised opening have already
                    // passed both symbol and connectivity checks.
                    enabled = sparse || i >= first_return || !duplicate && p[0] >= 0.28;
                    let Command::AddWall {
                        a,
                        b,
                        thickness,
                        openings,
                    } = &mut command
                    else {
                        unreachable!()
                    };
                    // Joins or branches are evidence for a real boundary.
                    let along = (*b - *a).normalize_or_zero();
                    if inputs[i][12] == 0.
                        && inputs[i][14] == 0.
                        && let Some(width) = *thickness
                        && (openings.is_empty()
                            || (!sparse
                                && openings
                                    .iter()
                                    .all(|cut| page.framed_gap(*a, along, width, cut))))
                    {
                        let contrast = page.scale_bar_contrast(*a, *b, width);
                        if contrast > 0.5 {
                            mark = ScanMark::Dimension;
                            wall_score *= 1. - contrast;
                            enabled = false;
                        }
                    }
                    let mut opening_scores = vec![];
                    for c in openings {
                        let center = *a + along * c.offset;
                        let wing = along * (c.width * 0.5);
                        let (x, swing) = page.symbol(
                            center - wing,
                            center + wing,
                            thickness.unwrap_or(THICKNESS),
                        );
                        let output = weights::OPENING.predict(&x).1;
                        // A coherent swing and leaf disambiguate a faint
                        // wide door when a compressed scan looks blank.
                        let index = if swing.is_some()
                            && output[0] > 0.13
                            && x[12].max(x[13]) > 0.16
                            && x[14].max(x[15]) > 0.17
                        {
                            0
                        } else {
                            best(output)
                        };
                        c.kind =
                            [OpeningKind::Door, OpeningKind::Window, OpeningKind::Passage][index];
                        if c.kind == OpeningKind::Door {
                            c.swing = swing;
                        }
                        opening_scores.push(output[index]);
                    }
                    Recognition {
                        mark,
                        wall_score,
                        opening_scores,
                    }
                });
                if !self.options.thickness
                    && let Command::AddWall { thickness, .. } = &mut command
                {
                    *thickness = None;
                }
                TraceCandidate {
                    enabled,
                    command,
                    recognition,
                }
            })
            .collect::<Vec<_>>();
        // A very short return can look like furniture on its own. Preserve
        // it if it anchors an opening and meets a second structural stroke.
        let structural = candidates
            .iter()
            .filter(|c| c.enabled)
            .filter_map(|c| {
                if let Command::AddWall { a, b, openings, .. } = &c.command {
                    Some((*a, *b, !openings.is_empty()))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        for candidate in &mut candidates {
            if let Command::AddWall {
                a,
                b,
                thickness: Some(t),
                ..
            } = candidate.command
                && !candidate.enabled
                && t >= 45.
                && a.distance(b) <= 1650.
                && candidate
                    .recognition
                    .as_ref()
                    .is_some_and(|r| r.wall_score >= 0.1)
            {
                let contact = |p: Point, door: bool| {
                    structural.iter().any(|&(u, v, has_cut)| {
                        (!door || has_cut) && segment_projection(p, u, v).1 < JOIN
                    })
                };
                if contact(a, false) && contact(b, false) && (contact(a, true) || contact(b, true))
                {
                    candidate.enabled = true;
                }
            }
        }
        // A sparse or unconventional drawing should still offer its strokes.
        if !candidates.iter().any(|c| c.enabled) {
            for c in &mut candidates {
                c.enabled = true;
            }
        }
        candidates
    }
}
