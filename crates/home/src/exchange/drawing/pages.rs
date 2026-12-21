use super::*;

#[derive(Clone, Copy)]
pub(super) struct Info {
    pub level: usize,
    pub view: SheetView,
    pub all: bool,
    pub book: bool,
    pub second: bool,
}
impl SheetView {
    pub fn label(self) -> &'static str {
        match self {
            Self::Plan => "Plan",
            Self::South => "South elevation",
            Self::East => "East elevation",
            Self::North => "North elevation",
            Self::West => "West elevation",
            Self::Section => "Section",
            Self::Set => "Drawing set",
        }
    }
}
impl Info {
    pub fn cut(self, sheet: Paper) -> (&'static str, f64, f64) {
        if self.second {
            ("B", sheet.angle + 90., sheet.section_b)
        } else {
            ("A", sheet.angle, sheet.section)
        }
    }
    pub fn title(self, p: &Project) -> String {
        let name = if self.view == SheetView::Section {
            let tag = if self.second { "B" } else { "A" };
            format!("Section {tag}–{tag}")
        } else {
            self.view.label().into()
        };
        if self.all && self.view != SheetView::Plan {
            format!("All floors   /   {name}")
        } else {
            format!("{}   /   {name}", p.levels[self.level].name)
        }
    }
}
impl Paper {
    pub fn pages(self, p: &Project, all: bool) -> usize {
        let floors = if all { p.levels.len() } else { 1 };
        match self.view {
            SheetView::Plan => floors,
            SheetView::Set => floors + 6,
            _ => 1,
        }
    }
    pub fn page_title(self, p: &Project, level: usize, all: bool, number: usize) -> Result<String> {
        Ok(self.info(p, level, all, number)?.title(p))
    }
    pub(super) fn info(self, p: &Project, level: usize, all: bool, number: usize) -> Result<Info> {
        if level >= p.levels.len() || number >= self.pages(p, all) {
            return Err("Select an available sheet.".into());
        }
        if !(0.0..=1.).contains(&self.section)
            || !(0.0..=1.).contains(&self.section_b)
            || !self.angle.is_finite()
            || self.angle.abs() > 360.
        {
            return Err(
                "Use cut positions between 0 and 1 and angles between -360 and 360 degrees.".into(),
            );
        }
        let book = self.view == SheetView::Set;
        let floors = if all { p.levels.len() } else { 1 };
        let view = if !book {
            self.view
        } else if number < floors {
            SheetView::Plan
        } else {
            [
                SheetView::South,
                SheetView::East,
                SheetView::North,
                SheetView::West,
                SheetView::Section,
                SheetView::Section,
            ][number - floors]
        };
        let level = if all && view == SheetView::Plan {
            let mut floors: Vec<_> = (0..p.levels.len()).collect();
            floors.sort_by(|&a, &b| p.levels[a].elevation.total_cmp(&p.levels[b].elevation));
            floors[number]
        } else {
            level
        };
        Ok(Info {
            level,
            view,
            all,
            book,
            second: book && number == floors + 5,
        })
    }
    pub fn pdf(self, p: &Project, level: usize, all: bool) -> Result<Vec<u8>> {
        let count = self.pages(p, all);
        let mut book = Pdf::new(count);
        for n in 0..count {
            let page = Drawing::page(p, level, self, all, n)
                .map_err(|e| format!("Sheet {} of {count}. {e}", n + 1))?;
            book.page(&page);
            if book.out.len() > 256 * 1024 * 1024 {
                return Err(
                    "The PDF exceeds 256 MiB. Export individual sheets or fewer levels.".into(),
                );
            }
        }
        Ok(book.finish())
    }
}
pub(super) fn levels(p: &Project, idx: usize, all: bool) -> impl Iterator<Item = &Level> {
    p.levels
        .iter()
        .enumerate()
        .filter(move |(n, _)| all || *n == idx)
        .map(|(_, l)| l)
}
pub(super) fn plan_bounds(p: &Project, idx: usize, all: bool) -> (Point, Point) {
    bounds(levels(p, idx, all).flat_map(|l| {
        let (lo, hi) = l.bounds();
        [lo, hi]
    }))
    .unwrap_or_default()
}
pub(super) fn cut_depth(lo: Point, hi: Point, toward: Point, position: f64) -> f64 {
    let span = (hi - lo).dot(toward.abs());
    ((lo + hi) * 0.5).dot(toward) + (position - 0.5) * span
}
impl Drawing {
    /// The same origin, extents and cut depth are used on each storey.
    pub(super) fn section_guides(&mut self, lo: Point, hi: Point, paper: Paper) {
        let s = self.scale;
        for (tag, angle, t) in [
            ("A", paper.angle, paper.section),
            ("B", paper.angle + 90., paper.section_b),
        ] {
            let right = Point::from_angle(angle.to_radians());
            let toward = right.perp();
            let at = toward * cut_depth(lo, hi, toward, t);
            let mut start = f64::NEG_INFINITY;
            let mut end = f64::INFINITY;
            for k in 0..2 {
                if right[k].abs() > 1e-8 {
                    let a = (lo[k] - at[k] - 15. * s) / right[k];
                    let b = (hi[k] - at[k] + 15. * s) / right[k];
                    start = start.max(a.min(b));
                    end = end.min(a.max(b));
                }
            }
            let a = at + right * start;
            let b = at + right * end;
            let color = [138, 69, 41];
            let length = b.distance(a);
            // Break the line around room names, dimension labels and notes.
            let labels: Vec<_> = self
                .marks
                .iter()
                .filter_map(|m| {
                    let Mark::Label {
                        at,
                        text,
                        size,
                        style,
                    } = m
                    else {
                        return None;
                    };
                    let radius = pt(text.chars().count() as f64 * 0.31, 0.58) * *size + Point::ONE;
                    let radius = if let Some(style) = style {
                        let (s, c) = style.angle.to_radians().sin_cos();
                        radius * c.abs() + pt(radius.y, radius.x) * s.abs()
                    } else {
                        radius
                    };
                    let delta = *at - self.point(a);
                    if delta.dot(toward).abs() > radius.dot(toward.abs()) {
                        return None;
                    }
                    let along = delta.dot(right);
                    let half = radius.dot(right.abs());
                    Some(((along - half) * s, (along + half) * s))
                })
                .collect();
            let mut u = 0.;
            while u < length {
                if !labels.iter().any(|&(from, to)| u < to && u + 6. * s > from) {
                    self.path(
                        &[a + right * u, a + right * (u + 6. * s).min(length)],
                        None,
                        color,
                        0.235,
                    );
                }
                u += 9. * s;
            }
            for (p, sign) in [(a, -1.), (b, 1.)] {
                self.path(&[p + toward * s * 4., p - toward * s], None, color, 0.37);
                self.path(
                    &[p - toward * 2.7 * s, p + right * s, p - right * s],
                    Some(color),
                    color,
                    0.18,
                );
                self.label(self.point(p) + right * 4.6 * sign, tag.into(), 3.4)
            }
        }
    }
}
pub(super) struct Pdf {
    out: String,
    offsets: Vec<usize>,
}
impl Pdf {
    pub(super) fn new(count: usize) -> Self {
        let mut pdf = Self {
            out: String::from("%PDF-1.4\n"),
            offsets: Vec::new(),
        };
        pdf.object("<< /Type /Catalog /Pages 2 0 R >>");
        let kids = (0..count)
            .map(|n| format!("{} 0 R", 3 + n * 2))
            .collect::<Vec<_>>()
            .join(" ");
        pdf.object(&format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>"));
        pdf
    }
    fn object(&mut self, data: &str) {
        self.offsets.push(self.out.len());
        let _ = writeln!(self.out, "{} 0 obj\n{data}\nendobj", self.offsets.len());
    }
    pub(super) fn page(&mut self, d: &Drawing) {
        let unit = 72. / 25.4;
        let stream = d.stream();
        self.object(&format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.6} {:.6}] /Resources << >> /Contents {} 0 R >>",d.page.x*unit,d.page.y*unit,self.offsets.len()+2));
        self.object(&format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        ))
    }
    pub(super) fn finish(mut self) -> Vec<u8> {
        let start = self.out.len();
        let size = self.offsets.len() + 1;
        let _ = writeln!(self.out, "xref\n0 {size}\n0000000000 65535 f ");
        for pos in self.offsets {
            let _ = writeln!(self.out, "{pos:010} 00000 n ");
        }
        let _ = writeln!(
            self.out,
            "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
        );
        self.out.into_bytes()
    }
}
