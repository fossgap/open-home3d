use super::*;
use egui::{ColorImage, TextureId, TextureOptions};
pub(in crate::editor) fn icon_texture(
    ctx: &egui::Context,
    cache: &mut HashMap<String, egui::TextureHandle>,
    p: &Project,
    i: &Item,
    plan: bool,
) -> TextureId {
    let key = format!(
        "{}-{}-{:?}-{}-{}-{}-{}-{:?}-{:?}-{:?}-{:?}-{:?}",
        if plan { "top" } else { "tile" },
        i.library_key(),
        i.surface,
        i.sections,
        i.width,
        i.depth,
        i.height,
        i.model,
        i.model_style,
        i.lamp,
        i.construction,
        (&i.photo_mask, &i.photo_views)
    );
    cache
        .entry(key.clone())
        .or_insert_with(|| {
            let mut item = i.clone();
            item.angle = 0.;
            item.pos = Point::ZERO;
            let (part, _) = scene::furniture_mesh(&item, p);
            let (w, h) = if plan {
                let k = 180. / item.width.max(item.depth);
                (
                    (item.width * k).ceil().max(2.) as u32,
                    (item.depth * k).ceil().max(2.) as u32,
                )
            } else {
                (200, 145)
            };
            let texture = i
                .surface
                .texture
                .as_ref()
                .and_then(|_| scene::image_for(p, &i.surface));
            let image = render::thumbnail_textured(&part, w, h, plan, texture.as_ref());
            let color =
                ColorImage::from_rgba_unmultiplied([w as usize, h as usize], image.as_raw());
            ctx.load_texture(key, color, TextureOptions::LINEAR)
        })
        .id()
}
fn textured_item(p: &Painter, points: [Pos2; 4], texture: TextureId) {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv) in points.into_iter().zip([
        UV.left_top(),
        UV.right_top(),
        UV.right_bottom(),
        UV.left_bottom(),
    ]) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: WHITE,
        });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    p.add(Shape::mesh(mesh));
}
fn line(p: &Painter, a: Pos2, b: Pos2, width: f32, c: Color) {
    p.line_segment([a, b], Stroke::new(width, c));
}
fn disc(p: &Painter, v: Pos2, size: f32) {
    p.circle(v, size, WHITE, Stroke::new(1.7_f32, BLUE));
}
fn polygon(p: &Painter, pts: Vec<Pos2>, fill: Color, stroke: Stroke) {
    let flat: Vec<_> = pts.iter().flat_map(|v| [v.x as f64, v.y as f64]).collect();
    if let Ok(index) = earcutr_poly(&flat) {
        let mut mesh = egui::Mesh::default();
        for v in &pts {
            mesh.colored_vertex(*v, fill)
        }
        mesh.indices = index;
        p.add(Shape::mesh(mesh));
    }
    p.add(Shape::closed_line(pts, stroke));
}
fn draw_floor(p: &Painter, map: Map, room: &Room, fill: Color, stroke: Stroke) {
    draw_surface(
        p,
        map,
        room.rings(),
        (!room.floor_hidden).then(|| room.triangles()),
        fill,
        stroke,
    )
}
fn draw_surface<'a>(
    p: &Painter,
    map: Map,
    rings: impl Iterator<Item = &'a [Point]>,
    mesh: Option<Result<(Vec<Point>, Vec<u32>)>>,
    fill: Color,
    stroke: Stroke,
) {
    if let Some(Ok((points, indices))) = mesh {
        let mut mesh = egui::Mesh::default();
        for point in points {
            mesh.colored_vertex(map.to_px(point), fill);
        }
        mesh.indices = indices;
        p.add(Shape::mesh(mesh));
    }
    for ring in rings {
        p.add(Shape::closed_line(
            ring.iter().map(|q| map.to_px(*q)).collect(),
            stroke,
        ));
    }
}
/// Choose a label position inside the room, preferring open floor near its centre.
/// Keep the candidate count independent of zoom, even for long, narrow rooms.
fn label_position(
    room: &Room,
    map: Map,
    size: Vec2,
    obstacles: &[Rect],
    solid: impl Fn(Point) -> bool,
) -> Option<Pos2> {
    let center = map.to_px(room.center());
    let (a, b) = bounds(room.points.iter().copied())?;
    let rect = Rect::from_min_max(map.to_px(a), map.to_px(b));
    let safe = rect.shrink2(size * 0.5 + vec2(4., 4.));
    if safe.is_negative() {
        return None;
    }
    let mut best = None;
    let mut score = f32::MAX;
    let evaluate = |pos: Pos2| -> Option<f32> {
        if !safe.contains(pos) {
            return None;
        }
        let box_ = Rect::from_center_size(pos, size);
        if ![
            pos,
            box_.left_top(),
            box_.left_bottom(),
            box_.right_top(),
            box_.right_bottom(),
        ]
        .into_iter()
        .all(|point| room.contains(map.world(point)) && solid(map.world(point)))
        {
            return None;
        }
        let distance = pos.distance(center) / rect.size().length().max(1.);
        let area = obstacles
            .iter()
            .map(|o| o.intersect(box_).area())
            .sum::<f32>();
        Some(distance + area / box_.area() * 1.25)
    };
    if let Some(s) = evaluate(center) {
        if s == 0. || obstacles.is_empty() || room.points.len() > 150 {
            return Some(center);
        }
        score = s;
        best = Some(center)
    }
    let divisions = if room.points.len() > 150 { 2 } else { 6 };
    for j in 0..=divisions {
        for i in 0..=divisions {
            let at = safe.min + safe.size() * vec2(i as f32, j as f32) / divisions as f32;
            if let Some(value) = evaluate(at)
                && value < score
            {
                score = value;
                best = Some(at)
            }
        }
    }
    best
}
fn badge(p: &Painter, at: Pos2, text: &str, accent: bool) {
    let galley = p.layout_no_wrap(text.into(), bold(12.5), if accent { WHITE } else { MUTED });
    let r = Rect::from_center_size(at, galley.size() + vec2(9., 3.));
    p.rect_filled(r, 4, if accent { BLUE } else { WHITE });
    p.galley(at - galley.size() * 0.5, galley, INK);
}
pub(in crate::editor) fn dimension(p: &Painter, a: Pos2, b: Pos2, text: &str, active: bool) {
    let c = if active { BLUE } else { MUTED };
    let vec = (b - a).normalized();
    let tick = (vec + vec.rot90()) * 3.;
    line(p, a, b, 1., c);
    for v in [a, b] {
        line(p, v - tick, v + tick, 1.35, c)
    }
    badge(p, a + (b - a) * 0.5, text, active)
}
fn wall_line(p: &Painter, map: Map, w: &Wall, selected: bool) {
    let thickness = (map.k * w.thickness as f32).max(3.2);
    let color = if selected { BLUE } else { INK };
    for (a, b) in w.spans() {
        let a = map.to_px(a);
        let b = map.to_px(b);
        let v = (b - a).normalized() * thickness / 2.;
        let t = v.rot90();
        p.add(Shape::convex_polygon(
            vec![a - v + t, a - v - t, b + v - t, b + v + t],
            color,
            Stroke::NONE,
        ));
    }
}
fn opening(p: &Painter, map: Map, w: &Wall, o: &Opening, selected: bool) {
    let (left, right) = o.range();
    let a = map.to_px(w.point(left));
    let b = map.to_px(w.point(right));
    let axis = b - a;
    let n = vec2(-axis.y, axis.x).normalized();
    let t = n * (map.k * w.thickness as f32 / 2. + 1.2).max(2.5);
    let color = if selected { BLUE } else { MUTED };
    p.add(Shape::convex_polygon(
        vec![a + t, a - t, b - t, b + t],
        WHITE,
        Stroke::NONE,
    ));
    for v in [a, b] {
        line(p, v - t, v + t, 1.6, color)
    }
    if o.kind == OpeningKind::Window {
        let offset = t * 0.48;
        p.add(Shape::convex_polygon(
            vec![a + offset, a - offset, b - offset, b + offset],
            Color::from_rgb(181, 222, 239),
            Stroke::new(1.0_f32, color),
        ));
        for k in 1..o.columns() {
            let at = a + axis * k as f32 / o.columns() as f32;
            line(p, at - offset, at + offset, 1., color);
        }
    }
    if o.kind == OpeningKind::Door || o.original().is_some() {
        for leaf in o.leaves(w) {
            let path = leaf.trace();
            if path.len() > 1 {
                p.add(Shape::line(
                    path.into_iter().map(|pt| map.to_px(pt)).collect(),
                    Stroke::new(1.05_f32, color),
                ));
            }
            let [from, to] = leaf.panel();
            line(p, map.to_px(from), map.to_px(to), 2., color)
        }
    }
    if selected {
        disc(p, a + axis / 2., 4.)
    }
}
fn draw_grid(p: &Painter, map: Map, rect: Rect) {
    let spacing = [
        50., 100., 200., 500., 1000., 2000., 5000., 10000., 20000., 50000., 100000.,
    ]
    .into_iter()
    .find(|v| *v * map.k > 10.)
    .unwrap_or(100000.);
    let origin = map.to_px(Point::ZERO);
    let step = spacing * map.k;
    for (a, b, base, horizontal) in [
        (rect.left(), rect.right(), origin.x, false),
        (rect.top(), rect.bottom(), origin.y, true),
    ] {
        let first = ((a - base) / step).floor() as i32;
        for i in first..=first + ((b - a) / step).ceil().min(500.) as i32 + 1 {
            let x = (base + i as f32 * step).round() + 0.5;
            let c = if i % 5 == 0 {
                Color::from_rgb(220, 228, 237)
            } else {
                Color::from_rgb(240, 244, 249)
            };
            if horizontal {
                p.hline(rect.x_range(), x, Stroke::new(1.0_f32, c));
            } else {
                p.vline(x, rect.y_range(), Stroke::new(1.0_f32, c));
            }
        }
    }
}
impl Editor {
    pub(super) fn draw_plan(&mut self, p: &Painter, r: Rect, map: Map) {
        let home = self
            .displayed
            .as_deref()
            .or(self.draft.as_ref())
            .unwrap_or_else(|| self.history.project());
        let l = &home.levels[self.level];
        if self.show_grid {
            draw_grid(p, map, r)
        }
        if !l.layers[3].hidden
            && let Some(b) = &l.blueprint
            && let Some(asset) = home.assets.get(&b.asset)
        {
            let ink = self.tools.trace.ink;
            let key = format!("plan-{ink:?}-{}", b.asset);
            let h = self.cache.entry(key).or_insert_with(|| {
                let image = exchange::blueprint_image(&asset.bytes, ink).unwrap_or_default();
                if image.is_empty() {
                    return p.ctx().load_texture(
                        "missing",
                        ColorImage::filled([1, 1], Color::TRANSPARENT),
                        TextureOptions::LINEAR,
                    );
                }
                let img = ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                );
                p.ctx().load_texture(&b.asset, img, TextureOptions::LINEAR)
            });
            let width = map.k * b.width as f32;
            p.image(
                h.id(),
                Rect::from_min_size(map.to_px(b.origin), vec2(width, width / h.aspect_ratio())),
                UV,
                Color::from_white_alpha((b.opacity * 255.) as u8),
            );
        }
        let preview = self
            .plan
            .marquee
            .as_ref()
            .map_or(&self.selection, |m| &m.proposed);
        let selected = selection_filter(preview);
        if !l.layers[0].hidden {
            for room in &l.rooms {
                let c = if selected(room.id) {
                    LIGHT
                } else {
                    rgb(scene::tint(room.surface.color, [255; 3], 0.62))
                };
                let stroke = Stroke::new(1.0_f32, DIVIDER);
                let cuts = self.scene.through_cuts();
                if !room.floor_hidden && cuts.has_shafts(l) {
                    for plate in cuts.plates(l, room, false, &[]) {
                        draw_surface(p, map, plate.rings(), Some(plate.triangles()), c, stroke);
                    }
                } else {
                    draw_floor(p, map, room, c, stroke);
                }
            }
        }
        if !l.layers[1].hidden {
            let mut items: Vec<_> = l.items.iter().collect();
            items.sort_by(|a, b| (a.elevation + a.height).total_cmp(&(b.elevation + b.height)));
            // At overview scale a single mesh avoids tessellating thousands of
            // tiny outlines every time the pointer moves. Restore details on zoom.
            let mut footprints = egui::Mesh::default();
            let flush = |mesh: &mut egui::Mesh| {
                if !mesh.indices.is_empty() {
                    p.add(Shape::mesh(std::mem::take(mesh)));
                }
            };
            for item in items {
                let points = item.points().map(|v| map.to_px(v));
                if !r.intersects(Rect::from_points(&points)) {
                    continue;
                }
                if item.kind == "roof" {
                    flush(&mut footprints);
                    p.add(Shape::closed_line(
                        points.to_vec(),
                        Stroke::new(1.5_f32, rgb(scene::shade(item.surface.color, 0.82))),
                    ));
                    continue;
                }
                let width = map.k * item.width as f32;
                if (width < 8. || l.items.len() > 600 && width < 24.) && !selected(item.id) {
                    let base = footprints.vertices.len() as u32;
                    let outline = rgb(scene::shade(item.surface.color, 0.65));
                    let u = (points[1] - points[0]).normalized() * 0.72;
                    let v = (points[3] - points[0]).normalized() * 0.72;
                    let inset = [u + v, v - u, -u - v, u - v];
                    let detailed = width > 3. && item.depth as f32 * map.k > 3.;
                    for point in points {
                        footprints.colored_vertex(point, outline);
                    }
                    footprints
                        .indices
                        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                    if detailed {
                        for (point, offset) in points.into_iter().zip(inset) {
                            footprints.colored_vertex(point + offset, rgb(item.surface.color));
                        }
                        footprints.indices.extend([
                            base + 4,
                            base + 5,
                            base + 6,
                            base + 4,
                            base + 6,
                            base + 7,
                        ]);
                    }
                } else {
                    flush(&mut footprints);
                    let texture = icon_texture(p.ctx(), &mut self.cache, home, item, true);
                    textured_item(p, points, texture);
                }
            }
            flush(&mut footprints);
        }
        for flight in self.stairs.iter().filter(|s| s.connects(self.level)) {
            let upstairs = flight.upper == self.level;
            if upstairs {
                let outline = flight.outline.iter().map(|&at| map.to_px(at)).collect();
                polygon(p, outline, LIGHT, Stroke::new(1.3_f32, BLUE));
                for [a, b] in flight.treads() {
                    line(p, map.to_px(a), map.to_px(b), 1., rgb([150, 178, 212]));
                }
            }
            let arrow = flight.arrow(self.level);
            for (width, color) in [(4.8, WHITE), (2., BLUE)] {
                for &[a, b] in &arrow {
                    line(p, map.to_px(a), map.to_px(b), width, color);
                }
            }
            let (at, span) = flight.arrow_label(self.level);
            if self.labels && span as f32 * map.k > 66. {
                badge(
                    p,
                    map.to_px(at),
                    tr(if upstairs { "Down" } else { "Up" }),
                    true,
                );
            }
        }
        if !l.layers[0].hidden {
            for w in &l.walls {
                wall_line(p, map, w, selected(w.id))
            }
            for w in &l.walls {
                for o in self.scene.through_cuts().plan_openings(w.id) {
                    opening(p, map, w, &o, selected(o.id))
                }
                for o in &w.openings {
                    opening(p, map, w, o, selected(o.id))
                }
                if selected(w.id) && self.selection.len() == 1 && self.plan.marquee.is_none() {
                    disc(p, map.to_px(w.a), 5.);
                    disc(p, map.to_px(w.b), 5.);
                    badge(
                        p,
                        map.to_px(w.point(w.length() / 2.)) - vec2(0., 19.),
                        &length_text(w.length(), home.imperial),
                        true,
                    )
                }
            }
            if self.labels {
                // In dense overviews the labels stay fixed while furniture moves.
                let mut obstacles: Vec<_> = self
                    .stairs
                    .iter()
                    .filter(|s| s.upper == self.level)
                    .map(|s| Rect::from_points(&s.corners.map(|q| map.to_px(q))).expand(4.))
                    .collect();
                if self.view != View::Orbit {
                    let (center, grip) = self.visitor_points(map);
                    obstacles.push(Rect::from_two_pos(center, grip).expand(12.));
                }
                if !l.layers[1].hidden && l.items.len() < 120 {
                    obstacles.extend(
                        l.items
                            .iter()
                            .filter(|i| !matches!(i.kind.as_str(), "rug" | "roof"))
                            .map(|i| {
                                Rect::from_points(&i.points().map(|q| map.to_px(q))).expand(3.)
                            }),
                    );
                }
                if l.walls.len() < 150 {
                    for wall in &l.walls {
                        for o in &wall.openings {
                            for leaf in o.leaves(wall) {
                                let (lo, hi) = leaf.envelope();
                                obstacles.push(
                                    Rect::from_two_pos(map.to_px(lo), map.to_px(hi)).expand(2.),
                                );
                            }
                        }
                    }
                }
                for room in &l.rooms {
                    let (lo, hi) = bounds(room.points.iter().copied()).unwrap();
                    let width = (hi.x - lo.x) as f32 * map.k;
                    if width < 62. {
                        continue;
                    }
                    let label = p.layout_no_wrap(room.name.clone(), bold(13.5), INK);
                    let area_text =
                        area_text(self.scene.through_cuts().room_area(l, room), home.imperial);
                    let show_name = width > label.size().x + 10.;
                    let height = if show_name { 40. } else { 21. };
                    let size = vec2(
                        if show_name {
                            (label.size().x + 16.).max(78.)
                        } else {
                            65.
                        },
                        height,
                    );
                    let Some(center) = label_position(room, map, size, &obstacles, |point| {
                        !self.scene.through_cuts().over_shaft(l, point, 0.)
                    }) else {
                        continue;
                    };
                    let rect = Rect::from_center_size(center, size);
                    p.rect_filled(rect, 4, Color::from_white_alpha(231));
                    if show_name {
                        p.galley(center - vec2(label.size().x / 2., 16.8), label, INK);
                    }
                    p.text(
                        center + vec2(0., if show_name { 8. } else { 0. }),
                        Align2::CENTER_CENTER,
                        area_text,
                        FontId::proportional(12.5),
                        MUTED,
                    );
                }
            }
            if self.dimensions && !l.walls.is_empty() {
                let (lo, hi) = bounds(l.rooms.iter().flat_map(|room| room.points.iter().copied()))
                    .or_else(|| bounds(l.walls.iter().flat_map(|w| [w.a, w.b])))
                    .unwrap();
                for (a, b, v) in [
                    (lo, pt(hi.x, lo.y), vec2(0., -27.)),
                    (lo, pt(lo.x, hi.y), vec2(-27., 0.)),
                ] {
                    let x = map.to_px(a);
                    let y = map.to_px(b);
                    if x.distance(y) < 40. {
                        continue;
                    }
                    for q in [x, y] {
                        line(p, q + v * 0.34, q + v * 1.25, 1., DIVIDER)
                    }
                    dimension(
                        p,
                        x + v,
                        y + v,
                        &length_text(a.distance(b), home.imperial),
                        false,
                    )
                }
            }
        }
        self.plan.label_boxes.clear();
        if !l.layers[2].hidden {
            for note in &l.notes {
                let pos = map.to_px(note.pos);
                if let Some(end) = note.end {
                    dimension(
                        p,
                        pos,
                        map.to_px(end),
                        &length_text(note.pos.distance(end), home.imperial),
                        selected(note.id),
                    )
                } else {
                    let bounds =
                        lettering::draw(p, pos, &note.text, &note.style, selected(note.id));
                    self.plan.label_boxes.insert(note.id, bounds);
                }
            }
            if self.tool == Tool::Text
                && let Some(at) = self.plan.cursor
                && !self.modal()
            {
                let text = if self.label_text.trim().is_empty() {
                    tr("Note")
                } else {
                    &self.label_text
                };
                lettering::draw(p, map.to_px(at), text, &self.label_style, true);
            }
        }
        if !preview.is_empty() && !l.layers[1].hidden {
            for i in l.items.iter().filter(|i| selected(i.id)) {
                let pts = i.points().map(|v| map.to_px(v));
                p.add(Shape::closed_line(pts.to_vec(), Stroke::new(2.0_f32, BLUE)));
                if self.selection.len() != 1 || self.plan.marquee.is_some() {
                    continue;
                }
                for handle in furniture_handles(i, map) {
                    if handle.base != handle.at {
                        line(p, handle.base, handle.at, 1.4, BLUE);
                    }
                    match handle.grip {
                        Grip::Turn => disc(p, handle.at, 5.),
                        Grip::Corner => disc(p, handle.at, 4.),
                        side => {
                            let size = match side {
                                Grip::Left | Grip::Right => pt(6., 10.),
                                _ => pt(10., 6.),
                            };
                            let corners = rectangle(Point::ZERO, size, i.angle.to_radians())
                                .map(|v| handle.at + vec2(v.x as f32, v.y as f32));
                            p.add(Shape::convex_polygon(
                                corners.to_vec(),
                                WHITE,
                                Stroke::new(1.7_f32, BLUE),
                            ));
                        }
                    }
                }
            }
        }
        if self.view != View::Orbit {
            self.draw_visitor(p, map);
        }
        if self.tool == Tool::Room && self.plan.cursor.is_none() && self.side == Side::Inspect {
            let room = &self.plan.room;
            let a = self.anchor.unwrap_or(room.start);
            if let Ok(b) = measured_corner(l, a, room.size * room.sign) {
                let rect = Rect::from_two_pos(map.to_px(a), map.to_px(b));
                p.rect_filled(rect, 1, Color::from_rgba_unmultiplied(25, 92, 190, 27));
                outline(p, rect, 1, Stroke::new(2.5_f32, BLUE));
                disc(p, map.to_px(a), 4.);
                badge(
                    p,
                    rect.center(),
                    &format!(
                        "{} × {}",
                        length_text(room.size.x, home.imperial),
                        length_text(room.size.y, home.imperial)
                    ),
                    true,
                );
            }
        }
        if self.tool == Tool::Select
            && !l.layers[0].hidden
            && self.selection.len() == 1
            && let Some(w) = self.selection.first().and_then(|id| l.wall(*id))
        {
            let mid = w.length() * 0.5;
            // Keep the side labels away from a door or window at midspan.
            let mid = if w
                .openings
                .iter()
                .any(|o| (o.offset - mid).abs() <= o.width * 0.5)
            {
                let mut gaps = vec![(0., 0.)];
                gaps.extend(w.openings.iter().map(Opening::range));
                gaps.push((w.length(), w.length()));
                gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
                gaps.windows(2)
                    .map(|p| (p[1].0 - p[0].1, (p[1].0 + p[0].1) / 2.))
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap()
                    .1
            } else {
                mid
            };
            let part = self.tools.finish_part;
            let selected_room = if let SurfacePart::Room(id) = part {
                l.room(id)
            } else {
                None
            };
            let runs = if selected_room.is_some()
                || l.rooms.iter().any(|r| r.wall_finishes.contains_key(&w.id))
            {
                l.wall_runs().remove(&w.id).unwrap_or_default()
            } else {
                vec![]
            };
            let mid = selected_room
                .and_then(|r| runs.iter().find(|p| p.room == Some(r.id)))
                .map_or(mid, |p| (p.from + p.to) * 0.5);
            let position = map.to_px(w.point(mid));
            let right = -(map.to_px(w.point(mid + 1.)) - map.to_px(w.point(mid - 1.)))
                .rot90()
                .normalized();
            for (sign, side, label) in [
                (1., WallSide::Right, "Right"),
                (-1., WallSide::Left, "Left"),
            ] {
                let face = position + right * (sign * (w.thickness as f32 * map.k * 0.5 + 43.));
                let region = runs
                    .iter()
                    .find(|r| r.side == side && mid >= r.from && mid < r.to)
                    .and_then(|run| l.room(run.room?));
                let active = match part {
                    SurfacePart::Left => side == WallSide::Left,
                    SurfacePart::Right => side == WallSide::Right,
                    SurfacePart::Room(id) => region.is_some_and(|r| r.id == id),
                    _ => true,
                };
                let paint = rgb(region
                    .and_then(|r| r.wall_finishes.get(&w.id))
                    .unwrap_or_else(|| w.face(side))
                    .color);
                p.circle(
                    face,
                    6.,
                    paint,
                    Stroke::new(1.5_f32, if active { BLUE } else { MUTED }),
                );
                badge(p, face + vec2(0., 18.), tr(label), active);
            }
        }
        if let Some(cursor) = self.plan.cursor {
            let x = map.to_px(cursor);
            if let Some(a) = self.anchor {
                let start = map.to_px(a);
                if self.tool == Tool::Room {
                    let rect = Rect::from_two_pos(start, x);
                    outline(p, rect, 1, Stroke::new(2.5_f32, BLUE));
                    let size = (a - cursor).abs();
                    badge(
                        p,
                        rect.center(),
                        &format!(
                            "{} × {}",
                            length_text(size.x, home.imperial),
                            length_text(size.y, home.imperial)
                        ),
                        true,
                    );
                } else {
                    dimension(
                        p,
                        start,
                        x,
                        &length_text(a.distance(cursor), home.imperial),
                        true,
                    )
                }
            }
            if !self.polygon.is_empty() {
                let mut pts: Vec<_> = self.polygon.iter().map(|p| map.to_px(*p)).collect();
                disc(p, pts[0], 5.);
                pts.push(x);
                p.add(Shape::line(pts, Stroke::new(2.0_f32, BLUE)));
            }
            if let Some(pick) = self.placement() {
                let items = pick.layout(home, l, self.drop_point(cursor));
                if let Err(message) = &items {
                    badge(p, x - vec2(0., 24.), tr(message), false);
                }
                for item in items.unwrap_or_default() {
                    if item.mount.is_some() {
                        if let Ok((id, o)) = l.fit_piece(&item, false)
                            && let Some(w) = l.wall(id)
                        {
                            opening(p, map, w, &o, true);
                            badge(
                                p,
                                map.to_px(w.point(o.offset)) - vec2(0., 24.),
                                &length_text(o.width, home.imperial),
                                true,
                            );
                        } else {
                            badge(
                                p,
                                x - vec2(0., 24.),
                                tr("Place the opening on a wall"),
                                false,
                            );
                        }
                    } else {
                        let size = vec2(item.width as f32, item.depth as f32) * map.k;
                        let rect = Rect::from_center_size(map.to_px(item.pos), size);
                        p.rect_filled(rect, 2, Color::from_rgba_unmultiplied(25, 92, 190, 43));
                        outline(p, rect, 2, Stroke::new(2.0_f32, BLUE));
                    }
                }
            } else if matches!(self.tool, Tool::Door | Tool::Window)
                && let Some((id, o)) = &self.plan.opening
                && let Some(w) = l.wall(*id)
            {
                opening(p, map, w, o, true);
                let center = map.to_px(w.point(o.offset));
                let width = length_text(o.width, home.imperial);
                let label = if (o.offset - w.length() / 2.).abs() < JOIN {
                    format!("{} · {}", width, tr("Centred"))
                } else {
                    width
                };
                badge(p, center - vec2(0., 24.), &label, true);
            } else if self.tool != Tool::Select {
                disc(p, x, 4.)
            }
        }
        if l.walls.is_empty()
            && l.items.is_empty()
            && l.rooms.is_empty()
            && l.notes.is_empty()
            && l.blueprint.is_none()
            && self.tool == Tool::Select
            && self.view == View::Orbit
        {
            let hint = tr(if self.floor().hidden_ids().next().is_some() {
                "All objects hidden · Shift+H to show"
            } else {
                "Choose Room or Wall to start drawing"
            });
            let hint = if r.width() < 380. {
                hint.replace(" · ", "\n")
            } else {
                hint.to_owned()
            };
            let mut job =
                egui::text::LayoutJob::simple(hint, bold(16.), MUTED, (r.width() - 24.).max(1.));
            job.halign = egui::Align::Center;
            let galley = p.layout_job(job);
            p.galley(r.center() - galley.rect.center().to_vec2(), galley, MUTED);
        }
        if let Some((a, b, index)) = self.trace_highlight() {
            let (a, b) = (map.to_px(a), map.to_px(b));
            line(p, a, b, 2., BLUE);
            let offset = if (b - a).x.abs() > (b - a).y.abs() {
                vec2(0., -16.)
            } else {
                vec2(34., 0.)
            };
            disc(p, a, 4.);
            disc(p, b, 4.);
            badge(
                p,
                a + (b - a) * 0.26 + offset,
                &format!("{} {index}", tr("Wall")),
                true,
            );
        }
        let compass = r.right_top() + vec2(-29., 42.);
        let north = home.sun.north.to_radians() as f32;
        let n = vec2(north.sin(), -north.cos());
        p.circle_filled(compass, 16., Color::from_white_alpha(214));
        p.add(Shape::convex_polygon(
            vec![
                compass + n * 13.,
                compass - n * 8. + n.rot90() * 5.,
                compass - n * 4.,
                compass - n * 8. - n.rot90() * 5.,
            ],
            INK,
            Stroke::NONE,
        ));
        p.text(
            compass + n * 23.,
            Align2::CENTER_CENTER,
            "N",
            bold(12.),
            INK,
        );
        let start = r.left_bottom() + vec2(19., -18.);
        let size = [
            100., 200., 500., 1000., 2000., 5000., 10000., 20000., 50000.,
        ]
        .into_iter()
        .find(|mm| mm * map.k > 56.)
        .unwrap_or(50000.);
        let end = start + vec2(size * map.k, 0.);
        line(p, start, end, 1.7, INK);
        for at in [start, end] {
            line(p, at - vec2(0., 5.), at, 1.7, INK)
        }
        p.text(
            start + vec2(0., -7.),
            Align2::LEFT_BOTTOM,
            length_text(size as f64, home.imperial),
            FontId::proportional(12.),
            MUTED,
        );
    }
}

