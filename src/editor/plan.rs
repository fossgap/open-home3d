use super::*;
use egui::{CursorIcon, Painter, PointerButton, Shape};

mod drawing;
mod visitor;
pub(super) use drawing::*;

#[derive(Clone, Copy)]
pub(super) struct Map {
    pub screen: Pos2,
    pub focus: Point,
    pub k: f32,
}
impl Map {
    pub fn to_px(self, p: Point) -> Pos2 {
        let d = (p - self.focus).as_vec2() * self.k;
        self.screen + vec2(d.x, d.y)
    }
    pub fn world(&self, p: Pos2) -> Point {
        let d = (p - self.screen) / self.k;
        self.focus + pt(d.x as f64, d.y as f64)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum DragKind {
    Body,
    Start,
    End,
    Rotate,
    Resize,
    Pan,
}
fn resize_cursor(degrees: f64) -> CursorIcon {
    // The local south-east corner turns with the item. Quantize to the
    // nearest of the four bidirectional system cursors.
    match (degrees.rem_euclid(180.) / 45.).round() as i32 {
        1 => CursorIcon::ResizeVertical,
        2 => CursorIcon::ResizeNeSw,
        3 => CursorIcon::ResizeHorizontal,
        _ => CursorIcon::ResizeNwSe,
    }
}
#[derive(Clone, Copy)]
pub(super) struct Drag {
    start: Point,
    id: Id,
    kind: DragKind,
}
#[derive(Clone, Copy)]
pub(super) struct PlanDrag {
    drag: Drag,
    map: Map,
}
#[derive(Clone, Copy)]
pub(super) struct ModelDrag {
    viewport: Rect,
    drag: Drag,
    pub pose: CameraPose,
    height: f32,
}
pub(super) struct RoomDraft {
    pub start: Point,
    pub size: Point,
    pub sign: Point,
}
impl Default for RoomDraft {
    fn default() -> Self {
        Self {
            start: Point::ZERO,
            size: pt(4000., 3000.),
            sign: Point::ONE,
        }
    }
}
pub(super) struct PlanState {
    pub room: RoomDraft,
    pub drag: Option<PlanDrag>,
    visitor: Option<visitor::Grab>,
    tracked_visitor: Option<(Point, Vec2)>,
    zoom: f32,
    pan: Vec2,
    fit: Option<(Point, Point)>,
    pub cursor: Option<Point>,
    pub reveal: Option<Point>,
    pub reference: f64,
    opening: Option<(Id, Opening)>,
}
impl Default for PlanState {
    fn default() -> Self {
        Self {
            drag: None,
            visitor: None,
            tracked_visitor: None,
            room: RoomDraft::default(),
            zoom: 1.,
            pan: Vec2::ZERO,
            fit: None,
            cursor: None,
            reveal: None,
            reference: 0.,
            opening: None,
        }
    }
}
impl PlanState {
    fn map(&self, r: Rect) -> Map {
        // Selecting an object during a drag may change the inspector's
        // width. Keep a single projection from press through release.
        if let Some(grab) = self.drag
            && grab.drag.kind != DragKind::Pan
        {
            return grab.map;
        }
        let (a, b) = self.fit.unwrap_or((Point::ZERO, pt(7500., 5500.)));
        let size = (b - a).as_vec2().max(glam_size(1000., 1000.));
        let k = ((r.width() - 114.).max(60.) / size.x).min((r.height() - 112.).max(60.) / size.y)
            * self.zoom;
        Map {
            screen: r.center() + self.pan,
            focus: (a + b) * 0.5,
            k,
        }
    }
    fn zoom(&mut self, ratio: f32, mouse: Pos2, rect: Rect) {
        let zoom = (self.zoom * ratio).clamp(0.08, 24.);
        let at = mouse - rect.center();
        self.pan = at + (self.pan - at) * (zoom / self.zoom);
        self.zoom = zoom;
    }
}
fn glam_size(x: f32, y: f32) -> bevy::math::Vec2 {
    bevy::math::Vec2::new(x, y)
}
impl Editor {
    pub(super) fn begin_room(&mut self) {
        self.side = Side::Inspect;
        self.sidebar = true;
        let l = self.display_floor();
        let mut room = RoomDraft::default();
        let selected = self
            .selection
            .first()
            .and_then(|id| l.room(*id))
            .filter(|r| !r.boundary.is_empty());
        // When extending a room, start at its top-right corner and use its clear
        // depth. The designer can also click a different starting corner.
        let corners = l
            .walls
            .iter()
            .filter(|w| selected.is_none_or(|r| r.boundary.contains(&w.id)))
            .flat_map(|w| [w.a, w.b]);
        if let Some((a, b)) = bounds(corners) {
            room.start = pt(b.x, a.y);
            room.size.x = 3000.;
            if let Some((lo, hi)) = selected.and_then(|r| bounds(r.points.iter().copied())) {
                room.size.y = (hi.y - lo.y).max(200.);
            }
            if selected.is_some()
                && let Ok(far) = measured_corner(l, room.start, room.size)
            {
                let (lo, hi) = l.bounds();
                self.plan.fit = Some((lo.min(room.start), hi.max(far)));
                self.plan.pan = Vec2::ZERO;
                self.plan.zoom = 1.;
            }
        }
        self.plan.room = room;
    }
    pub(super) fn insert_measured_room(&mut self) {
        let room = &self.plan.room;
        let command = Command::AddMeasuredRoom {
            a: self.anchor.unwrap_or(room.start),
            clear: room.size * room.sign,
        };
        if let Some(id) = self.execute(command) {
            self.set_tool(Tool::Select);
            self.reset_views();
            self.select(Some(id), false);
        }
    }
    fn handle(&self, p: Point, map: Map) -> Option<(Id, DragKind)> {
        let slop = 7. / map.k as f64;
        let l = self.display_floor();
        if let &[id] = self.selection.as_slice() {
            if let Some(w) = l.wall(id) {
                if p.distance(w.a) < slop {
                    return Some((id, DragKind::Start));
                }
                if p.distance(w.b) < slop {
                    return Some((id, DragKind::End));
                }
            }
            if let Some(i) = l.item(id) {
                let rotate_at = i.pos
                    + rotate(
                        pt(0., -i.depth / 2. - 25. / map.k as f64),
                        i.angle.to_radians(),
                    );
                if p.distance(rotate_at) < slop {
                    return Some((id, DragKind::Rotate));
                }
                if p.distance(i.points()[2]) < slop {
                    return Some((id, DragKind::Resize));
                }
            }
        }
        None
    }
    fn plan_cursor(&self, id: Id, kind: DragKind, active: bool) -> CursorIcon {
        if kind != DragKind::Pan && self.floor().editable(id).is_err() {
            return CursorIcon::NotAllowed;
        }
        match kind {
            DragKind::Rotate if !active => CursorIcon::Grab,
            DragKind::Rotate | DragKind::Pan => CursorIcon::Grabbing,
            DragKind::Resize => resize_cursor(self.floor().item(id).map_or(0., |i| i.angle)),
            DragKind::Start | DragKind::End | DragKind::Body => CursorIcon::Move,
        }
    }
    fn hit(&self, p: Point, map: Map) -> Option<(Id, DragKind)> {
        if let Some(handle) = self.handle(p, map) {
            return Some(handle);
        }
        let slop = 7. / map.k as f64;
        let l = self.display_floor();
        let body = |id| Some((id, DragKind::Body));
        if !l.layers[2].hidden {
            for n in l.notes.iter().rev() {
                if n.end
                    .map_or(n.pos.distance(p), |end| segment_projection(p, n.pos, end).1)
                    < slop * 1.6
                {
                    return body(n.id);
                }
            }
        }
        if !l.layers[0].hidden {
            for w in &l.walls {
                let (s, d) = w.project(p);
                if d <= w.thickness / 2. + slop
                    && let Some(o) = w
                        .openings
                        .iter()
                        .find(|o| (o.offset - s).abs() <= o.width * 0.5)
                {
                    return body(o.id);
                }
            }
        }
        if !l.layers[1].hidden
            && let Some(i) = l
                .items
                .iter()
                .filter(|i| {
                    if i.kind == "roof" {
                        edges(&i.points()).any(|(a, b)| segment_projection(p, a, b).1 < slop * 1.6)
                    } else {
                        i.contains(p)
                    }
                })
                .max_by(|a, b| (a.elevation + a.height).total_cmp(&(b.elevation + b.height)))
        {
            return body(i.id);
        }
        if !l.layers[0].hidden {
            for w in &l.walls {
                for o in &w.openings {
                    if o.leaves(w).iter().any(|leaf| {
                        let [a, b] = leaf.panel();
                        segment_projection(p, a, b).1 < slop
                    }) {
                        return body(o.id);
                    }
                }
            }
            if let Some((w, _, d)) = l.nearest_wall(p)
                && d <= w.thickness / 2. + slop
            {
                return body(w.id);
            }
            if let Some(r) = l.rooms.iter().find(|r| r.contains(p)) {
                return body(r.id);
            }
        }
        None
    }
    fn snapped(&self, p: Point, map: Map, shift: bool, free: bool) -> Point {
        let from = self.anchor.or_else(|| self.polygon.last().copied());
        if free {
            return p;
        }
        if self.snapping {
            snap(
                self.display_floor(),
                p,
                from,
                self.grid,
                (9. / map.k as f64).min(170.),
                shift,
            )
        } else if shift {
            snap(self.display_floor(), p, from, 0., 0., true)
        } else {
            p
        }
    }
    fn drop_item(&mut self, kind: String, at: Point) {
        let at = if self.snapping {
            (at / self.grid).round() * self.grid
        } else {
            at
        };
        if let Some(id) = self.execute(Command::Place {
            kind,
            at,
            angle: 0.,
        }) {
            self.set_tool(Tool::Select);
            self.select(Some(id), false);
            self.check_clearance(id)
        }
    }
    pub(super) fn check_clearance(&mut self, id: Id) {
        if let Some(i) = self.floor().item(id) {
            let warnings =
                self.scene
                    .through_cuts()
                    .clearance(self.floor(), self.level, i, &self.stairs);
            if let Some(reason) = warnings.first() {
                self.message(format!("{} · {}", tr("Clearance"), locale::notice(reason)))
            }
        }
    }
    pub(super) fn complete_floor(&mut self, cut: bool) {
        if self.polygon.len() < 3 {
            self.fail("Pick at least three corners");
            return;
        }
        let points = self.polygon.clone();
        let command = if cut {
            let Some(room) = self
                .floor()
                .rooms
                .iter()
                .filter(|r| r.accepts_void(&points))
                .min_by(|a, b| a.area().total_cmp(&b.area()))
            else {
                self.fail("Keep the cutout inside the floor and clear of other openings.");
                return;
            };
            Command::CutFloor {
                id: room.id,
                points,
            }
        } else {
            Command::AddFloor {
                points,
                name: "Floor".into(),
            }
        };
        if let Some(id) = self.execute(command) {
            self.set_tool(Tool::Select);
            self.select(Some(id), false)
        }
    }
    fn opening_at(&self, raw: Point, map: Map, free: bool) -> Result<(Id, Opening)> {
        let kind = if self.tool == Tool::Door {
            OpeningKind::Door
        } else {
            OpeningKind::Window
        };
        let (w, offset, d) = self
            .display_floor()
            .nearest_wall(raw)
            .ok_or("Draw a wall first")?;
        if d > f64::max(w.thickness, 20. / map.k as f64) {
            return Err("Place the opening on a wall".into());
        }
        self.floor().editable(w.id)?;
        let mut o = Opening::new(0, kind, offset);
        let len = w.length();
        if len < o.width {
            return Err("This wall is shorter than the opening".into());
        }
        if self.snapping && !free {
            o.offset = if (offset - len * 0.5).abs() <= (8. / map.k as f64).min(100.) {
                len * 0.5
            } else {
                (offset / self.grid).round() * self.grid
            }
        }
        o.offset = o.offset.clamp(o.width / 2., len - o.width / 2.);
        let mut test = w.clone();
        test.openings.push(o.clone());
        test.validate()?;
        Ok((w.id, o))
    }
    fn place_tool(&mut self, at: Point, raw: Point, map: Map, shift: bool, alt: bool) {
        match self.tool.clone() {
            Tool::Select => {
                let id = self.hit(raw, map).map(|p| p.0);
                self.select(id, shift)
            }
            Tool::Place(key) => self.drop_item(key, at),
            Tool::Wall | Tool::Room | Tool::Dimension => {
                if let Some(a) = self.anchor {
                    if a.distance(at) < 10. {
                        self.fail("Choose a different endpoint");
                        return;
                    }
                    let cmd = match self.tool {
                        Tool::Wall => Command::wall(a, at),
                        Tool::Room => Command::AddRoom { a, b: at },
                        _ => Command::Note {
                            at: a,
                            end: Some(at),
                            text: String::new(),
                        },
                    };
                    if let Some(id) = self.execute(cmd) {
                        if self.tool == Tool::Wall {
                            self.anchor = Some(at)
                        } else {
                            self.set_tool(Tool::Select);
                            self.select(Some(id), false)
                        }
                    }
                } else {
                    self.anchor = Some(at)
                }
            }
            Tool::Door | Tool::Window => {
                let (wall, o) = match self.opening_at(raw, map, alt) {
                    Ok(target) => target,
                    Err(message) => {
                        self.fail(message);
                        return;
                    }
                };
                if let Some(id) = self.execute(Command::Open {
                    height: None,
                    sill: None,
                    wall,
                    kind: o.kind,
                    offset: o.offset,
                    width: o.width,
                }) {
                    self.set_tool(Tool::Select);
                    self.select(Some(id), false)
                }
            }
            Tool::Text => {
                if let Some(id) = self.execute(Command::Note {
                    at,
                    text: "Note".into(),
                    end: None,
                }) {
                    self.set_tool(Tool::Select);
                    self.select(Some(id), false)
                }
            }
            Tool::Floor => {
                if self.polygon.len() >= 3 && self.polygon[0].distance(raw) * map.k as f64 <= 12. {
                    self.complete_floor(shift)
                } else {
                    self.polygon.push(at)
                }
            }
            Tool::Calibrate => {
                if let Some(a) = self.anchor {
                    self.plan.reference = raw.distance(a);
                    self.set_tool(Tool::Select);
                    self.side = Side::House;
                    self.sidebar = true;
                    self.message("Enter the known distance under Blueprint")
                } else {
                    self.anchor = Some(raw)
                }
            }
        }
    }
    fn drag_preview(&mut self, drag: Drag, raw: Point, shift: bool, free: bool) {
        let level = self.level;
        let mut p = self.history.project().clone();
        let l = &self.history.project().levels[level];
        let id = drag.id;
        let mut delta = raw - drag.start;
        if shift && drag.kind == DragKind::Body {
            if delta.x.abs() > delta.y.abs() {
                delta.y = 0.
            } else {
                delta.x = 0.
            }
        }
        let grid = if self.snapping && !free {
            self.grid
        } else {
            1.
        };
        // A small depth error in a perspective drag must not skew both
        // neighbouring rooms. Alt intentionally releases this constraint.
        if self.model_drag.is_some()
            && self.selection.len() == 1
            && !free
            && let Some(w) = l.wall(id)
        {
            let normal = (w.b - w.a).normalize_or_zero().perp();
            delta = normal * (delta.dot(normal) / grid).round() * grid;
        } else {
            delta = (delta / grid).round() * grid;
        }
        let result = (|| -> Result<()> {
            l.editable(id)?;
            match drag.kind {
                DragKind::Start | DragKind::End => {
                    let end = drag.kind == DragKind::End;
                    let w = l.wall(id).ok_or("Unknown wall")?;
                    let start = if end { w.b } else { w.a };
                    let mut to = start + delta;
                    if !free
                        && self.snapping
                        && let Some(anchor) = l
                            .walls
                            .iter()
                            .filter(|w| w.id != id && !w.hidden)
                            .flat_map(|w| [w.a, w.b])
                            .find(|q| q.distance(to) < 65.)
                    {
                        to = anchor
                    }
                    p.move_wall(level, id, to - start, Some(end))?
                }
                DragKind::Rotate | DragKind::Resize => {
                    let item = p.levels[level]
                        .items
                        .iter_mut()
                        .find(|i| i.id == id)
                        .ok_or("Unknown furniture")?;
                    if drag.kind == DragKind::Rotate {
                        let step = if shift {
                            45.
                        } else if free {
                            1.
                        } else {
                            5.
                        };
                        item.angle = (((raw - item.pos).to_angle().to_degrees() + 90.) / step)
                            .round()
                            * step;
                    } else {
                        let size = (item.local(raw).abs() * 2. / grid).round() * grid;
                        item.width = size.x.max(10.);
                        item.depth = size.y.max(10.);
                    }
                }
                DragKind::Body => {
                    if self.selection.contains(&id) && self.selection.len() > 1 {
                        p.move_selection(level, &self.selection, delta)?;
                    } else {
                        Command::Move { id, delta }.apply(&mut p, level)?;
                    }
                }
                DragKind::Pan => {}
            }
            p.validate()
        })();
        match result {
            Ok(()) => {
                if &p != self.project() {
                    self.draft = Some(p);
                    // The plan uses the validated draft immediately. In Faster preview,
                    // group mesh rebuilds while a large scene is moving.
                    if self.throttle_drag() {
                        self.displayed = Self::display_copy(self.project());
                        self.pending_mesh = true;
                        self.last_edit = Instant::now();
                    } else {
                        self.refresh()
                    }
                }
                self.status.clear()
            }
            Err(e) => self.fail(e),
        }
    }
    fn finish_drag(&mut self) {
        if let Some(drag) = self
            .plan
            .drag
            .take()
            .map(|grab| grab.drag)
            .or_else(|| self.model_drag.take().map(|g| g.drag))
            && let Some(p) = self.draft.take()
        {
            let result = self.history.commit("Drag", p);
            if let Err(e) = result {
                self.fail(e);
                self.refresh()
            } else {
                self.check_clearance(drag.id)
            }
        }
    }
    fn input_plan(&mut self, r: &egui::Response, map: Map) {
        let ctx = &r.ctx;
        let (pos, start, shift, alt, scroll, space, released) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.press_origin(),
                i.modifiers.shift,
                i.modifiers.alt,
                i.smooth_scroll_delta.y,
                i.key_down(Key::Space),
                i.pointer.any_released(),
            )
        });
        let Some(mouse) = pos else {
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.cancel_visitor_drag();
            }
            return;
        };
        if self.plan.drag.is_none() && self.plan.visitor.is_none() && r.hovered() && scroll != 0. {
            self.plan.zoom((scroll * 0.003).exp(), mouse, r.rect)
        }
        let raw = map.world(mouse);
        let at = self.snapped(raw, map, shift, alt);
        self.plan.opening = if r.hovered() && matches!(self.tool, Tool::Door | Tool::Window) {
            self.opening_at(raw, map, alt).ok()
        } else {
            None
        };
        if r.hovered() {
            self.plan.cursor = Some(at)
        } else {
            self.plan.cursor = None
        }
        if r.contains_pointer()
            && released
            && let Some(key) = self.drag_key.take()
        {
            self.drop_item(key, at);
            return;
        }
        if r.clicked_by(PointerButton::Secondary) {
            self.set_tool(Tool::Select);
            return;
        }
        let origin = map.world(start.unwrap_or(mouse));
        if self.plan.visitor.is_some() && self.visitor_input(r, map, mouse, origin, shift) {
            return;
        }
        if r.dragged_by(PointerButton::Middle)
            || r.dragged_by(PointerButton::Secondary)
            || space && r.dragged()
        {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
            self.plan.pan += r.drag_delta();
            return;
        }
        if self.tool == Tool::Select {
            if self.visitor_input(r, map, mouse, origin, shift) {
                return;
            }
            if let Some(PlanDrag { drag, .. }) = self.plan.drag {
                ctx.set_cursor_icon(self.plan_cursor(drag.id, drag.kind, true));
            } else if r.hovered()
                && let Some((id, kind)) = self.handle(raw, map)
            {
                ctx.set_cursor_icon(self.plan_cursor(id, kind, false));
            }
        }
        if r.clicked() {
            self.place_tool(at, raw, map, shift, alt)
        }
        if r.drag_started_by(PointerButton::Primary) {
            if self.tool == Tool::Select {
                let hit = self.hit(origin, map);
                let (id, kind) = hit.unwrap_or((0, DragKind::Pan));
                let kind = if self.floor().room(id).is_some_and(|room| {
                    !room.boundary.is_empty()
                        && (!self.selection.contains(&id)
                            || room
                                .boundary
                                .iter()
                                .any(|wall| !self.selection.contains(wall)))
                }) {
                    DragKind::Pan
                } else {
                    kind
                };
                if kind != DragKind::Pan && !self.selection.contains(&id) {
                    self.select(Some(id), shift)
                }
                self.plan.drag = Some(PlanDrag {
                    drag: Drag {
                        start: origin,
                        id,
                        kind,
                    },
                    map,
                });
            } else if matches!(
                self.tool,
                Tool::Room | Tool::Wall | Tool::Dimension | Tool::Calibrate
            ) && self.anchor.is_none()
            {
                self.anchor = Some(self.snapped(origin, map, shift, alt))
            }
        }
        if (r.dragged() && r.drag_delta() != Vec2::ZERO
            || r.drag_stopped_by(PointerButton::Primary))
            && let Some(PlanDrag { drag, .. }) = self.plan.drag
        {
            if drag.kind == DragKind::Pan {
                self.plan.pan += r.drag_delta()
            } else {
                self.drag_preview(drag, raw, shift, alt)
            }
        }
        if r.drag_stopped_by(PointerButton::Primary) {
            if self.plan.drag.is_some() {
                self.finish_drag()
            } else if self.anchor.is_some() {
                self.place_tool(at, raw, map, shift, alt)
            }
        }
    }
    pub(super) fn plan_panel(&mut self, ui: &mut Ui, area_rect: Rect) {
        let mut panel = area(ui, "plan panel", area_rect);
        let header = Rect::from_min_size(area_rect.min, vec2(area_rect.width(), 44.));
        // The UI camera already clears to white. Leave the drawing sheet
        // uncovered to avoid another blended pass over the entire plan.
        panel.painter().line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0_f32, DIVIDER),
        );
        let r = Rect::from_min_max(header.left_bottom() + vec2(0., 1.), area_rect.max);
        self.picture_area(r);
        let mut top = area(&mut panel, "plan title", header.shrink2(vec2(10., 6.)));
        top.horizontal(|ui| {
            if header.width() > 385. {
                ui.label(title("Floor plan"));
                ui.separator();
            }
            if self.previewing() {
                ui.add(egui::Label::new(locale::display_name(&self.floor().name)).truncate());
            } else {
                let mut level = self.level;
                egui::ComboBox::from_id_salt("level")
                    .width(124.)
                    .selected_text(locale::display_name(&self.floor().name))
                    .show_ui(ui, |ui| {
                        for (idx, l) in self.project().levels.iter().enumerate() {
                            ui.selectable_value(&mut level, idx, locale::display_name(&l.name));
                        }
                    });
                if level != self.level {
                    self.choose_level(level)
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                if control(ui, "Fit", "", false, false)
                    .on_hover_text(tr("Fit plan"))
                    .clicked()
                {
                    self.plan = PlanState::default()
                }
                if header.width() > 305. {
                    if control(ui, "Add", "", false, false)
                        .on_hover_text(tr("Zoom in"))
                        .clicked()
                    {
                        self.plan.zoom(1.25, r.center(), r)
                    }
                    ui.label(sub(format!("{:.0}%", self.plan.zoom * 100.)));
                    if control(ui, "Minus", "", false, false)
                        .on_hover_text(tr("Zoom out"))
                        .clicked()
                    {
                        self.plan.zoom(0.8, r.center(), r)
                    }
                }
            });
        });
        if self.plan.fit.is_none() {
            let mut bounds = self.display_floor().bounds();
            if let Some(b) = &self.floor().blueprint
                && let Some(a) = self.project().assets.get(&b.asset)
                && let Ok(img) = exchange::decode_image(&a.bytes)
            {
                let image = (
                    b.origin,
                    b.origin + pt(b.width, b.width * img.height() as f64 / img.width() as f64),
                );
                if self.display_floor().walls.is_empty() {
                    bounds = image
                } else {
                    bounds = (bounds.0.min(image.0), bounds.1.max(image.1))
                }
            }
            self.plan.fit = Some(bounds)
        }
        // A wider sheet changes the fitted scale even at the same zoom.
        // Follow a walk or a layout change without undoing a deliberate pan.
        let visitor = (self.view != View::Orbit && self.tool == Tool::Select && !self.previewing())
            .then_some((self.walker, r.size()));
        if visitor.is_some()
            && visitor != self.plan.tracked_visitor
            && self.plan.visitor.is_none()
            && self.plan.drag.is_none()
        {
            self.plan.reveal.get_or_insert(self.walker);
        }
        self.plan.tracked_visitor = visitor;
        if let Some(position) = self.plan.reveal.take() {
            let at = self.plan.map(r).to_px(position);
            let margin = if self.view == View::Orbit {
                32.
            } else {
                visitor::MARGIN
            };
            if !r.shrink(margin).contains(at) {
                self.plan.pan += r.center() - at;
            }
        }
        let map = self.plan.map(r);
        let response = panel.allocate_rect(r, Sense::click_and_drag());
        if self.previewing() {
            if response.dragged() {
                self.plan.pan += response.drag_delta();
            }
            if response.hovered()
                && let Some(mouse) = response.hover_pos()
            {
                let scroll = response.ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0. {
                    self.plan.zoom((scroll * 0.003).exp(), mouse, r);
                }
            }
        } else if !self.modal() {
            self.input_plan(&response, map)
        }
        if response.hovered() && self.tool != Tool::Select {
            panel.ctx().set_cursor_icon(egui::CursorIcon::Crosshair)
        }
        self.draw_plan(&panel.painter_at(r), r, map);
        self.describe_plan(&mut panel, &response, map);
    }
    fn ray_at(&self, pose: CameraPose, pos: Pos2) -> bevy::math::Vec3 {
        let view = self.model_drag.map_or(self.viewport, |grab| grab.viewport);
        let ndc = (pos - view.center()) / view.size() * 2.;
        pose.ray(glam_size(ndc.x, -ndc.y), view.aspect_ratio())
    }
    fn hit_model(&self, pose: CameraPose, ray: bevy::math::Vec3) -> Option<(Id, f32)> {
        let cut = self.view == View::Orbit && self.cutaway;
        let normal = (pose.eye - pose.target).normalize_or_zero();
        self.scene
            .parts
            .iter()
            .filter(|part| part.visible(normal, cut) || self.inspecting_roof(part.id))
            .filter_map(|part| part.intersect(pose.eye, ray).map(|d| (part.id, d)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    fn drag_model(&mut self, response: &egui::Response) -> bool {
        let ctx = &response.ctx;
        if self.view != View::Orbit || self.tool != Tool::Select {
            return false;
        }
        let (origin, pos, shift, alt) = ctx.input(|i| {
            (
                i.pointer.press_origin(),
                i.pointer.interact_pos(),
                i.modifiers.shift,
                i.modifiers.alt,
            )
        });
        if response.drag_started_by(PointerButton::Primary)
            && !shift
            && let Some(origin) = origin
        {
            let pose = self.pose();
            let ray = self.ray_at(pose, origin);
            if let Some((id, distance)) = self.hit_model(pose, ray)
                && self.selection.contains(&id)
                && (self.floor().item(id).is_some()
                    || self.floor().wall(id).is_some()
                    || self.floor().opening(id).is_some()
                    || self
                        .floor()
                        .room(id)
                        .is_some_and(|r| r.boundary.iter().all(|w| self.selection.contains(w))))
                && self.floor().editable(id).is_ok()
            {
                let hit = pose.eye + ray * distance;
                let drag = Drag {
                    start: scene::on_plan(hit),
                    id,
                    kind: DragKind::Body,
                };
                self.model_drag = Some(ModelDrag {
                    viewport: self.viewport,
                    drag,
                    pose,
                    height: hit.y,
                });
            }
        }
        let Some(grab) = self.model_drag else {
            return false;
        };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        if let Some(pos) = pos {
            let ray = self.ray_at(grab.pose, pos);
            if ray.y.abs() > 0.015 {
                let d = (grab.height - grab.pose.eye.y) / ray.y;
                if d > 0. {
                    self.drag_preview(
                        grab.drag,
                        scene::on_plan(grab.pose.eye + ray * d),
                        shift,
                        alt,
                    )
                }
            }
        }
        if response.drag_stopped_by(PointerButton::Primary)
            || ctx.input(|i| !i.pointer.primary_down())
        {
            self.finish_drag()
        }
        true
    }
    pub(super) fn model_panel(&mut self, ui: &mut Ui, rect: Rect, dt: f32) {
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), 44.));
        let mut panel = area(ui, "model panel", rect);
        let inset = if header.width() < 362. { 6. } else { 10. };
        let mut top = area(&mut panel, "model title", header.shrink2(vec2(inset, 6.)));
        let review = self.previewing();
        top.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            if header.width() > 436. || review {
                ui.label(title(if review { "3D preview" } else { "3D view" }));
                ui.add_space(8.);
            }
            for (mode, label, hint) in [
                (View::Orbit, "Orbit", "Drag to orbit. Scroll to zoom."),
                (View::Walk, "Walk", "First person. Move with WASD."),
                (View::Follow, "Follow", "Third person. Move with WASD."),
            ] {
                if !review
                    && control(ui, "", label, self.view == mode, false)
                        .on_hover_text(tr(hint))
                        .clicked()
                {
                    self.framing = None;
                    let from_orbit = self.view == View::Orbit;
                    if mode == View::Orbit {
                        self.return_to_orbit();
                    } else {
                        self.view = mode;
                        let flights = self.display_project().stairways();
                        if !self
                            .visitor()
                            .can_walk(self.display_floor(), self.walker, 160.)
                            || (from_orbit
                                && flights
                                    .iter()
                                    .any(|s| s.connects(self.level) && s.contains(self.walker)))
                        {
                            (self.walker, self.heading) = Stairway::entrance_in(
                                self.display_floor(),
                                self.level,
                                &flights,
                                self.visitor(),
                            )
                        }
                        self.set_tool(Tool::Select);
                        self.plan.reveal = Some(self.walker);
                        self.refresh()
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if header.width() > 260.
                    && control(ui, "Fit", "", false, false)
                        .on_hover_text(tr("Reset camera"))
                        .clicked()
                {
                    self.reset_camera()
                }
                if !review
                    && header.width() > 302.
                    && (self.view == View::Orbit
                        || ui.available_width() >= 60. + ui.spacing().item_spacing.x)
                    && control(ui, "Sun", "", self.tools.light, false)
                        .on_hover_text(tr("Daylight and shadows"))
                        .clicked()
                {
                    self.tools.light = !self.tools.light
                }
                if header.width() > 362. && self.view == View::Orbit {
                    ui.checkbox(&mut self.cutaway, tr("Cutaway"));
                } else if !review && self.view != View::Orbit && ui.available_width() >= 30. {
                    self.visitor_menu(ui);
                }
            });
        });
        self.viewport = Rect::from_min_max(header.left_bottom(), rect.max);
        let response = panel.allocate_rect(self.viewport, Sense::click_and_drag());
        self.describe_model(&response);
        let ctx = ui.ctx();
        let mut motion = Point::ZERO;
        if review || !self.modal() {
            if response.hovered() {
                let delta = ctx.input(|i| i.smooth_scroll_delta.y);
                if self.view == View::Orbit {
                    self.distance = (self.distance * (delta * 0.0025).exp()).clamp(0.18, 12.)
                }
            }
            if (review || !self.drag_model(&response)) && response.dragged() {
                let d = response.drag_delta();
                if self.view == View::Orbit {
                    if response.dragged_by(PointerButton::Middle)
                        || response.dragged_by(PointerButton::Secondary)
                        || ctx.input(|i| i.modifiers.shift)
                    {
                        self.shift -= rotate(pt(d.x as f64, d.y as f64), -(self.yaw as f64))
                            * self.pose().eye.distance(self.pose().target) as f64
                            * 620.
                            / rect.height() as f64;
                    } else {
                        self.yaw -= d.x * 0.008;
                        self.pitch = (self.pitch + d.y * 0.008).clamp(0.048, 1.545)
                    }
                } else {
                    self.heading += d.x * 0.006;
                    self.look = (self.look - d.y * 0.005).clamp(-1.3, 1.3)
                }
            }
            if !review
                && self.view != View::Orbit
                && self.plan.visitor.is_none()
                && !ctx.wants_keyboard_input()
                && !ctx.input(|i| i.modifiers.command)
            {
                ctx.input(|i| {
                    let pressed = |k| i.key_down(k) as i32;
                    let side = pressed(Key::D) - pressed(Key::A).max(pressed(Key::Q));
                    let forward = pressed(Key::W)
                        .max(pressed(Key::Z))
                        .max(pressed(Key::ArrowUp))
                        - pressed(Key::S).max(pressed(Key::ArrowDown));
                    self.heading +=
                        (pressed(Key::ArrowRight) - pressed(Key::ArrowLeft)) as f32 * dt * 1.9;
                    let dir = rotate(
                        pt(side as f64, -forward as f64).normalize_or_zero(),
                        self.heading as f64,
                    );
                    motion = dir * dt as f64 * if i.modifiers.shift { 3700. } else { 1850. };
                });
                let next = if self.show_building() {
                    let (level, next, feet) = self.display_project().walk_at_height(
                        &self.stairs,
                        (self.level, self.walker, Some(self.feet)),
                        motion,
                        self.visitor(),
                    );
                    self.feet = feet;
                    if self.level != level {
                        self.selection.clear();
                        self.level = level;
                        self.plan = PlanState::default();
                        self.message(self.floor().name.clone())
                    }
                    next
                } else {
                    self.visitor()
                        .walk(self.display_floor(), self.walker, motion)
                };
                let distance = next.distance(self.walker) as f32;
                self.walker = next;
                self.stride = (self.stride + distance * std::f32::consts::TAU / 1320.)
                    .rem_euclid(std::f32::consts::TAU);
                self.stride_weight = (self.stride_weight
                    + if distance > 0.01 { dt * 9. } else { -dt * 8. })
                .clamp(0., 1.);
                if self.stride_weight > 0.
                    || motion != Point::ZERO
                    || ctx.input(|i| i.key_down(Key::ArrowLeft) || i.key_down(Key::ArrowRight))
                {
                    ctx.request_repaint()
                }
            }
            if !review
                && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                && (response.clicked()
                    || response.contains_pointer()
                        && self.drag_key.is_some()
                        && ctx.input(|i| i.pointer.any_released()))
            {
                let pose = self.pose();
                let ray = self.ray_at(pose, pos);
                let wall_target = || {
                    self.hit_model(pose, ray).and_then(|(id, distance)| {
                        let wall = self
                            .floor()
                            .wall(id)
                            .or_else(|| self.floor().opening(id).map(|p| p.0))?;
                        let (offset, _) = wall.project(scene::on_plan(pose.eye + ray * distance));
                        Some(wall.point(offset))
                    })
                };
                let fitting = self
                    .drag_key
                    .as_deref()
                    .or(match &self.tool {
                        Tool::Place(key) => Some(key.as_str()),
                        _ => None,
                    })
                    .is_some_and(|key| self.project().fitting(key).is_some());
                if (matches!(self.tool, Tool::Door | Tool::Window) || fitting)
                    && let Some(at) = wall_target()
                {
                    if let Some(key) = self.drag_key.take() {
                        self.drop_item(key, at);
                    } else {
                        self.place_tool(
                            at,
                            at,
                            self.plan.map(self.viewport),
                            false,
                            ctx.input(|i| i.modifiers.alt),
                        );
                    }
                } else if matches!(self.tool, Tool::Door | Tool::Window) {
                    self.fail("Place the opening on a wall");
                } else if let Some(key) = self.drag_key.take().or_else(|| {
                    if let Tool::Place(key) = &self.tool {
                        Some(key.clone())
                    } else {
                        None
                    }
                }) {
                    let floor = if self.show_building() {
                        self.floor().elevation as f32 * 0.001
                    } else {
                        0.
                    };
                    if ray.y < -0.01 && pose.eye.y > floor {
                        let ground =
                            scene::on_plan(pose.eye - ray * ((pose.eye.y - floor) / ray.y));
                        let mut point = ground;
                        if let Some(mut item) = make(&key, 0, ground)
                            && item.tabletop()
                            && let Some((id, _)) = self.hit_model(pose, ray)
                            && let Some(surface) =
                                self.floor().item(id).filter(|i| i.has_work_surface())
                        {
                            let elevation =
                                floor + (surface.height + surface.elevation) as f32 * 0.001;
                            let location =
                                scene::on_plan(pose.eye + ray * ((elevation - pose.eye.y) / ray.y));
                            item.pos = location;
                            point = if surface.supports(&item) {
                                location
                            } else {
                                surface.pos
                            };
                        }
                        self.drop_item(key, point)
                    }
                } else {
                    let id = self.hit_model(pose, ray).map(|hit| hit.0);
                    if let Some(id) = id
                        && self.view == View::Orbit
                        && self.all_levels
                        && let Some(idx) = self
                            .project()
                            .levels
                            .iter()
                            .position(|l| l.layer(id).is_some())
                        && idx != self.level
                    {
                        self.plan = PlanState::default();
                        self.selection.clear();
                        self.level = idx
                    }
                    self.select(id, ctx.input(|i| i.modifiers.shift))
                }
            }
        }
        let p = panel.painter_at(self.viewport);
        self.paint_model(&p);
        let hint = if review && self.view != View::Orbit {
            "Drag to look around"
        } else if self.view != View::Orbit {
            "WASD to move   ·   Drag to look"
        } else if !review && matches!(self.tool, Tool::Door | Tool::Window) {
            "Place the opening on a wall"
        } else if !review
            && self.selection.first().is_some_and(|id| {
                self.floor().wall(*id).is_some() || self.floor().opening(*id).is_some()
            })
        {
            if self
                .selection
                .first()
                .is_some_and(|id| self.floor().wall(*id).is_some())
            {
                "Drag across wall   ·   Alt for free movement"
            } else {
                "Drag the selection to move it"
            }
        } else if !review
            && self
                .selection
                .first()
                .is_some_and(|id| self.floor().item(*id).is_some())
        {
            "Drag selected furniture to move"
        } else {
            "Drag to orbit   ·   Scroll to zoom"
        };
        let origin = self.viewport.center_bottom() - vec2(0., 23.);
        let text = p.layout_no_wrap(tr(hint).into(), FontId::proportional(13.), MUTED);
        let w = (text.size().x + 28.).max(222.);
        if self.viewport.width() > w + 14. {
            p.rect_filled(
                Rect::from_center_size(origin, vec2(w, 28.)),
                6,
                Color::from_white_alpha(218),
            );
            p.galley(origin - text.size() * 0.5, text, MUTED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_use_rotated_resize_cursors_and_grab_while_turning() {
        for (degrees, expected) in [
            (0., CursorIcon::ResizeNwSe),
            (45., CursorIcon::ResizeVertical),
            (90., CursorIcon::ResizeNeSw),
            (-45., CursorIcon::ResizeHorizontal),
            (179., CursorIcon::ResizeNwSe),
        ] {
            assert_eq!(resize_cursor(degrees), expected);
        }
        let mut editor = Editor::from_project(Project::example(), None);
        let item = editor
            .floor()
            .items
            .iter()
            .find(|i| !i.locked)
            .unwrap()
            .clone();
        editor.select(Some(item.id), false);
        let map = Map {
            screen: Pos2::ZERO,
            focus: item.pos,
            k: 0.1,
        };
        let turn = item.pos + rotate(pt(0., -item.depth * 0.5 - 250.), item.angle.to_radians());
        assert_eq!(editor.hit(turn, map), Some((item.id, DragKind::Rotate)));
        assert_eq!(
            editor.hit(item.points()[2], map),
            Some((item.id, DragKind::Resize))
        );
        assert_eq!(
            editor.plan_cursor(item.id, DragKind::Rotate, false),
            CursorIcon::Grab
        );
        assert_eq!(
            editor.plan_cursor(item.id, DragKind::Rotate, true),
            CursorIcon::Grabbing
        );
    }
    #[test]
    fn drag_distance_is_independent_of_inspector_reflow() {
        let mut plan = PlanState::default();
        let mut panel = Rect::from_min_max(pos2(261., 146.), pos2(842., 864.));
        let map = plan.map(panel);
        let cursor = pos2(581., 441.);
        let start = map.world(cursor);
        plan.drag = Some(PlanDrag {
            drag: Drag {
                start,
                id: 3,
                kind: DragKind::Body,
            },
            map,
        });
        panel.min.x = 235.;
        let motion = vec2(16., 0.);
        let active = plan.map(panel);
        assert_eq!(active.world(cursor), start);
        assert_eq!(active.world(cursor + motion), map.world(cursor + motion));
        plan.drag = None;
        assert_ne!(plan.map(panel).world(cursor), start);
    }
}
