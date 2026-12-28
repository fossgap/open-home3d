use super::*;

/// Position the lines once in paper coordinates so SVG text and the outlined
/// PDF/PNG glyphs use the same insertion point, leading and rotation.
impl Drawing {
    pub(super) fn note(&mut self, note: &Note) {
        let style = &note.style;
        let size = f64::from(style.size) * (25.4 / 72.);
        let angle = style.angle.to_radians();
        let face = font(style);
        let width = |line: &str| advance(&face, size, line);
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

fn advance(face: &ttf_parser::Face<'_>, size: f64, line: &str) -> f64 {
    let advance: u32 = line
        .chars()
        .filter_map(|ch| face.glyph_index(ch).or_else(|| face.glyph_index('?')))
        .filter_map(|g| face.glyph_hor_advance(g))
        .map(u32::from)
        .sum();
    f64::from(advance) * size / f64::from(face.units_per_em())
}

pub(super) fn font(style: &LabelStyle) -> ttf_parser::Face<'static> {
    let (bytes, index) = style.font.with_fallback(style.bold, style.italic);
    ttf_parser::Face::parse(bytes, index).expect("validated label font")
}

/// Keep legend headings, code and meaning columns aligned in paper units,
/// independent of zoom, the length of the code or edited plan lettering.
impl Drawing {
    pub(super) fn legend(&mut self, entries: &[&Note], margin: f64) -> usize {
        if margin < 49. || entries.is_empty() {
            return 0;
        }
        let style = LabelStyle {
            align: LabelAlign::Left,
            background: None,
            color: INK,
            size: 8,
            ..Default::default()
        };
        let face = font(&style);
        let size = f64::from(style.size) * (25.4 / 72.);
        let pitch = size * 1.2;
        let width = (margin - 19.).min(105.);
        let codes = LabelStyle {
            bold: true,
            ..style.clone()
        };
        let bold = font(&codes);
        let gap = entries
            .iter()
            .filter_map(|n| n.code.as_deref())
            .map(|code| advance(&bold, size, code))
            .fold(8., f64::max)
            + 2.5;
        let mut rows = entries.iter().copied().peekable();
        for x in [self.page.x - margin + 10., 9.] {
            if rows.peek().is_none() {
                break;
            }
            let mut title = (*rows.peek().unwrap()).clone();
            title.text = "Legend".into();
            title.style = LabelStyle {
                size: 11,
                ..codes.clone()
            };
            title.pos = (pt(x, 31.) - self.offset) * self.scale;
            self.note(&title);
            self.marks.push(Mark::Path {
                points: vec![pt(x, 35.), pt(x + width, 35.)],
                voids: vec![],
                fill: None,
                stroke: DIM,
                weight: 0.22,
            });
            let mut y = 38.;
            while let Some(&note) = rows.peek() {
                let mut lines = vec![String::new()];
                for word in note.text.split_whitespace() {
                    let line = lines.last_mut().unwrap();
                    if !line.is_empty() {
                        if advance(&face, size, &format!("{line} {word}")) > width - gap {
                            lines.push(String::new());
                        } else {
                            line.push(' ');
                        }
                    }
                    // Break long words or product codes at character boundaries.
                    for c in word.chars() {
                        let line = lines.last_mut().unwrap();
                        if advance(&face, size, line) + advance(&face, size, &c.to_string())
                            > width - gap
                        {
                            lines.push(String::new());
                        }
                        lines.last_mut().unwrap().push(c);
                    }
                }
                let h = pitch * lines.len() as f64;
                if y + h > self.page.y - 24. {
                    break;
                }
                let mut label = note.clone();
                label.text = note.code.clone().unwrap_or_default();
                label.style = LabelStyle {
                    color: note.style.color,
                    ..codes.clone()
                };
                label.pos = (pt(x, y + pitch * 0.5) - self.offset) * self.scale;
                self.note(&label);
                label.text = lines.join("\n");
                label.style = style.clone();
                label.pos = (pt(x + gap, y + h * 0.5) - self.offset) * self.scale;
                self.note(&label);
                y += h + 2.35;
                rows.next();
            }
        }
        entries.len() - rows.len()
    }
}
