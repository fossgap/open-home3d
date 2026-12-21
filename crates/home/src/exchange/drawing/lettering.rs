use super::*;

/// Position the lines once in paper coordinates so SVG text and the outlined
/// PDF/PNG glyphs use the same insertion point, leading and rotation.
impl Drawing {
    pub(super) fn note(&mut self, note: &Note) {
        let style = &note.style;
        let size = f64::from(style.size) * (25.4 / 72.);
        let angle = style.angle.to_radians();
        let face = font(style);
        let width = |line: &str| {
            let advance: u32 = line
                .chars()
                .filter_map(|ch| face.glyph_index(ch).or_else(|| face.glyph_index('?')))
                .filter_map(|g| face.glyph_hor_advance(g))
                .map(u32::from)
                .sum();
            f64::from(advance) * size / f64::from(face.units_per_em())
        };
        let lines: Vec<_> = note
            .text
            .split('\n')
            .map(|s| {
                let text = s.trim_end_matches('\r');
                (text, width(text))
            })
            .collect();
        let w = lines.iter().map(|(_, w)| *w).fold(0., f64::max);
        let line_height = size * 1.2;
        let h = line_height * lines.len() as f64;
        let align = match style.align {
            LabelAlign::Left => 0.5,
            LabelAlign::Center => 0.,
            LabelAlign::Right => -0.5,
        };
        let origin = self.point(note.pos);
        if let Some(color) = style.background {
            let center = origin + rotate(pt(w * align, 0.), angle);
            let block = pt(w + size * 0.6, h + size * 0.24);
            self.marks.push(Mark::Path {
                points: rectangle(center, block, angle).to_vec(),
                voids: vec![],
                fill: Some(color),
                stroke: color,
                weight: 0.01,
            });
        }
        for (i, (line, width)) in lines.into_iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let y = line_height * (i as f64 + 0.5) - h * 0.5;
            let at = origin + rotate(pt(width * align, y), angle);
            self.marks.push(Mark::Label {
                at,
                text: line.to_string(),
                size,
                style: Some(style.clone()),
            });
            if style.underline {
                self.marks.push(Mark::Path {
                    points: [-0.5, 0.5]
                        .map(|x| at + rotate(pt(width * x, size * 0.46), angle))
                        .to_vec(),
                    voids: vec![],
                    fill: None,
                    stroke: style.color,
                    weight: size * 0.055,
                });
            }
        }
    }
}

pub(super) fn font(style: &LabelStyle) -> ttf_parser::Face<'static> {
    let (bytes, index) = style.font.with_fallback(style.bold, style.italic);
    ttf_parser::Face::parse(bytes, index).expect("validated label font")
}
