//! Directional rectangle selection in the plan. Track a tentative selection
//! until release so cancelling never mutates the home or the prior selection.
use super::*;
use locale::RectangleKey;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Replace,
    Add,
    Subtract,
}

impl Mode {
    // When the toolbar starts the gesture, Shift adds and Ctrl removes.
    // With a held trigger, use the other two keys to modify the selection.
    fn for_drag(trigger: Option<RectangleKey>, mods: egui::Modifiers) -> Self {
        use RectangleKey::*;
        let (add, remove) = match trigger {
            Some(Ctrl) => (Shift, Alt),
            Some(Shift) => (Ctrl, Alt),
            Some(Alt) | None => (Shift, Ctrl),
        };
        if remove.held(mods) {
            Self::Subtract
        } else if add.held(mods) {
            Self::Add
        } else {
            Self::Replace
        }
    }
}

pub(in crate::editor) struct Marquee {
    pub map: Map,
    start: Pos2,
    end: Pos2,
    mode: Mode,
    pub proposed: Vec<Id>,
}

impl Marquee {
    pub fn new(
        map: Map,
        start: Pos2,
        modifiers: egui::Modifiers,
        trigger: Option<RectangleKey>,
    ) -> Self {
        Self {
            map,
            start,
            end: start,
            mode: Mode::for_drag(trigger, modifiers),
            proposed: Vec::new(),
        }
    }

    fn crossing(&self) -> bool {
        self.end.x < self.start.x
    }

    fn window(&self) -> (Point, Point) {
        let r = Rect::from_two_pos(self.start, self.end);
        (self.map.world(r.min), self.map.world(r.max))
    }

    pub fn update(&mut self, editor: &Editor, end: Pos2) {
        self.end = end;
        let (min, max) = self.window();
        let region = RegionTest {
            min,
            max,
            crossing: self.crossing(),
            scale: f64::from(self.map.k),
        };
        let hits = region.hits(editor.display_floor(), &editor.plan.label_boxes);
        self.proposed.clear();
        if self.mode != Mode::Replace {
            self.proposed.extend(
                editor
                    .selection
                    .iter()
                    .copied()
                    .filter(|id| self.mode == Mode::Add || !hits.contains(id)),
            );
        }
        if self.mode != Mode::Subtract {
            let extend = self.mode == Mode::Add;
            let previous = selection_filter(&editor.selection);
            self.proposed.extend(
                editor
                    .display_floor()
                    .visible_ids()
                    .filter(|&id| hits.contains(&id) && (!extend || !previous(id))),
            );
        }
    }

    pub fn draw(&self, p: &Painter, sheet: Rect) {
        let r = Rect::from_two_pos(self.start, self.end);
        let color = if self.crossing() {
            Color::from_rgb(15, 119, 93)
        } else {
            BLUE
        };
        p.rect_filled(r, 0, color.gamma_multiply(0.13));
        if self.crossing() {
            let path = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            p.extend(Shape::dashed_line(
                &path,
                Stroke::new(1.7_f32, color),
                6.,
                4.,
            ));
        } else {
            outline(p, r, 0, Stroke::new(1.7_f32, color));
        }
        let text = locale::with_value("{value} selected", self.proposed.len());
        let g = p.layout_no_wrap(text, bold(13.), WHITE);
        let size = g.size() + vec2(14., 7.);
        let at = self.end + vec2(12., 13.);
        let label =
            Rect::from_min_size(at.min(sheet.max - size - vec2(5., 5.)).max(sheet.min), size);
        p.rect_filled(label, 4, color);
        p.galley(label.center() - g.size() * 0.5, g, WHITE);
    }
}

struct RegionTest {
    min: Point,
    max: Point,
    crossing: bool,
    scale: f64,
}

impl RegionTest {
    fn contains(&self, at: Point) -> bool {
        at.cmpge(self.min).all() && at.cmple(self.max).all()
    }

    // Test the horizontal and vertical axes, then the segment normal.
    // Bounding boxes alone pick empty corners of diagonal or rotated objects.
    fn segment(&self, a: Point, b: Point) -> bool {
        if !self.crossing {
            return self.contains(a) && self.contains(b);
        }
        if a.max(b).cmplt(self.min).any() || a.min(b).cmpgt(self.max).any() {
            return false;
        }
        let normal = (b - a).perp();
        let centre = (self.min + self.max) * 0.5;
        (centre - a).dot(normal).abs() <= (self.max - self.min).dot(normal.abs()) * 0.5
    }

    fn polygon(&self, points: &[Point], solid: bool) -> bool {
        if !self.crossing {
            return points.iter().all(|&v| self.contains(v));
        }
        edges(points).any(|(a, b)| self.segment(a, b))
            || solid && inside((self.min + self.max) * 0.5, points)
    }