/// Draw the same floor finish, wall cuts and plan symbols in every comparison
/// at a common scale. The full editor's labels are intentionally left out.
pub(in crate::editor) fn room_preview(
    p: &Painter,
    r: Rect,
    home: &Project,
    level: usize,
    room: &Room,
    items: &[Item],
    cache: &mut HashMap<String, egui::TextureHandle>,
) {
    let Some((a, b)) = bounds(room.points.iter().copied()) else {
        return;
    };
    let size = (b - a).as_vec2().max(bevy::math::Vec2::ONE);
    let scale = ((r.width() - 14.) / size.x).min((r.height() - 14.) / size.y);
    let map = Map {
        focus: (a + b) * 0.5,
        screen: r.center(),
        k: scale,
    };
    let floor = &home.levels[level];
    let canvas = p.with_clip_rect(r);
    draw_floor(
        &canvas,
        map,
        room,
        rgb(scene::tint(room.surface.color, [255; 3], 0.50)),
        Stroke::new(1.0_f32, DIVIDER),
    );
    preview_items(&canvas, map, home, items, cache);
    for &id in &room.boundary {
        if let Some(w) = floor.wall(id) {
            wall_line(&canvas, map, w, false);
            for o in &w.openings {
                opening(&canvas, map, w, o, false);
            }
        }
    }
}

