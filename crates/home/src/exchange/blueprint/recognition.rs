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

fn best(output: [f32; 3]) -> usize {
    (0..3)
        .max_by(|a, b| output[*a].total_cmp(&output[*b]))
        .unwrap()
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
                    let mark = [ScanMark::Wall, ScanMark::Furniture, ScanMark::Dimension][best(p)];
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
                    let along = (*b - *a).normalize_or_zero();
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
                        wall_score: p[0],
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