    fn stroke(&self, a: Point, b: Point, radius: f64, extend: bool) -> bool {
        let axis = (b - a).normalize_or_zero() * radius;
        let n = axis.perp();
        let (a, b) = if extend { (a - axis, b + axis) } else { (a, b) };
        self.polygon(&[a + n, b + n, b - n, a - n], true)
    }

    fn wall(&self, w: &Wall) -> bool {
        let half = (w.thickness * 0.5).max(1.6 / self.scale);
        let mut spans = w.spans().map(|(a, b)| self.stroke(a, b, half, true));
        if self.crossing {
            spans.any(|v| v)
        } else {
            spans.all(|v| v)
        }
    }

    fn opening(&self, w: &Wall, o: &Opening) -> bool {
        let (a, b) = o.range();
        let frame = self.stroke(
            w.point(a),
            w.point(b),
            (w.thickness * 0.5 + 1.2 / self.scale).max(2.5 / self.scale),
            false,
        );
        if frame == self.crossing {
            return frame;
        }
        for leaf in o.plan_leaves(w) {
            let [a, b] = leaf.panel();
            if self.segment(a, b) == self.crossing
                || leaf
                    .trace()
                    .windows(2)
                    .any(|s| self.segment(s[0], s[1]) == self.crossing)
            {
                return self.crossing;
            }
        }
        frame
    }

    fn hits(&self, l: &Level, labels: &HashMap<Id, Rect>) -> HashSet<Id> {
        let mut hits = HashSet::new();
        if !l.layers[0].hidden {
            for w in l.walls.iter().filter(|w| !w.hidden) {
                if self.wall(w) {
                    hits.insert(w.id);
                }
                for o in w.openings.iter().filter(|o| !o.hidden) {
                    if self.opening(w, o) {
                        hits.insert(o.id);
                    }
                }
            }
            // A small box wholly inside a room selects its contents. Only
            // the room outline participates in crossing selection.
            for room in &l.rooms {
                if !room.hidden && self.polygon(&room.points, false) {
                    hits.insert(room.id);
                }
            }
        }
        if !l.layers[1].hidden {
            let mut groups = HashSet::new();
            for item in &l.items {
                if item.service_device() && (l.services_hidden || l.layers[2].hidden) {
                    continue;
                }
                if !item.hidden && self.polygon(&item.points(), item.kind != "roof") {
                    hits.insert(item.id);
                    groups.extend(item.group);
                }
            }
            if !groups.is_empty() {
                hits.extend(
                    l.items
                        .iter()
                        .filter(|i| !i.hidden && i.group.is_some_and(|g| groups.contains(&g)))
                        .map(|i| i.id),
                );
            }
        }
        if !l.layers[2].hidden {
            for note in l.notes.iter().filter(|n| !n.hidden) {
                if l.services_hidden && note.technical() {
                    continue;
                }
                let hit = if note.connection.is_some() {
                    !l.services_hidden && note.path(l).windows(2).any(|s| self.segment(s[0], s[1]))
                } else if let Some(end) = note.end {
                    self.segment(note.pos, end)
                } else if let Some(r) = labels.get(&note.id) {
                    let points = [
                        r.left_top(),
                        r.right_top(),
                        r.right_bottom(),
                        r.left_bottom(),
                    ]
                    .map(|p| {
                        note.pos
                            + rotate(
                                pt(p.x as f64, p.y as f64) / self.scale,
                                note.style.angle.to_radians(),
                            )
                    });
                    self.polygon(&points, true)
                } else {
                    self.contains(note.pos)
                };
                if hit {
                    hits.insert(note.id);
                }
            }
        }
        hits
    }
}

impl Editor {
    pub(super) fn start_rectangle(&mut self) {
        if self.tool == Tool::Rectangle {
            self.set_tool(Tool::Select);
        } else {
            self.set_tool(Tool::Rectangle);
        }
    }

