//! Plan navigation is a camera operation. It never creates an edit draft.
use super::*;

const REACH: f32 = 39.;
const HIT: f32 = 11.;
pub(super) const MARGIN: f32 = REACH + HIT;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Handle {
    Move,
    Turn,
}

#[derive(Clone, Copy)]
pub(super) struct Grab {
    handle: Handle,
    origin: Point,
    position: Point,
    heading: f32,
    feet: f64,
    blocked: Option<Pos2>,
}

fn turn_angle(delta: Vec2, snap: bool) -> f32 {
    let angle = delta.x.atan2(-delta.y);
    if snap {
        let step = std::f32::consts::FRAC_PI_4;
        (angle / step).round() * step
    } else {
        angle
    }
}

impl Editor {
    pub(super) fn visitor_points(&self, map: Map) -> (Pos2, Pos2) {
        let center = map.to_px(self.walker);
        (
            center,
            center + vec2(self.heading.sin(), -self.heading.cos()) * REACH,
        )
    }

    fn visitor_hit(&self, map: Map, at: Pos2) -> Option<Handle> {
        let (center, knob) = self.visitor_points(map);
        if center.distance(at) <= HIT {
            Some(Handle::Move)
        } else if knob.distance(at) <= HIT {
            Some(Handle::Turn)
        } else {
            None
        }
    }

    pub(super) fn draw_visitor(&self, p: &Painter, map: Map) {
        let (center, knob) = self.visitor_points(map);
        let dir = (knob - center).normalized();
        let stem = [center, knob];
        p.line_segment(stem, Stroke::new(4.5_f32, WHITE));
        p.line_segment(stem, Stroke::new(2.0_f32, BLUE));
        // A heading arrow between the solid position dot and hollow turn grip.
        let tip = center + dir * 26.;
        let tail = tip - dir * 9.;
        p.add(Shape::convex_polygon(
            vec![tip, tail + dir.rot90() * 6., tail - dir.rot90() * 6.],
            BLUE,
            Stroke::new(1.0_f32, WHITE),
        ));
        p.circle(center, 8., BLUE, Stroke::new(2.0_f32, WHITE));
        p.circle_filled(center, 2.5, WHITE);
        if self.tool == Tool::Select && !self.previewing() {
            p.circle(knob, 6., WHITE, Stroke::new(2.0_f32, BLUE));
        }
        if let Some(at) = self.plan.visitor.and_then(|g| g.blocked) {
            p.circle(at, 8., WHITE, Stroke::new(2.0_f32, RED));
            p.line_segment(
                [at - vec2(5., -5.), at + vec2(5., -5.)],
                Stroke::new(2.0_f32, RED),
            );
        }
    }

    pub(in crate::editor) fn cancel_visitor_drag(&mut self) -> bool {
        if let Some(grab) = self.plan.visitor.take() {
            self.walker = grab.position;
            self.heading = grab.heading;
            self.feet = grab.feet;
            true
        } else {
            false
        }
    }

    fn position_visitor(&mut self, position: Point) -> bool {
        let Some(feet) = self.display_project().visitor_landing(
            &self.stairs,
            self.level,
            position,
            self.visitor(),
        ) else {
            return false;
        };
        self.walker = position;
        self.feet = if self.show_building() { feet } else { 0. };
        self.stride_weight = 0.;
        true
    }

    pub(super) fn visitor_input(
        &mut self,
        r: &egui::Response,
        map: Map,
        mouse: Pos2,
        origin: Point,
        shift: bool,
    ) -> bool {
        if self.view == View::Orbit || self.plan.drag.is_some() {
            return false;
        }
        if r.drag_started_by(PointerButton::Primary)
            && let Some(handle) = self.visitor_hit(map, map.to_px(origin))
        {
            self.plan.visitor = Some(Grab {
                handle,
                origin,
                position: self.walker,
                heading: self.heading,
                feet: self.feet,
                blocked: None,
            });
        }
        if let Some(mut grab) = self.plan.visitor {
            let at = map.world(mouse);
            let cursor = match grab.handle {
                Handle::Turn => {
                    let delta = mouse - map.to_px(self.walker);
                    if delta.length() > 4. {
                        self.heading = turn_angle(delta, shift);
                    }
                    CursorIcon::Grabbing
                }
                Handle::Move => {
                    let next = grab.position + (at - grab.origin);
                    grab.blocked = None;
                    let target = map.to_px(next);
                    if !r.rect.contains(target) || !self.position_visitor(next) {
                        grab.blocked = Some(target);
                        CursorIcon::NotAllowed
                    } else {
                        CursorIcon::Move
                    }
                }
            };
            r.ctx.set_cursor_icon(cursor);
            self.plan.visitor = r.dragged_by(PointerButton::Primary).then_some(grab);
            if self.plan.visitor.is_none() {
                // Leave both grips reachable even at the edge of a zoomed plan.
                self.plan.reveal = Some(self.walker);
                if grab.blocked.is_some() {
                    self.message("Choose a clear spot for the visitor.");
                }
            }
            return true;
        }
        if r.hovered()
            && !r.dragged()
            && let Some(handle) = self.visitor_hit(map, mouse)
        {
            let (cursor, hint) = match handle {
                Handle::Move => (CursorIcon::Move, "Drag to move the visitor"),
                Handle::Turn => (
                    CursorIcon::Grab,
                    "Drag to turn the visitor. Shift snaps to 45°.",
                ),
            };
            r.ctx.set_cursor_icon(cursor);
            r.clone().on_hover_text(tr(hint));
            // Don't select an object behind the handle on a click.
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_follow_the_camera_and_turn_clockwise_from_north() {
        let mut editor = Editor::from_project(Project::blank(), None);
        let map = Map {
            screen: pos2(235., 231.),
            focus: editor.walker,
            k: 0.25,
        };
        for (dir, heading) in [
            (vec2(0., -1.), 0.),
            (vec2(1., 0.), 90.),
            (vec2(0., 1.), 180.),
            (vec2(-1., 0.), -90.),
        ] {
            editor.heading = turn_angle(dir, false);
            assert!((editor.heading.to_degrees() - heading).abs() < 0.001);
            assert_eq!(editor.visitor_hit(map, map.screen), Some(Handle::Move));
            assert_eq!(
                editor.visitor_hit(map, map.screen + dir * REACH),
                Some(Handle::Turn)
            );
        }
        assert_eq!(turn_angle(vec2(1., -6.), true), 0.);
        assert_ne!(turn_angle(vec2(1., -6.), false), 0.);
    }

    #[test]
    fn moving_the_visitor_rejects_walls_and_cancels_without_edits() {
        let mut editor = Editor::from_project(Project::prototype(), None);
        let initial = editor.walker;
        let old_heading = editor.heading;
        editor.plan.visitor = Some(Grab {
            handle: Handle::Move,
            origin: initial,
            position: initial,
            heading: old_heading,
            feet: 0.,
            blocked: None,
        });
        let clear = pt(1200., 1700.);
        assert!(editor.position_visitor(clear));
        let wall = editor.floor().walls[0].a;
        assert!(!editor.position_visitor(wall));
        assert_eq!(editor.walker, clear);
        editor.heading += 1.;
        assert!(editor.cancel_visitor_drag());
        assert_eq!(editor.walker, initial);
        assert_eq!(editor.heading, old_heading);
        assert!(!editor.history.dirty());
    }
}