fn preview_items(
    p: &Painter,
    map: Map,
    home: &Project,
    items: &[Item],
    cache: &mut HashMap<String, egui::TextureHandle>,
) {
    for item in items {
        let points = item.points().map(|v| map.to_px(v));
        if map.k * (item.width as f32) < 3. || items.len() > 120 {
            p.add(Shape::convex_polygon(
                points.into(),
                rgb(item.surface.color),
                Stroke::NONE,
            ));
        } else {
            let texture = icon_texture(p.ctx(), cache, home, item, true);
            textured_item(p, points, texture);
        }
    }
}

/// A visual export honours layer switches. Project data and cost reports
/// include everything. Use the same slices for the counts and the thumbnail.
pub(in crate::editor) fn preview_parts(
    level: &Level,
    inventory: bool,
) -> (&[Wall], &[Room], &[Item]) {
    let structure = inventory || !level.layers[0].hidden;
    let furniture = inventory || !level.layers[1].hidden;
    (
        if structure { &level.walls } else { &[] },
        if structure { &level.rooms } else { &[] },
        if furniture { &level.items } else { &[] },
    )
}

/// A compact floor key for the export scope. Reuse the plan's floor cutouts,
/// door swings and furniture silhouettes, without the editing overlays.
pub(in crate::editor) fn floor_preview(
    ui: &Ui,
    r: Rect,
    home: &Project,
    (walls, rooms, items): (&[Wall], &[Room], &[Item]),
    cache: &mut HashMap<String, egui::TextureHandle>,
) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, 4, PAPER);
    let Some((a, b)) = bounds(
        walls
            .iter()
            .flat_map(|w| w.spans().flat_map(|(a, b)| [a, b]))
            .chain(items.iter().flat_map(Item::points))
            .chain(rooms.iter().flat_map(|r| r.points.iter().copied())),
    ) else {
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            tr("Empty floor"),
            FontId::proportional(13.),
            MUTED,
        );
        return;
    };
    let size = (b - a).as_vec2().max(bevy::math::Vec2::ONE);
    // Allow the swing of an exterior door to extend beyond the wall.
    let margin = walls
        .iter()
        .flat_map(|w| &w.openings)
        .filter(|o| o.kind == OpeningKind::Door)
        .map(|o| o.width as f32)
        .fold(0., f32::max);
    let size = size + bevy::math::Vec2::splat(2. * margin);
    let map = Map {
        focus: (a + b) * 0.5,
        screen: r.center(),
        k: ((r.width() - 9.) / size.x).min((r.height() - 9.) / size.y),
    };
    for room in rooms {
        let color = rgb(scene::tint(room.surface.color, [255; 3], 0.55));
        draw_floor(&p, map, room, color, Stroke::new(1.0_f32, DIVIDER));
    }
    preview_items(&p, map, home, items, cache);
    for wall in walls {
        wall_line(&p, map, wall, false);
        for o in &wall.openings {
            opening(&p, map, wall, o, false);
        }
    }
}
