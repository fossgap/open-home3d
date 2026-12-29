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
fn draw_joints<'a>(p: &Painter, map: Map, s: &Surface, rings: impl Iterator<Item = &'a [Point]>) {
    // At a typical split-view zoom even a full-size plank can be just
    // 6–9 pixels wide. Keep its long grain and stagger visible there.
    let pitch = if s.is_plank_floor() { 5. } else { 10. };
    for [a, b] in s.tile_lines(rings, pitch / f64::from(map.k)) {
        line(
            p,
            map.to_px(a),
            map.to_px(b),
            0.7,
            Color::from_black_alpha(32),
        );
    }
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
    reserved: &[Rect],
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
            .filter(|o| o.intersects(box_))
            .map(|o| o.intersect(box_).area())
            .sum::<f32>();
        // Fixed symbols cannot move. Return no position when even the
        // best candidate would cover one so a compact label can be tried.
        if reserved.iter().any(|o| o.intersects(box_)) {
            return None;
        }
        Some(distance + area / box_.area() * 1.25)
    };
    if let Some(s) = evaluate(center) {
        if s == 0. || (obstacles.is_empty() && reserved.is_empty()) || room.points.len() > 150 {
            return Some(center);
        }
        score = s;
        best = Some(center)
    }
    let divisions = if room.points.len() > 150 {
        2
    } else if reserved.is_empty() {
        6
    } else {
        10
    };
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
/// Slide a conflicting value along its own dimension line. Endpoints
/// and hit testing stay in model coordinates.
fn dimension_tag(a: Pos2, b: Pos2, text: &str, occupied: &[Rect]) -> Rect {
    let size = vec2(11. + text.chars().count() as f32 * 6.7, 21.);
    let mid = a + (b - a) * 0.5;
    let mut tag = Rect::from_center_size(mid, size);
    if occupied.iter().any(|r| r.intersects(tag)) {
        let v = (b - a).normalized();
        let limit = a.distance(b) * 0.5 - size.dot(v.abs()) * 0.5 - 2.;
        for off in (1..=16).flat_map(|j| [j as f32 * 8., -(j as f32) * 8.]) {
            if off.abs() > limit {
                break;
            }
            let candidate = Rect::from_center_size(mid + v * off, size);
            if !occupied.iter().any(|r| r.intersects(candidate)) {
                tag = candidate;
                break;
            }
        }
    }
    tag
}

