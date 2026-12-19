use crate::*;
use std::fmt::Write as _;
use tiny_skia as sk;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetView {
    Plan,
    South,
    Section,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub size: [f64; 2],
    pub landscape: bool,
    pub scale: f64,
    pub view: SheetView,
    pub section: f64,
}
impl Default for Paper {
    fn default() -> Self {
        Self {
            size: [210., 297.],
            landscape: true,
            scale: 50.,
            view: SheetView::Plan,
            section: 0.5,
        }
    }
}
impl Paper {
    pub fn dimensions(self) -> Point {
        if self.landscape {
            pt(self.size[1], self.size[0])
        } else {
            self.size.into()
        }
    }
}
const INK: Paint = [31, 48, 67];
const DIM: Paint = [69, 93, 119];
#[derive(Clone, Debug)]
pub enum Mark {
    Path {
        points: Vec<Point>,
        fill: Option<Paint>,
        stroke: Paint,
        weight: f64,
    },
    Label {
        at: Point,
        text: String,
        size: f64,
    },
}
#[derive(Debug)]
pub struct Drawing {
    pub page: Point,
    pub marks: Vec<Mark>,
    pub scale: f64,
    pub offset: Point,
}
impl Drawing {
    pub fn point(&self, p: Point) -> Point {
        p / self.scale + self.offset
    }
    fn path(&mut self, pts: &[Point], fill: Option<Paint>, stroke: Paint, weight: f64) {
        self.marks.push(Mark::Path {
            points: pts.iter().map(|p| self.point(*p)).collect(),
            fill,
            stroke,
            weight,
        });
    }
    fn label(&mut self, at: Point, text: String, size: f64) {
        self.marks.push(Mark::Label { at, text, size })
    }
    fn dimension(&mut self, a: Point, b: Point, imperial: bool) {
        let dir = (b - a).normalize_or_zero();
        let tick = (dir + dir.perp()) * self.scale * 0.8;
        self.path(&[a, b], None, DIM, 0.18);
        for p in [a, b] {
            self.path(&[p - tick, p + tick], None, DIM, 0.2)
        }
        self.label(
            self.point((a + b) * 0.5) + pt(0., -2.),
            length_text(a.distance(b), imperial),
            2.65,
        )
    }
    pub fn new(p: &Project, idx: usize, paper: Paper) -> Result<Self> {
        let l = p.levels.get(idx).ok_or("Select a level")?;
        let page = paper.dimensions();
        if !(1.0..=5000.).contains(&paper.scale)
            || !page.is_finite()
            || page.min_element() < 60.
            || page.max_element() > 2000.
        {
            return Err("Invalid paper size or drawing scale".into());
        }
        let (mut lo, mut hi) = l.bounds();
        let cut = lo.y + (hi.y - lo.y) * paper.section.clamp(0., 1.);
        if paper.view != SheetView::Plan {
            lo.y = -l
                .walls
                .iter()
                .map(|w| w.height.max(w.end_height))
                .fold(HEIGHT, f64::max);
            hi.y = 0.;
        }
        let extent = (hi - lo) / paper.scale;
        if extent.x > page.x - 42. || extent.y > page.y - 52. {
            return Err(format!(
                "Plan does not fit. Choose a larger sheet or use 1:{:.0} or smaller.",
                ((hi - lo).x / (page.x - 42.))
                    .max((hi - lo).y / (page.y - 52.))
                    .ceil()
            ));
        }
        let mut d = Self {
            page,
            marks: vec![],
            scale: paper.scale,
            offset: page * 0.5 - (lo + hi) * 0.5 / paper.scale,
        };
        let imp = p.imperial;
        let name = match paper.view {
            SheetView::Plan => "Plan",
            SheetView::South => "South elevation",
            SheetView::Section => "Section",
        };
        d.label(
            pt(page.x / 2., 10.),
            format!("{}   /   {}   /   {name}", p.name, l.name),
            4.3,
        );
        d.label(
            pt(page.x / 2., page.y - 9.),
            format!(
                "Open Home 3D     1:{:.0}     Print at 100%     {}",
                paper.scale,
                area_text(l.area(), imp)
            ),
            3.,
        );
        if paper.view == SheetView::Plan {
            let flights: Vec<_> = p
                .stairways()
                .into_iter()
                .filter(|s| s.connects(idx))
                .collect();
            if !l.layers[0].hidden {
                for r in &l.rooms {
                    d.path(
                        &r.points,
                        Some(scene::tint(r.surface.color, [255; 3], 0.7)),
                        DIM,
                        0.12,
                    );
                }
            }
            if !l.layers[1].hidden {
                let mut items: Vec<_> = l.items.iter().collect();
                items.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
                for item in items {
                    if flights.iter().any(|f| f.item == item.id) {
                        continue;
                    }
                    let mut pts = item.points().to_vec();
                    if item.kind == "roof" {
                        pts.push(pts[0]);
                        d.path(&pts, None, DIM, 0.15);
                        continue;
                    }
                    if matches!(
                        item.kind.as_str(),
                        "round" | "lamp" | "plant" | "pot" | "stool"
                    ) {
                        pts = (0..32)
                            .map(|i| {
                                item.pos
                                    + Point::from_angle(std::f64::consts::TAU * i as f64 / 32.)
                                        * pt(item.width, item.depth)
                                        * 0.5
                            })
                            .collect()
                    }
                    d.path(
                        &pts,
                        Some(scene::tint(item.surface.color, [255; 3], 0.17)),
                        DIM,
                        0.18,
                    );
                }
            }
            for flight in &flights {
                let upper = idx == flight.upper;
                let c = [33, 75, 141];
                d.path(
                    &flight.outline,
                    Some(if upper {
                        [232, 242, 253]
                    } else {
                        [247, 240, 230]
                    }),
                    c,
                    0.2,
                );
                for line in flight.treads() {
                    d.path(&line, None, [154, 170, 191], 0.13);
                }
                let arrow = flight.arrow(idx);
                for line in &arrow {
                    d.path(line, None, c, 0.36);
                }
                let [from, to] = arrow[0];
                if from.distance(to) / paper.scale >= 15. {
                    let center = d.point(from.lerp(to, 0.32));
                    d.marks.push(Mark::Path {
                        points: rectangle(center, pt(7.5, 4.), 0.).to_vec(),
                        stroke: c,
                        weight: 0.12,
                        fill: Some([255; 3]),
                    });
                    d.label(center, if upper { "DN" } else { "UP" }.into(), 2.45);
                }
            }
            if !l.layers[0].hidden {
                for w in &l.walls {
                    for (a, b) in w.spans() {
                        d.path(
                            &rectangle(
                                (a + b) / 2.,
                                pt(a.distance(b) + w.thickness, w.thickness),
                                (b - a).to_angle(),
                            ),
                            Some(INK),
                            INK,
                            0.08,
                        )
                    }
                }
                let mut objects: Vec<_> = if !l.layers[1].hidden && l.items.len() <= 256 {
                    l.items
                        .iter()
                        .filter(|i| i.kind != "roof")
                        .map(Item::points)
                        .collect()
                } else {
                    Vec::new()
                };
                for w in &l.walls {
                    for o in &w.openings {
                        let a = w.point(o.range().0);
                        let b = w.point(o.range().1);
                        let t = (b - a).normalize_or_zero().perp() * w.thickness * 0.55;
                        d.path(&[a - t, b - t, b + t, a + t], Some([255; 3]), DIM, 0.14);
                        if o.kind == OpeningKind::Door {
                            let side = if o.flip { -1. } else { 1. };
                            // Reserve the swing quadrant as well as the doorway.
                            if objects.len() < 512 {
                                let leaf = b - a;
                                objects.push(rectangle(
                                    (a + b + leaf.perp() * side) * 0.5,
                                    Point::splat(leaf.length() + 40.),
                                    leaf.to_angle(),
                                ));
                            }
                            let mut pts: Vec<_> = (0..=24)
                                .map(|i| {
                                    a + rotate(
                                        b - a,
                                        side * std::f64::consts::FRAC_PI_2 * i as f64 / 24.,
                                    )
                                })
                                .collect();
                            pts.push(a);
                            d.path(&pts, None, DIM, 0.23);
                        } else if o.kind == OpeningKind::Window {
                            d.path(&[a, b], None, [52, 136, 188], 0.4)
                        }
                    }
                }
                for room in &l.rooms {
                    let c = d.point(room_label(room, &flights, &objects, paper.scale));
                    d.label(c - pt(0., 1.7), room.name.clone(), 3.2);
                    d.label(c + pt(0., 2.1), area_text(room.area(), imp), 2.7)
                }
                if let Some((a, b)) = bounds(l.rooms.iter().flat_map(|r| r.points.iter().copied()))
                {
                    let gap = paper.scale * 9.;
                    d.dimension(a - pt(0., gap), pt(b.x, a.y - gap), imp);
                    d.dimension(a - pt(gap, 0.), pt(a.x - gap, b.y), imp)
                }
            }
            if !l.layers[2].hidden {
                for note in &l.notes {
                    if let Some(end) = note.end {
                        d.dimension(note.pos, end, imp)
                    } else {
                        d.label(d.point(note.pos), note.text.clone(), 3.)
                    }
                }
            }
            let center = pt(page.x - 15., 18.);
            let arrow = rotate(pt(0., -6.), p.sun.north.to_radians());
            d.marks.push(Mark::Path {
                points: vec![
                    center + arrow,
                    center - arrow * 0.53 + arrow.perp() * 0.32,
                    center - arrow * 0.53 - arrow.perp() * 0.32,
                ],
                stroke: INK,
                fill: Some(INK),
                weight: 0.1,
            });
            d.label(center + arrow * 1.52, "N".into(), 2.6);
        } else {
            let mut rows: Vec<_> = l
                .walls
                .iter()
                .flat_map(|w| scene::wall_cells(w).into_iter().map(move |c| (w, c)))
                .collect();
            rows.sort_by(|(a, c), (b, e)| a.point(c.left).y.total_cmp(&b.point(e.left).y));
            for (w, cell) in rows {
                let a = w.point(cell.left);
                let b = w.point(cell.right);
                if paper.view == SheetView::Section {
                    if cut < a.y.min(b.y) - w.thickness * 0.5
                        || cut > a.y.max(b.y) + w.thickness * 0.5
                    {
                        continue;
                    }
                    if (a.y - b.y).abs() > 1. {
                        let t = ((cut - a.y) / (b.y - a.y)).clamp(0., 1.);
                        let x = a.lerp(b, t).x;
                        let z = cell.top[0] * (1. - t) + cell.top[1] * t;
                        d.path(
                            &rectangle(
                                pt(x, -(z + cell.bottom) / 2.),
                                pt(w.thickness, z - cell.bottom),
                                0.,
                            ),
                            Some(INK),
                            INK,
                            0.18,
                        );
                        continue;
                    }
                }
                if (b.x - a.x).abs() > 0.1 {
                    d.path(
                        &[
                            pt(a.x, -cell.bottom),
                            pt(a.x, -cell.top[0]),
                            pt(b.x, -cell.top[1]),
                            pt(b.x, -cell.bottom),
                        ],
                        Some(
                            w.face(if b.x >= a.x {
                                WallSide::Right
                            } else {
                                WallSide::Left
                            })
                            .color,
                        ),
                        INK,
                        0.22,
                    )
                }
            }
            if paper.view == SheetView::Section {
                for i in &l.items {
                    let (a, b) = bounds(i.points().into_iter()).unwrap();
                    if (a.y..=b.y).contains(&cut) {
                        d.path(
                            &rectangle(
                                pt(i.pos.x, -i.elevation - i.height / 2.),
                                pt(b.x - a.x, i.height),
                                0.,
                            ),
                            Some(i.surface.color),
                            DIM,
                            0.18,
                        )
                    }
                }
            }
            d.dimension(pt(lo.x, 8. * paper.scale), pt(hi.x, 8. * paper.scale), imp);
        }
        Ok(d)
    }
    pub fn svg(&self) -> String {
        let color = |c: Paint| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let mut s = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {} {}"><rect width="100%" height="100%" fill="white"/>"#,
            self.page.x, self.page.y, self.page.x, self.page.y
        );
        for mark in &self.marks {
            match mark {
                Mark::Path {
                    points,
                    fill,
                    stroke,
                    weight,
                } => {
                    let tag = if fill.is_some() {
                        "polygon"
                    } else {
                        "polyline"
                    };
                    let _ = write!(
                        s,
                        r#"<{tag} stroke="{}" stroke-width="{weight}" fill="{}" points=""#,
                        color(*stroke),
                        fill.map_or("none".into(), color)
                    );
                    for v in points {
                        let _ = write!(s, "{:.4},{:.4} ", v.x, v.y);
                    }
                    s.push_str("\"/>");
                }
                Mark::Label { at, text, size } => {
                    let _ = write!(
                        s,
                        r##"<text x="{:.4}" y="{:.4}" font-size="{size}" fill="#1f3043" font-family="sans-serif" text-anchor="middle" dominant-baseline="central">{}</text>"##,
                        at.x,
                        at.y,
                        escape(text)
                    );
                }
            }
        }
        s.push_str("</svg>");
        s
    }
    pub fn pdf(&self) -> Vec<u8> {
        let unit = 72. / 25.4;
        let mut stream = String::new();
        let color = |[r, g, b]: Paint| {
            format!(
                "{:.4} {:.4} {:.4}",
                r as f64 / 255.,
                g as f64 / 255.,
                b as f64 / 255.
            )
        };
        let _ = writeln!(
            stream,
            "{unit:.10} 0 0 -{unit:.10} 0 {:.6} cm 1 J 1 j",
            self.page.y * unit
        );
        self.visit(|path, fill, stroke| {
            for v in path.segments() {
                match v {
                    sk::PathSegment::MoveTo(p) => {
                        let _ = writeln!(stream, "{:.5} {:.5} m", p.x, p.y);
                    }
                    sk::PathSegment::LineTo(p) => {
                        let _ = writeln!(stream, "{:.5} {:.5} l", p.x, p.y);
                    }
                    sk::PathSegment::CubicTo(a, b, c) => {
                        let _ = writeln!(
                            stream,
                            "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} c",
                            a.x, a.y, b.x, b.y, c.x, c.y
                        );
                    }
                    sk::PathSegment::QuadTo(_, _) => unreachable!("glyphs are converted to cubics"),
                    sk::PathSegment::Close => stream.push_str("h\n"),
                }
            }
            if let Some(c) = fill {
                let _ = writeln!(stream, "{} rg", color(c));
            }
            if let Some((c, w)) = stroke {
                let _ = writeln!(stream, "{} RG {w} w", color(c));
            }
            stream.push_str(match (fill, stroke) {
                (Some(_), Some(_)) => "B\n",
                (Some(_), None) => "f\n",
                _ => "S\n",
            });
        });
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_owned(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.6} {:.6}] /Resources << >> /Contents 4 0 R >>",
                self.page.x * unit,
                self.page.y * unit
            ),
            format!(
                "<< /Length {} >>\nstream\n{}endstream",
                stream.len(),
                stream
            ),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut xref = vec![];
        for (i, obj) in objects.iter().enumerate() {
            xref.push(out.len());
            let _ = writeln!(out, "{} 0 obj\n{obj}\nendobj", i + 1);
        }
        let start = out.len();
        out.push_str("xref\n0 5\n0000000000 65535 f \n");
        for pos in xref {
            let _ = writeln!(out, "{pos:010} 00000 n ");
        }
        let _ = writeln!(
            out,
            "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
        );
        out.into_bytes()
    }
    fn visit(&self, mut visit: impl FnMut(sk::Path, Option<Paint>, Option<(Paint, f64)>)) {
        let face = ttf_parser::Face::parse(
            include_bytes!("../../../../assets/fonts/Lato-Regular.ttf"),
            0,
        )
        .expect("bundled print face");
        for mark in &self.marks {
            match mark {
                Mark::Path {
                    points,
                    fill,
                    stroke,
                    weight,
                } => {
                    let mut path = sk::PathBuilder::new();
                    for (i, v) in points.iter().enumerate() {
                        if i == 0 {
                            path.move_to(v.x as f32, v.y as f32)
                        } else {
                            path.line_to(v.x as f32, v.y as f32)
                        }
                    }
                    if fill.is_some() {
                        path.close()
                    }
                    if let Some(path) = path.finish() {
                        visit(path, *fill, Some((*stroke, *weight)))
                    }
                }
                Mark::Label { at, text, size } => {
                    let glyphs: Vec<_> = text
                        .chars()
                        .take(240)
                        .filter_map(|ch| face.glyph_index(ch).or_else(|| face.glyph_index('?')))
                        .collect();
                    let width = |id| face.glyph_hor_advance(id).unwrap_or_default() as f32;
                    let len = glyphs.iter().map(|&g| width(g)).sum::<f32>();
                    let k = (*size as f32 / face.units_per_em() as f32)
                        .min((self.page.x - 20.) as f32 / len.max(1.));
                    let mut path = Letter {
                        path: sk::PathBuilder::new(),
                        scale: k,
                        x: at.x as f32 - k * len / 2.,
                        y: (at.y + size * 0.34) as f32,
                        last: (0., 0.),
                    };
                    for id in glyphs {
                        face.outline_glyph(id, &mut path);
                        path.x += width(id) * k
                    }
                    if let Some(path) = path.path.finish() {
                        visit(path, Some(INK), None)
                    }
                }
            }
        }
    }
    pub fn raster(&self, pixels: u32) -> Result<image::RgbaImage> {
        let k = pixels.clamp(200, 4096) as f32 / self.page.max_element() as f32;
        let w = (self.page.x as f32 * k).round() as u32;
        let h = (self.page.y as f32 * k).round() as u32;
        let mut pixmap = sk::Pixmap::new(w, h).ok_or("Unsupported image size")?;
        pixmap.fill(sk::Color::WHITE);
        let transform = sk::Transform::from_scale(k, k);
        let mut paint = sk::Paint::default();
        self.visit(|path, fill, stroke| {
            if let Some([r, g, b]) = fill {
                paint.set_color_rgba8(r, g, b, 255);
                pixmap.fill_path(&path, &paint, sk::FillRule::Winding, transform, None);
            }
            if let Some(([r, g, b], width)) = stroke {
                paint.set_color_rgba8(r, g, b, 255);
                pixmap.stroke_path(
                    &path,
                    &paint,
                    &sk::Stroke {
                        width: width as f32,
                        ..Default::default()
                    },
                    transform,
                    None,
                );
            }
        });
        image::RgbaImage::from_raw(w, h, pixmap.take()).ok_or("Could not build plan image".into())
    }
}
struct Letter {
    path: sk::PathBuilder,
    scale: f32,
    x: f32,
    y: f32,
    last: (f32, f32),
}
impl ttf_parser::OutlineBuilder for Letter {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path
            .move_to(self.x + x * self.scale, self.y - y * self.scale);
        self.last = (x, y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path
            .line_to(self.x + x * self.scale, self.y - y * self.scale);
        self.last = (x, y)
    }
    fn quad_to(&mut self, q: f32, r: f32, x: f32, y: f32) {
        self.curve_to(
            (self.last.0 + 2. * q) / 3.,
            (self.last.1 + 2. * r) / 3.,
            (x + 2. * q) / 3.,
            (y + 2. * r) / 3.,
            x,
            y,
        )
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let k = self.scale;
        self.path.cubic_to(
            self.x + k * a,
            self.y - k * b,
            self.x + k * c,
            self.y - k * d,
            self.x + k * x,
            self.y - k * y,
        );
        self.last = (x, y)
    }
    fn close(&mut self) {
        self.path.close()
    }
}
pub fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Work in paper millimetres for text and model millimetres for placement.
/// Prefer open space near the centre, then furniture, then a stair opening.
/// Bound the search on complex outlines and large furnished plans.
fn room_label(room: &Room, flights: &[Stairway], objects: &[[Point; 4]], scale: f64) -> Point {
    let center = room.center();
    let Some((lo, hi)) = bounds(room.points.iter().copied()) else {
        return center;
    };
    let extent = (hi - lo).length_squared().max(1.);
    let size = pt((room.name.chars().count() as f64 * 1.65 + 1.).max(17.), 8.5) * scale;
    let score = |at: Point| {
        let label = rectangle(at, size, 0.);
        if !label.iter().all(|q| inside(*q, &room.points)) {
            return f64::INFINITY;
        }
        let over_stairs = flights.iter().any(|s| s.overlaps(&label));
        let over_object = objects.iter().any(|o| overlap(o, &label));
        at.distance_squared(center) / extent
            + if over_stairs {
                4.
            } else if over_object {
                2.
            } else {
                0.
            }
    };
    let mut best = center;
    let mut best_score = score(center);
    if best_score == 0. {
        return center;
    }
    let count = if room.points.len() > 150 { 6 } else { 16 };
    for x in 1..count {
        for y in 1..count {
            let at = lo + (hi - lo) * pt(x as f64, y as f64) / count as f64;
            if at.distance_squared(center) / extent >= best_score {
                continue;
            }
            let candidate = score(at);
            if candidate < best_score {
                best = at;
                best_score = candidate;
            }
        }
    }
    best
}
