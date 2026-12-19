use super::*;

impl Project {
    pub(super) fn measure_trim(
        &self,
        estimate: &mut Estimate,
        index: usize,
        w: &Wall,
        runs: &[WallRun],
        cuts: &ThroughCuts,
    ) {
        if w.baseboards.left.is_none() && w.baseboards.right.is_none() {
            return;
        }
        let cells = cuts.cells(w);
        for &run in runs {
            if run.room.is_none() && !self.pricing.outside {
                continue;
            }
            let Some(board) = w.baseboards.side(run.side) else {
                continue;
            };
            let mut intervals = vec![];
            let mut area = 0.;
            for c in cells
                .iter()
                .filter(|c| c.right > run.from && c.left < run.to)
                .flat_map(|&c| board.sections(c))
            {
                let (a, b) = (run.from.max(c.left), run.to.min(c.right));
                if b <= a {
                    continue;
                }
                let h0 = c.top[0] - c.bottom;
                let slope = (c.top[1] - c.end_bottom - h0) / (c.right - c.left);
                area += (b - a) * (h0 + slope * ((a + b) * 0.5 - c.left));
                intervals.push((a, b));
            }
            if area <= 0. {
                continue;
            }
            intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut last = 0_f64;
            let mut length = 0.;
            for (a, b) in intervals {
                length += (b - last.max(a)).max(0.);
                last = last.max(b);
            }
            let scale = w.face_scale(run.side);
            length *= scale * 0.001;
            area *= scale * 1e-6;
            if length < 1e-8 {
                continue;
            }
            let paint = board.surface.as_ref().unwrap_or_else(|| w.face(run.side));
            let m = self.material(
                estimate,
                Work::Baseboard,
                paint,
                Some([board.thickness, board.height]),
            );
            m.area += area;
            m.length += length;
            m.uses.push(Use {
                level: index,
                room: run.room,
                wall: Some((w.id, run.side)),
                area,
                length,
                pieces: None,
            });
        }
    }
}
