use crate::*;
use std::fmt::Write as _;
use tiny_skia as sk;
mod lettering;
mod pages;
mod projection;
mod symbols;
mod visibility;
use pages::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetView {
    Plan,
    South,
    West,
    North,
    East,
    Section,
    Set,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub size: [f64; 2],
    pub landscape: bool,
    pub scale: f64,
    pub view: SheetView,
    pub section: f64,
    pub angle: f64,
    pub section_b: f64,
}
impl Default for Paper {
    fn default() -> Self {
        Self {
            size: [210., 297.],
            landscape: true,
            scale: 50.,
            view: SheetView::Plan,
            section: 0.5,
            angle: 0.,
            section_b: 0.5,
        }
    }
}
impl Paper {
    fn available(self) -> Point {
        self.dimensions()
            - if self.view == SheetView::Set {
                pt(52., 70.)
            } else {
                pt(42., 52.)
            }
    }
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
        voids: Vec<Vec<Point>>,
        fill: Option<Paint>,
        stroke: Paint,
        weight: f64,
    },
    Label {
        at: Point,
        text: String,
        size: f64,
        style: Option<LabelStyle>,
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
            voids: vec![],
            points: pts.iter().map(|p| self.point(*p)).collect(),
            fill,
            stroke,
            weight,
        });
    }
    fn label(&mut self, at: Point, text: String, size: f64) {
        self.marks.push(Mark::Label {
            at,
            text,
            size,
            style: None,
        })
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
        Self::page(p, idx, paper, false, 0)
    }
    pub fn page(p: &Project, idx: usize, paper: Paper, all: bool, number: usize) -> Result<Self> {
        let visible = p.for_display();
        let p = visible.as_ref();
        let count = paper.pages(p, all);
        let info = paper.info(p, idx, all, number)?;
        let idx = info.level;
        let view = info.view;
        let l = p.levels.get(idx).ok_or("Select a level")?;
        let page = paper.dimensions();
        if !(1.0..=5000.).contains(&paper.scale)
            || !page.is_finite()
            || page.min_element() < 60.
            || page.max_element() > 2000.
        {
            return Err("Invalid paper size or drawing scale".into());
        }
        let projection = if view == SheetView::Plan {
            None
        } else {
            Some(projection::Projection::new(p, idx, paper, info)?)
        };
        let (lo, hi) = if let Some(ref projection) = projection {
            (projection.lo, projection.hi)
        } else if info.book {
            plan_bounds(p, idx, info.all)
        } else {
            l.bounds()
        };
        let extent = (hi - lo) / paper.scale;
        let available = paper.available();
        if available.min_element() < 1. {
            return Err("Use a larger sheet.".into());
        }
        if extent.x > available.x || extent.y > available.y {
            return Err(format!(
                "Drawing does not fit. Choose a larger sheet or use 1:{:.0} or smaller.",
                ((hi - lo) / available).max_element().ceil()
            ));
        }
        let mut d = Self {
            page,
            marks: vec![],
            scale: paper.scale,
            offset: page * 0.5 - (lo + hi) * 0.5 / paper.scale,
        };
        let imp = p.imperial;
        let name = info.title(p);
        d.label(
            pt(page.x / 2., 10.),
            format!("{}   /   {name}", p.name),
            4.3,
        );
        let cuts = p.through_cuts(l);
        let scope = if view == SheetView::Plan {
            let inside = area_text(cuts.level_area(l), imp);
            if l.outdoor_area() > 0. {
                format!(
                    "Indoor {}     Outdoor {}     Total {}",
                    inside,
                    area_text(l.outdoor_area(), imp),
                    area_text(cuts.level_area(l) + l.outdoor_area(), imp)
                )
            } else {
                inside
            }
        } else if view == SheetView::Section {
            let (_, direction, _) = info.cut(paper);
            format!("Cut {:.1}°", direction.rem_euclid(360.))
        } else {
            String::from("Elevation")
        };
        let number = if count > 1 {
            format!("     {} / {count}", number + 1)
        } else {
            String::new()
        };
        d.label(
            pt(page.x / 2., page.y - 9.),
            format!(
                "Open Home 3D     1:{}     Print at 100%     {scope}{number}",
                paper.scale
            ),
            3.,
        );
        if view == SheetView::Plan {
            let flights: Vec<_> = p
                .stairways()
                .into_iter()
                .filter(|s| s.connects(idx))
                .collect();
            if !l.layers[0].hidden {
                for r in &l.rooms {
                    if r.floor_hidden {
                        continue;
                    }
                    for plate in cuts.plates(l, r, false, &[]) {
                        let pitch = if r.surface.is_plank_floor() { 1.5 } else { 2.5 };
                        let tiles = r.surface.tile_lines(plate.rings(), pitch * d.scale);
                        let positive = signed_area(&plate.outer) > 0.;
                        let voids = plate
                            .holes
                            .iter()
                            .map(|ring| {
                                let mut path = ring.iter().map(|p| d.point(*p)).collect::<Vec<_>>();
                                // Use the opposite winding in the PDF and print preview.
                                if (signed_area(ring) > 0.) == positive {
                                    path.reverse();
                                }
                                path
                            })
                            .collect();
                        d.marks.push(Mark::Path {
                            points: plate.outer.into_iter().map(|p| d.point(p)).collect(),
                            voids,
                            fill: Some(scene::tint(
                                r.surface.representative_color(),
                                [255; 3],
                                0.7,
                            )),
                            stroke: DIM,
                            weight: 0.12,
                        });
                        for joint in tiles {
                            d.path(&joint, None, [175, 182, 188], 0.085);
                        }
                    }
                }
            }
            if !l.layers[1].hidden {
                let mut items: Vec<_> = l.items.iter().collect();
                items.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
                let mut assembly_budget = 32_768;
                for item in items {
                    if item.service_device() || flights.iter().any(|f| f.item == item.id) {
                        continue;
                    }
                    if d.fitting(item, l) || d.assembly_shape(p, item, &mut assembly_budget) {
                        continue;
                    }
                    let mut pts = item.footprint();
                    if item.kind == "roof" {
                        pts.push(pts[0]);
                        d.path(&pts, None, DIM, 0.15);
                        continue;
                    }
                    d.path(
                        &pts,
                        Some(scene::tint(
                            item.surface.representative_color(),
                            [255; 3],
                            0.17,
                        )),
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
                let (at, span) = flight.arrow_label(idx);
                if span / paper.scale >= 15. {
                    let center = d.point(at);
                    d.marks.push(Mark::Path {
                        voids: vec![],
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
                    if w.divider() {
                        continue;
                    }
                    for (a, b) in w.spans() {
                        let shift = (b - a).normalize_or_zero() * w.thickness * 0.5;
                        let a = a - shift
                            * if a.distance(w.a) < 0.01 {
                                w.caps()[0]
                            } else {
                                1.
                            };
                        let b = b + shift
                            * if b.distance(w.b) < 0.01 {
                                w.caps()[1]
                            } else {
                                1.
                            };
                        d.path(
                            &rectangle(
                                (a + b) / 2.,
                                pt(a.distance(b), w.thickness),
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
                        .filter(|i| i.kind != "roof" && !(l.services_hidden && i.service_device()))
                        .map(Item::points)
                        .collect()
                } else {
                    Vec::new()
                };
                let mut fixed = Vec::new();
                if !l.layers[2].hidden {
                    fixed.extend(
                        l.notes
                            .iter()
                            .filter(|n| !n.technical())
                            .filter_map(|n| {
                                let end = n.end?;
                                let chars = length_text(n.pos.distance(end), imp).chars().count();
                                Some(rectangle(
                                    (n.pos + end) * 0.5 - pt(0., 2. * d.scale),
                                    pt(chars as f64 * 1.65, 3.2) * d.scale,
                                    0.,
                                ))
                            })
                            .take(256),
                    );
                    if !l.services_hidden && !l.layers[1].hidden {
                        fixed.extend(
                            l.items
                                .iter()
                                .filter(|i| i.service_device())
                                .take(256)
                                .map(|i| rectangle(i.pos, Point::splat(2.8 * d.scale), 0.)),
                        );
                    }
                }
                for w in &l.walls {
                    if w.divider() {
                        continue;
                    }
                    if w.fitted_front {
                        fixed.push(rectangle(
                            (w.a + w.b) * 0.5,
                            pt(w.length(), w.thickness + d.scale),
                            (w.b - w.a).to_angle(),
                        ));
                    }
                    let projected: Vec<_> = cuts.plan_openings(w.id).collect();
                    for o in projected.iter().chain(&w.openings) {
                        let a = w.point(o.range().0);
                        let b = w.point(o.range().1);
                        let t = (b - a).normalize_or_zero().perp() * w.thickness * 0.55;
                        d.path(&[a - t, b - t, b + t, a + t], Some([255; 3]), DIM, 0.14);
                        if o.kind == OpeningKind::Door || o.original().is_some() {
                            for leaf in o.plan_leaves(w) {
                                if objects.len() < 512 {
                                    let (lo, hi) = leaf.envelope();
                                    objects.push(rectangle(
                                        (lo + hi) * 0.5,
                                        hi - lo + Point::splat(40.),
                                        0.,
                                    ));
                                }
                                if fixed.len() < 1024 {
                                    let [a, b] = leaf.panel();
                                    fixed.push(rectangle(
                                        (a + b) * 0.5,
                                        pt(a.distance(b), d.scale * 0.9),
                                        (b - a).to_angle(),
                                    ));
                                }
                                let path = leaf.trace();
                                if path.len() > 1 {
                                    d.path(&path, None, DIM, 0.18)
                                }
                                d.path(&leaf.panel(), None, DIM, 0.28);
                            }
                        }
                        if o.kind == OpeningKind::Window {
                            d.path(&[a, b], None, [52, 136, 188], 0.4);
                            if let Some(leaf) = o.window_symbol(w) {
                                d.path(&leaf.trace(), None, DIM, 0.15);
                                d.path(&leaf.panel(), None, DIM, 0.24);
                            }
                            for column in 1..o.columns() {
                                let at = a.lerp(b, column as f64 / o.columns() as f64);
                                d.path(&[at - t, at + t], None, DIM, 0.18);
                            }
                        }
                    }
                }
                for room in l.rooms.iter().filter(|r| !r.floor_hidden) {
                    let area = area_text(cuts.room_area(l, room), imp);
                    let label = RoomLabel::fit(room, &area, paper.scale);
                    let c = d.point(room_label(
                        room,
                        &flights,
                        &objects,
                        &fixed,
                        label.extent * paper.scale,
                        |p| !cuts.over_shaft(l, p, 0.),
                    ));
                    let top = c.y - label.extent.y * 0.5;
                    for (n, line) in label.lines.iter().enumerate() {
                        d.label(
                            pt(c.x, top + (n as f64 + 0.5) * label.leading),
                            (*line).to_owned(),
                            label.size,
                        );
                    }
                    d.label(
                        pt(c.x, c.y + label.extent.y * 0.5 - label.leading * 0.5),
                        area,
                        label.size * 0.85,
                    );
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
                    if note.technical() {
                        continue;
                    }
                    if let Some(end) = note.end {
                        d.dimension(note.pos, end, imp)
                    } else {
                        d.note(note)
                    }
                }
                if !l.services_hidden && l.has_services() {
                    let avoid: Vec<_> = d
                        .marks
                        .iter()
                        .filter_map(|m| {
                            if let Mark::Label { at, text, size, .. } = m {
                                Some((
                                    (*at - d.offset) * d.scale,
                                    pt(text.chars().count() as f64 * 0.315 + 0.4, 0.68)
                                        * (*size * d.scale),
                                ))
                            } else {
                                None
                            }
                        })
                        .take(1024)
                        .collect();
                    let layout = l.service_layout(d.scale, imp, avoid.clone());
                    d.services(l, layout.marks, &avoid);
                    d.keynotes(l, lo, hi, &layout.tags);
                }
            }
            let center = pt(page.x - 15., 18.);
            let arrow = rotate(pt(0., -6.), p.sun.north.to_radians());
            d.marks.push(Mark::Path {
                voids: vec![],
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
            if info.book {
                d.section_guides(lo, hi, paper);
            }
        } else if let Some(projected) = projection {
            projected.draw(&mut d, p, info)?;
        }
        d.scale_bar(imp);
        Ok(d)
    }
    // Page-space geometry stays independent of the model's origin and
    // orientation. Reserve the middle of the footer for the printed ratio.
    fn keynotes(
        &mut self,
        l: &Level,
        lo: Point,
        hi: Point,
        tags: &std::collections::BTreeMap<Id, Point>,
    ) {
        if l.services_hidden {
            return;
        }
        let mut keys = std::collections::BTreeMap::new();
        let mut entries = Vec::new();
        for n in &l.notes {
            let Some(code) = &n.code else { continue };
            keys.entry((code, &n.text)).or_insert_with(|| {
                entries.push(n);
                entries.len() - 1
            });
        }
        if entries.is_empty() {
            return;
        }
        let margin = self.point(lo).x.min(self.page.x - self.point(hi).x);
        let listed = self.legend(&entries, margin);
        // General notes parked in an empty side margin belong to the
        // legend. Avoid a second, isolated code on the page, but never
        // drop it when the legend is missing or that row did not fit.
        let extent = bounds(
            l.rooms
                .iter()
                .flat_map(|r| r.points.iter().copied())
                .chain(
                    l.walls
                        .iter()
                        .flat_map(|w| w.spans().flat_map(|(a, b)| [a, b])),
                )
                .chain(l.items.iter().flat_map(Item::points))
                .chain(
                    l.notes
                        .iter()
                        .filter(|n| n.code.is_none())
                        .flat_map(Note::vertices),
                ),
        );
        for n in &l.notes {
            let Some(code) = &n.code else { continue };
            if keys[&(code, &n.text)] < listed
                && extent.is_some_and(|(a, b)| {
                    n.pos.x < a.x - self.scale * 10. || n.pos.x > b.x + self.scale * 10.
                })
            {
                continue;
            }
            let mut tag = n.clone();
            tag.text = code.clone();
            if let Some(&at) = tags.get(&n.id)
                && at.distance(n.pos) > 0.01
            {
                self.path(&[n.pos, at], None, n.style.color, 0.11);
                tag.pos = at;
            }
            self.note(&tag);
        }
    }

    fn services(&mut self, l: &Level, marks: Vec<ServiceMark>, avoid: &[(Point, Point)]) {
        if l.services_hidden {
            return;
        }
        for note in &l.notes {
            let Some(link) = &note.connection else {
                continue;
            };
            for pair in note.path(l).windows(2) {
                for line in link.strokes(pair[0], pair[1], 1.3 * self.scale) {
                    if link.system != Service::Reference
                        && avoid.iter().any(|(at, half)| {
                            line.iter()
                                .any(|v| ((*v - *at).abs() - *half).max_element() < 0.)
                        })
                    {
                        continue;
                    }
                    self.path(&line, None, link.ink(), 0.18);
                }
            }
        }
        for mark in marks {
            let ink = mark.color;
            if let Some((at, label)) = mark.label {
                self.path(&[mark.at, at], None, ink, 0.12);
                let width = label.chars().count() as f64 * 1.04 + 0.9;
                self.path(
                    &rectangle(at, pt(width, 2.4) * self.scale, 0.),
                    Some([255; 3]),
                    [255; 3],
                    0.05,
                );
                self.marks.push(Mark::Label {
                    at: self.point(at),
                    text: label,
                    size: 1.9,
                    style: Some(LabelStyle {
                        color: ink,
                        background: None,
                        bold: false,
                        ..Default::default()
                    }),
                });
            }
            let r = self.scale * if mark.light { 1.15 } else { 0.76 };
            if mark.square {
                self.path(
                    &rectangle(mark.at, Point::splat(r * 2.), 0.),
                    Some([255; 3]),
                    ink,
                    0.23,
                );
            } else {
                let circle = (0..=16)
                    .map(|i| {
                        mark.at + Point::from_angle(std::f64::consts::TAU * i as f64 / 16.) * r
                    })
                    .collect::<Vec<_>>();
                self.path(&circle, Some([255; 3]), ink, 0.23);
            }
            if mark.light {
                for side in [-1., 1.] {
                    let v = pt(r * 0.68, side * r * 0.68);
                    self.path(&[mark.at - v, mark.at + v], None, ink, 0.19);
                }
            }
        }
    }

    fn scale_bar(&mut self, imperial: bool) {
        let available = (self.page.x * 0.5 - 75.).min(44.);
        if available < 18. {
            return;
        }
        let max_length = available * self.scale;
        let (unit, suffix) = if imperial {
            if max_length < 304.8 {
                (25.4, "in")
            } else {
                (304.8, "ft")
            }
        } else if max_length < 100. {
            (1., "mm")
        } else if max_length < 1000. {
            (10., "cm")
        } else {
            (1000., "m")
        };
        let limit = max_length / unit;
        if limit < 1. {
            return;
        }
        let base = 10_f64.powf(limit.log10().floor());
        let (factor, steps) = [(5., 5), (4., 4), (3., 3), (2., 4), (1., 4)]
            .into_iter()
            .find(|(factor, _)| factor * base <= limit + 1e-10)
            .unwrap_or((1., 4));
        let span = factor * base;
        let width = span * unit / self.scale;
        let left = pt(14., self.page.y - 10.);
        let block = width / f64::from(steps);
        for i in 0..steps {
            let at = left + pt(f64::from(i) * block, 0.);
            self.marks.push(Mark::Path {
                points: vec![
                    at,
                    at + pt(block, 0.),
                    at + pt(block, 1.8),
                    at + pt(0., 1.8),
                ],
                voids: vec![],
                fill: Some(if i % 2 == 0 { INK } else { [255; 3] }),
                stroke: INK,
                weight: 0.18,
            })
        }
        self.label(left - pt(0., 3.), "0".into(), 2.65);
        self.label(left + pt(width, -3.), format!("{span:.0} {suffix}"), 2.65);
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
                    voids,
                    fill,
                    stroke,
                    weight,
                } => {
                    if !voids.is_empty() {
                        let _ = write!(
                            s,
                            r#"<path stroke="{}" stroke-width="{weight}" fill="{}" fill-rule="evenodd" d=""#,
                            color(*stroke),
                            fill.map_or("none".into(), color)
                        );
                        for ring in std::iter::once(points).chain(voids) {
                            s.push('M');
                            for v in ring {
                                let _ = write!(s, "{:.4},{:.4} ", v.x, v.y);
                            }
                            s.push('Z');
                        }
                        s.push_str("\"/>");
                        continue;
                    }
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
                Mark::Label {
                    at,
                    text,
                    size,
                    style: Some(style),
                } => {
                    let fallback = match style.font {
                        LabelFont::LiberationMono => "monospace",
                        LabelFont::LiberationSerif => "serif",
                        _ => "sans-serif",
                    };
                    let _ = write!(
                        s,
                        r#"<text x="{:.4}" y="{:.4}" transform="rotate({} {:.4} {:.4})" font-family="{}, {}" font-weight="{}" font-style="{}" font-size="{size}" fill="{}" text-anchor="middle" dominant-baseline="central" xml:space="preserve">{}</text>"#,
                        at.x,
                        at.y,
                        style.angle,
                        at.x,
                        at.y,
                        match &style.font {
                            LabelFont::System(name) =>
                                escape(&format!("'{}'", name.replace('\'', "\\'"))),
                            family => family.name().into(),
                        },
                        fallback,
                        if style.bold { "bold" } else { "normal" },
                        if style.italic { "italic" } else { "normal" },
                        color(style.color),
                        escape(text)
                    );
                }
                Mark::Label {
                    at,
                    text,
                    size,
                    style: None,
                } => {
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
        let mut book = Pdf::new(1);
        book.page(self);
        book.finish()
    }
    fn stream(&self) -> String {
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
        stream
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
                    voids,
                    fill,
                    stroke,
                    weight,
                } => {
                    let mut path = sk::PathBuilder::new();
                    for ring in std::iter::once(points).chain(voids) {
                        for (i, v) in ring.iter().enumerate() {
                            if i == 0 {
                                path.move_to(v.x as f32, v.y as f32)
                            } else {
                                path.line_to(v.x as f32, v.y as f32)
                            }
                        }
                        if fill.is_some() {
                            path.close()
                        }
                    }
                    if let Some(path) = path.finish() {
                        visit(path, *fill, Some((*stroke, *weight)))
                    }
                }
                Mark::Label {
                    at,
                    text,
                    size,
                    style,
                } => {
                    let custom = style.as_ref().map(lettering::font);
                    let face = custom.as_ref().unwrap_or(&face);
                    let glyphs: Vec<_> = text
                        .chars()
                        .take(if style.is_some() { 4096 } else { 240 })
                        .filter_map(|ch| face.glyph_index(ch).or_else(|| face.glyph_index('?')))
                        .collect();
                    let width = |id| face.glyph_hor_advance(id).unwrap_or_default() as f32;
                    let len = glyphs.iter().map(|&g| width(g)).sum::<f32>();
                    let mut k = *size as f32 / face.units_per_em() as f32;
                    if style.is_none() {
                        k = k.min((self.page.x - 20.) as f32 / len.max(1.));
                    }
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
                    if let Some(mut path) = path.path.finish() {
                        if let Some(style) = style
                            && style.angle != 0.
                        {
                            let transform = sk::Transform::from_rotate_at(
                                style.angle as f32,
                                at.x as f32,
                                at.y as f32,
                            );
                            let Some(rotated) = path.transform(transform) else {
                                continue;
                            };
                            path = rotated;
                        }
                        visit(path, Some(style.as_ref().map_or(INK, |s| s.color)), None)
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
            // Nearly edge-on fragments can collapse to a line in f32 paper
            // coordinates. Keep their measurable stroke and omit the empty fill.
            let extent = path.bounds();
            if let Some(color @ [r, g, b]) = fill
                && extent.width().min(extent.height()) * k > 0.005
            {
                // A shared edge between adjacent mesh faces must not blend
                // twice with the white sheet at preview resolution.
                paint.anti_alias = !stroke.is_some_and(|(line, _)| line == color);
                paint.set_color_rgba8(r, g, b, 255);
                pixmap.fill_path(&path, &paint, sk::FillRule::Winding, transform, None);
                paint.anti_alias = true;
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
/// Keep names and areas inside narrow rooms. Prefer a word break over
/// shrinking all the labels on the sheet because one room is small.
struct RoomLabel<'a> {
    lines: Vec<&'a str>,
    size: f64,
    leading: f64,
    extent: Point,
}
impl<'a> RoomLabel<'a> {
    fn fit(room: &'a Room, area: &str, scale: f64) -> Self {
        let name = room.name.trim();
        let (lo, hi) = bounds(room.points.iter().copied()).unwrap_or_default();
        let available = ((hi - lo) / scale - Point::splat(1.)).max(Point::splat(1.));
        let width = |s: &str| {
            s.chars()
                .map(|ch| match ch {
                    'i' | 'l' | ' ' | '.' | ',' | '(' | ')' => 0.31,
                    'w' | 'm' | 'M' | 'W' => 0.91,
                    _ if ch.is_uppercase() => 0.72,
                    _ => 0.56,
                })
                .sum::<f64>()
        };
        let mut lines = vec![name];
        if width(name) * 3.2 > available.x {
            let at = name
                .match_indices(' ')
                .map(|(i, _)| i)
                .min_by_key(|i| i.abs_diff(name.len() / 2));
            if let Some(i) = at {
                lines = vec![name[..i].trim(), name[i..].trim()];
            }
        }
        let w = lines
            .iter()
            .map(|s| width(s))
            .fold(0.85 * width(area), f64::max)
            .max(1.);
        let h = 1.22 * (lines.len() + 1) as f64;
        let limit = if available.x < 23. { 2.55 } else { 3.2 };
        let size = (available.x / w).min(available.y / h).clamp(0.9, limit);
        Self {
            lines,
            size,
            leading: size * 1.22,
            extent: pt(w, h) * size,
        }
    }
}

fn room_label(
    room: &Room,
    flights: &[Stairway],
    objects: &[[Point; 4]],
    fixed: &[[Point; 4]],
    size: Point,
    solid: impl Fn(Point) -> bool,
) -> Point {
    let center = room.center();
    let Some((lo, hi)) = bounds(room.points.iter().copied()) else {
        return center;
    };
    let extent = (hi - lo).length_squared().max(1.);
    let score = |at: Point| {
        let label = rectangle(at, size, 0.);
        if !solid(at) || !label.iter().all(|q| room.contains(*q) && solid(*q)) {
            return f64::INFINITY;
        }
        let over_stairs = flights.iter().any(|s| s.overlaps(&label));
        let over_object = objects.iter().any(|o| overlap(o, &label));
        // A tight entrance can be entirely inside the bounds of door
        // sweeps. Avoid the actual panels and service symbols first.
        let covered = fixed.iter().any(|o| overlap(o, &label));
        at.distance_squared(center) / extent
            + if covered { 8. } else { 0. }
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