    pub(super) fn drag_rectangle(&mut self, response: &egui::Response, mouse: Pos2) {
        let Some(mut selection) = self.plan.marquee.take() else {
            return;
        };
        response.ctx.set_cursor_icon(CursorIcon::Crosshair);
        selection.update(self, response.rect.clamp(mouse));
        if response.drag_stopped_by(PointerButton::Primary) {
            self.set_tool(Tool::Select);
            self.replace_selection(selection.proposed);
        } else if response.dragged_by(PointerButton::Primary) {
            self.plan.marquee = Some(selection);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn selection(e: &Editor, start: Point, end: Point, mods: egui::Modifiers) -> Vec<Id> {
        let map = Map {
            screen: pos2(572., 317.),
            focus: pt(100., 300.),
            k: 0.125,
        };
        let mut m = Marquee::new(map, map.to_px(start), mods, None);
        m.update(e, map.to_px(end));
        m.proposed
    }

    #[test]
    fn the_drag_modifier_alone_replaces_even_if_it_is_shift_or_ctrl() {
        use egui::Modifiers as M;
        for (key, trigger, add, remove) in [
            (RectangleKey::Ctrl, M::CTRL, M::SHIFT, M::ALT),
            (RectangleKey::Shift, M::SHIFT, M::CTRL, M::ALT),
            (RectangleKey::Alt, M::ALT, M::SHIFT, M::CTRL),
        ] {
            assert!(key.held(trigger));
            assert!(!key.held(add | remove));
            assert_eq!(Mode::for_drag(Some(key), trigger), Mode::Replace);
            assert_eq!(Mode::for_drag(Some(key), trigger | add), Mode::Add);
            assert_eq!(Mode::for_drag(Some(key), trigger | remove), Mode::Subtract);
        }
    }

    #[test]
    fn containment_crossing_groups_locks_and_visibility_use_the_visible_plan() {
        let mut p = Project::prototype();
        let a = p.add_item(0, "chair", pt(1000., 1500.)).unwrap();
        let b = p.add_item(0, "lamp", pt(2850., 2000.)).unwrap();
        let c = p.add_item(0, "plant", pt(2800., 850.)).unwrap();
        p.add_item(0, "stool", pt(900., 1500.)).unwrap();
        p.group(0, &[a, b], true).unwrap();
        p.levels[0].items[0].locked = true;
        p.levels[0].items[3].hidden = true;
        let mut e = Editor::from_project(p, None);
        let none = egui::Modifiers::NONE;
        let from = pt(400., 850.);
        let to = pt(1700., 2100.);
        assert_eq!(selection(&e, from, to, none), [a, b]);
        assert!(selection(&e, from, pt(1200., 2100.), none).is_empty());
        assert_eq!(selection(&e, pt(1200., 2100.), from, none), [a, b]);
        e.select(Some(c), false);
        assert_eq!(selection(&e, from, to, egui::Modifiers::SHIFT), [c, a, b]);
        e.select(Some(a), true);
        assert_eq!(selection(&e, to, from, egui::Modifiers::COMMAND), [c]);
        assert_eq!(e.selection, [c, a, b]);
        assert!(!e.history.can_undo());
        assert_eq!(
            selection(&e, pt(-200., -200.), pt(8000., 3300.), none),
            e.floor().visible_ids().collect::<Vec<_>>()
        );
        e.change("Hide layer", |p| {
            p.levels[0].layers[1].hidden = true;
            Ok(())
        });
        assert!(selection(&e, to, from, none).is_empty());
    }

    #[test]
    fn crossing_uses_rotated_geometry_labels_lines_and_door_swing() {
        let mut p = Project::prototype();
        let sofa = p.add_item(0, "sofa", pt(2000., 1500.)).unwrap();
        p.levels[0].items[0].angle = 45.;
        let label = Command::Note {
            at: pt(6000., 1000.),
            text: "Door".into(),
            style: LabelStyle {
                angle: 90.,
                ..Default::default()
            },
            end: None,
        }
        .apply(&mut p, 0)
        .unwrap()
        .unwrap();
        let dimension = Command::Note {
            at: pt(4500., 2500.),
            end: Some(pt(6900., 2500.)),
            style: LabelStyle::default(),
            text: String::new(),
        }
        .apply(&mut p, 0)
        .unwrap()
        .unwrap();
        let mut e = Editor::from_project(p, None);
        e.plan
            .label_boxes
            .insert(label, Rect::from_min_max(pos2(0., -8.), pos2(100., 8.)));
        let hits = |a, b| selection(&e, a, b, egui::Modifiers::NONE);
        assert_eq!(hits(pt(2100., 1400.), pt(1900., 1600.)), [sofa]);
        assert!(hits(pt(3000., 490.), pt(2860., 590.)).is_empty());
        assert_eq!(hits(pt(6100., 1550.), pt(5930., 1710.)), [label]);
        assert!(hits(pt(6720., 950.), pt(6500., 1100.)).is_empty());
        assert_eq!(hits(pt(5000., 2450.), pt(4800., 2580.)), [dimension]);
        assert!(hits(pt(4800., 2450.), pt(5000., 2580.)).is_empty());
        let w = &e.floor().walls[6];
        let o = &w.openings[0];
        let [a, b] = o.plan_leaves(w)[0].panel();
        let midpoint = (a + b) * 0.5;
        let span = pt(50., 50.);
        assert!(hits(midpoint + span, midpoint - span).contains(&o.id));
        assert!(hits(pt(4210., 490.), pt(4050., 720.)).contains(&w.id));
    }
}