pub(in crate::editor) fn dimension(p: &Painter, a: Pos2, b: Pos2, text: &str, active: bool) {
    dimension_at(p, a, b, text, active, a + (b - a) * 0.5)
}
fn dimension_at(p: &Painter, a: Pos2, b: Pos2, text: &str, active: bool, at: Pos2) {
    let c = if active { BLUE } else { MUTED };
    let vec = (b - a).normalized();
    let tick = (vec + vec.rot90()) * 3.;
    line(p, a, b, 1., c);
    for v in [a, b] {
        line(p, v - tick, v + tick, 1.35, c)
    }
    badge(p, at, text, active)
}
fn wall_line(p: &Painter, map: Map, w: &Wall, selected: bool) {
    if w.divider() && !selected {
        return;
    }
    let thickness = (map.k * w.thickness as f32).max(3.2);
    let color = if selected { BLUE } else { INK };
    for (a, b) in w.spans() {
        let start = if a.distance(w.a) < 0.01 {
            w.caps()[0] as f32
        } else {
            1.
        };
        let end = if b.distance(w.b) < 0.01 {
            w.caps()[1] as f32
        } else {
            1.
        };
        let a = map.to_px(a);
        let b = map.to_px(b);
        let v = (b - a).normalized() * thickness / 2.;
        let t = v.rot90();
        p.add(Shape::convex_polygon(
            vec![
                a - v * start + t,
                a - v * start - t,
                b + v * end - t,
                b + v * end + t,
            ],
            color,
            Stroke::NONE,
        ));
    }
}
fn opening(p: &Painter, map: Map, w: &Wall, o: &Opening, selected: bool) {
    if w.divider() && !selected {
        return;
    }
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
        if let Some(leaf) = o.window_symbol(w) {
            let [hinge, tip] = leaf.panel();
            line(p, map.to_px(hinge), map.to_px(tip), 1.15, color);
            p.add(Shape::line(
                leaf.trace()
                    .into_iter()
                    .map(|point| map.to_px(point))
                    .collect(),
                Stroke::new(1.0_f32, color),
            ));
        }
        for k in 1..o.columns() {
            let at = a + axis * k as f32 / o.columns() as f32;
            line(p, at - offset, at + offset, 1., color);
        }
    }
    if o.kind == OpeningKind::Door || o.original().is_some() {
        for leaf in o.plan_leaves(w) {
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
        let mut avoid = Vec::new();
        let k = map.k as f64;
        if !l.layers[0].hidden {
            for room in &l.rooms {
                let c = if selected(room.id) {
                    LIGHT
                } else {
                    rgb(scene::tint(
                        room.surface.representative_color(),
                        [255; 3],
                        0.62,
                    ))
                };
                let stroke = Stroke::new(1.0_f32, DIVIDER);
                let cuts = self.scene.through_cuts();
                if !room.floor_hidden && cuts.has_shafts(l) {
                    for plate in cuts.plates(l, room, false, &[]) {
                        draw_surface(p, map, plate.rings(), Some(plate.triangles()), c, stroke);
                        draw_joints(p, map, &room.surface, plate.rings());
                    }
                } else {
                    draw_floor(p, map, room, c, stroke);
                    if !room.floor_hidden {
                        draw_joints(p, map, &room.surface, room.rings());
                    }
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
                if item.service_device() {
                    continue;
                }
                let points = item.points().map(|v| map.to_px(v));
                if !r.intersects(Rect::from_points(&points)) {
                    continue;
                }
                if item.ceiling_drop() && !selected(item.id) {
                    flush(&mut footprints);
                    p.extend(Shape::dashed_line(
                        &[points[0], points[1], points[2], points[3], points[0]],
                        Stroke::new(1.15_f32, rgb([108, 117, 127])),
                        6.,
                        4.,
                    ));
                    continue;
                }
                if item.kind == "roof" {
                    flush(&mut footprints);
                    p.add(Shape::closed_line(
                        points.to_vec(),
                        Stroke::new(
                            1.5_f32,
                            rgb(scene::shade(item.surface.representative_color(), 0.82)),
                        ),
                    ));
                    continue;
                }
                let width = map.k * item.width as f32;
                if (width < 8. || l.items.len() > 600 && width < 24.) && !selected(item.id) {
                    let base = footprints.vertices.len() as u32;
                    let outline = rgb(scene::shade(item.surface.representative_color(), 0.65));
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
                            footprints.colored_vertex(
                                point + offset,
                                rgb(item.surface.representative_color()),
                            );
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
        }
        let mut reserved = Vec::new();
        if !l.layers[2].hidden {
            // Paint links under the room lettering. Device symbols and
            // reference tags are positioned after the lettering is known.
            for note in &l.notes {
                let Some(link) = &note.connection else {
                    continue;
                };
                let active = selected(note.id);
                let ink = if active { BLUE } else { rgb(link.ink()) };
                let path = note.path(l);
                for pair in path.windows(2) {
                    for [a, b] in link.strokes(pair[0], pair[1], 6. / map.k as f64) {
                        line(
                            p,
                            map.to_px(a),
                            map.to_px(b),
                            if active { 2.3 } else { 1.25 },
                            ink,
                        );
                    }
                }
                if active {
                    for v in path {
                        disc(p, map.to_px(v), 3.2);
                    }
                }
            }

            if !l.services_hidden && !l.layers[1].hidden {
                reserved.extend(
                    l.items
                        .iter()
                        .filter(|i| i.service_device())
                        .take(512)
                        .map(|i| Rect::from_center_size(map.to_px(i.pos), Vec2::splat(15.))),
                );
            }
            // Draw the dimension lines below room names. Keep the
            // values legible by reserving their rectangles first.
            for (index, n) in l
                .notes
                .iter()
                .filter(|n| !n.technical() && n.end.is_some())
                .enumerate()
            {
                let end = n.end.unwrap();
                let text = length_text(n.pos.distance(end), home.imperial);
                let (a, b) = (map.to_px(n.pos), map.to_px(end));
                let at = if index < 256 {
                    let tag = dimension_tag(a, b, &text, &reserved);
                    reserved.push(tag);
                    avoid.push((
                        map.world(tag.center()),
                        pt(tag.width() as f64, tag.height() as f64) * (0.53 / k),
                    ));
                    tag.center()
                } else {
                    a + (b - a) * 0.5
                };
                dimension_at(p, a, b, &text, selected(n.id), at);
            }
        }
        if !l.layers[0].hidden {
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
                if !l.layers[2].hidden {
                    for n in l.notes.iter().filter(|n| !n.technical()).take(256) {
                        if let Some(b) = n.end {
                            obstacles.push(
                                Rect::from_two_pos(map.to_px(n.pos), map.to_px(b)).expand(1.1),
                            );
                        }
                    }
                }
                if l.walls.len() < 150 {
                    for wall in &l.walls {
                        for o in &wall.openings {
                            for leaf in o.plan_leaves(wall).into_iter().chain(o.window_symbol(wall))
                            {
                                let (lo, hi) = leaf.envelope();
                                obstacles.push(
                                    Rect::from_two_pos(map.to_px(lo), map.to_px(hi)).expand(2.),
                                );
                            }
                        }
                    }
                }
                for room in l.rooms.iter().filter(|r| !r.floor_hidden) {
                    let (lo, hi) = bounds(room.points.iter().copied()).unwrap();
                    let width = (hi.x - lo.x) as f32 * map.k;
                    if width < 28. {
                        continue;
                    }
                    let compact = width < 102.;
                    let label = p.layout_no_wrap(
                        room.name.clone(),
                        bold(if compact { 11.5 } else { 13.5 }),
                        INK,
                    );
                    let area = p.layout_no_wrap(
                        area_text(self.scene.through_cuts().room_area(l, room), home.imperial),
                        FontId::proportional(if compact { 11. } else { 12.5 }),
                        MUTED,
                    );
                    let padding = if compact { 6. } else { 14. };
                    let place = |(name, measure): (bool, bool)| {
                        let size = match (name, measure) {
                            (true, true) => vec2(
                                label.size().x.max(area.size().x) + padding,
                                if compact { 33. } else { 40. },
                            ),
                            (true, false) => label.size() + vec2(5., 2.),
                            _ => area.size() + vec2(5., 2.),
                        };
                        if size.x + 8. > width {
                            return None;
                        }
                        let center =
                            label_position(room, map, size, &obstacles, &reserved, |point| {
                                !self.scene.through_cuts().over_shaft(l, point, 0.)
                            })?;
                        Some((center, size, name, measure))
                    };
                    let Some((center, size, show_name, show_measure)) =
                        [(true, true), (true, false), (false, true)]
                            .into_iter()
                            .find_map(place)
                    else {
                        continue;
                    };
                    let offset = if show_name && show_measure {
                        size.y * 0.2
                    } else {
                        0.
                    };
                    let rect = Rect::from_center_size(center, size);
                    avoid.push((
                        map.world(center),
                        pt(size.x as f64, size.y as f64) * (0.5 / k),
                    ));
                    p.rect_filled(rect, 4, Color::from_white_alpha(231));
                    if show_name {
                        p.galley(center - label.size() * 0.5 - vec2(0., offset), label, INK);
                    }
                    if show_measure {
                        p.galley(center - area.size() * 0.5 + vec2(0., offset), area, MUTED);
                    }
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
                    let text = length_text(a.distance(b), home.imperial);
                    let at = dimension_tag(x + v, y + v, &text, &reserved).center();
                    dimension_at(p, x + v, y + v, &text, false, at)
                }
            }
        }
        self.plan.label_boxes.clear();
        if !l.layers[2].hidden {
            let layout = l.service_layout(5.3 / k, home.imperial, avoid);
            for mark in layout.marks {
                let at = map.to_px(mark.at);
                let ink = if selected(mark.id) {
                    BLUE
                } else {
                    rgb(mark.color)
                };
                if map.k > 0.065
                    && let Some((pos, label)) = mark.label
                {
                    let to = map.to_px(pos);
                    line(p, at, to, 0.9, ink);
                    let text = p.layout_no_wrap(label, FontId::proportional(10.5), ink);
                    p.rect_filled(
                        Rect::from_center_size(to, text.size() + vec2(4., 2.)),
                        2,
                        Color::from_white_alpha(240),
                    );
                    p.galley(to - text.size() * 0.5, text, ink);
                }
                let radius = if mark.light { 5.5 } else { 3.65 };
                let stroke = Stroke::new(1.45_f32, ink);
                if mark.square {
                    p.rect(
                        Rect::from_center_size(at, vec2(radius * 2., radius * 2.)),
                        1,
                        WHITE,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                } else {
                    p.circle(at, radius, WHITE, stroke);
                }
                if mark.light {
                    for side in [-1., 1.] {
                        let v = vec2(3.35, 3.35 * side);
                        line(p, at - v, at + v, 1.1, ink);
                    }
                }
            }
            for note in l
                .notes
                .iter()
                .filter(|n| n.end.is_none() && n.connection.is_none())
            {
                let pos = map.to_px(note.pos);
                let anchor = layout.tags.get(&note.id).map_or(pos, |at| map.to_px(*at));
                if anchor.distance(pos) > 0.5 {
                    line(p, pos, anchor, 0.8, rgb(note.style.color));
                }
                let bounds = lettering::draw(
                    p,
                    anchor,
                    note.code.as_deref().unwrap_or(&note.text),
                    &note.style,
                    selected(note.id),
                );
                // Pointer and marquee tests use local axes about the
                // original anchor, including a displaced reference tag.
                let local = egui::emath::Rot2::from_angle(-note.style.angle.to_radians() as f32)
                    * (anchor - pos);
                self.plan
                    .label_boxes
                    .insert(note.id, bounds.translate(local));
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
        rgb(scene::tint(
            room.surface.representative_color(),
            [255; 3],
            0.50,
        )),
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
                rgb(item.surface.representative_color()),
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
        let color = rgb(scene::tint(
            room.surface.representative_color(),
            [255; 3],
            0.55,
        ));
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

#[cfg(test)]
mod annotation_tests {
    use super::*;
    #[test]
    fn neighbouring_dimensions_keep_their_readouts_separate_and_on_the_line() {
        let first = dimension_tag(pos2(40., 0.), pos2(40., 250.), "2.50 m", &[]);
        let other = dimension_tag(pos2(58., 50.), pos2(58., 200.), "1.50 m", &[first]);
        assert!(!other.intersects(first));
        assert_eq!(other.center().x, 58.);
        assert!((50.0..200.0).contains(&other.center().y));
    }
    #[test]
    fn compact_room_name_can_replace_two_lines_beside_a_central_light() {
        let mut p = Project::blank();
        p.room_rect(0, Point::ZERO, pt(1480., 1640.)).unwrap();
        let room = &p.levels[0].rooms[0];
        let map = Map {
            screen: pos2(0., 0.),
            focus: Point::ZERO,
            k: 0.04,
        };
        let fixed = Rect::from_center_size(map.to_px(room.center()), Vec2::splat(15.));
        assert!(label_position(room, map, vec2(41., 33.), &[], &[fixed], |_| true).is_none());
        let size = vec2(27., 16.);
        let at = label_position(room, map, size, &[], &[fixed], |_| true).unwrap();
        assert!(!Rect::from_center_size(at, size).intersects(fixed));
    }

    #[test]
    fn room_labels_clear_light_points_at_plan_scale() {
        let mut p = Project::blank();
        p.room_rect(0, Point::ZERO, pt(3050., 4200.)).unwrap();
        let room = &p.levels[0].rooms[0];
        let map = Map {
            screen: pos2(0., 0.),
            focus: Point::ZERO,
            k: 0.06,
        };
        let fixed = Rect::from_center_size(map.to_px(room.center()), Vec2::splat(15.));
        let size = vec2(80., 40.);
        let at = label_position(room, map, size, &[], &[fixed], |_| true).unwrap();
        assert!(!Rect::from_center_size(at, size).intersects(fixed));
        assert!(room.contains(map.world(at)));
    }
}
