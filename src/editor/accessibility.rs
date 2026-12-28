//! The plan has one pointer target. Publish its objects as separate native
//! controls without taking pointer hits or adding hundreds of Tab stops.
use super::*;
use egui::accesskit::{Action, Live, Role};
use std::collections::BTreeSet;

pub(super) struct Object {
    pub id: Id,
    pub hidden: bool,
    pub label: String,
    pub detail: String,
    pub keywords: String,
    bounds: (Point, Point),
}

fn dimension(mm: f64, imperial: bool) -> String {
    if imperial {
        format!("{:.2} in", mm / 25.4)
    } else {
        format!("{mm:.0} mm")
    }
}
fn position(p: Point, imperial: bool) -> String {
    format!(
        "X {}   Y {}",
        dimension(p.x, imperial),
        dimension(p.y, imperial)
    )
}

pub(super) fn objects(l: &Level, imperial: bool, all: bool) -> Vec<Object> {
    let d = |mm| dimension(mm, imperial);
    let at = |p| position(p, imperial);
    let mut list = vec![];
    let hidden_ids: BTreeSet<_> = l.hidden_ids().collect();
    let mut add = |id: Id,
                   layer: usize,
                   kind: &str,
                   name: &str,
                   detail: String,
                   locked: bool,
                   bounds: (Point, Point)| {
        let flags = l.layers[layer];
        let hidden = hidden_ids.contains(&id);
        if (flags.hidden || hidden) && !all {
            return;
        }
        let mut detail = detail;
        if flags.hidden {
            detail.push_str(&format!(" · {}", tr("Hidden layer")))
        }
        if hidden {
            detail.push_str(&format!(" · {}", tr("Hidden")))
        }
        if flags.locked || locked {
            detail.push_str(&format!(" · {}", tr("Locked")))
        }
        let label = format!("{} #{id}    {}", tr(kind), tr(name));
        list.push(Object {
            id,
            hidden,
            label,
            detail,
            keywords: format!("{kind} {name}"),
            bounds,
        });
    };
    for r in &l.rooms {
        let Some((a, b)) = bounds(r.points.iter().copied()) else {
            continue;
        };
        add(
            r.id,
            0,
            "Room",
            &r.name,
            format!(
                "{} · {} × {}",
                area_text(r.area(), imperial),
                d(b.x - a.x),
                d(b.y - a.y)
            ),
            false,
            (a, b),
        )
    }
    for i in &l.items {
        let name = l
            .rooms
            .iter()
            .find(|r| r.contains(i.pos))
            .map_or(String::new(), |r| format!("{} · ", r.name));
        let detail = format!(
            "{name}{} × {} × {} · {} · {} {} · {:.1}°",
            d(i.width),
            d(i.depth),
            d(i.height),
            at(i.pos),
            tr("Elevation"),
            d(i.elevation),
            i.angle
        );
        add(
            i.id,
            1,
            "Furniture",
            &i.name,
            detail,
            i.locked,
            bounds(i.points().into_iter()).unwrap(),
        )
    }
    for w in &l.walls {
        let (a, b) = bounds(w.spans().flat_map(|(a, b)| [a, b])).unwrap();
        let delta = Point::splat(w.thickness * 0.5);
        let description = format!(
            "{} · {} · {} {} · {} {}",
            at(w.a),
            at(w.b),
            tr("Wall thickness"),
            d(w.thickness),
            tr("Height"),
            d(w.height)
        );
        add(
            w.id,
            0,
            "Wall",
            &length_text(w.length(), imperial),
            description,
            w.locked,
            (a - delta, b + delta),
        );
        for o in &w.openings {
            let a = w.point(o.offset - o.width * 0.5);
            let b = w.point(o.offset + o.width * 0.5);
            let description = format!(
                "{} #{} · {} {} · {} {} · {}",
                tr("Wall"),
                w.id,
                tr("Centre"),
                d(o.offset),
                tr("Height"),
                d(o.height),
                at(w.point(o.offset))
            );
            add(
                o.id,
                0,
                &format!("{:?}", o.kind),
                &d(o.width),
                description,
                w.locked,
                (a.min(b) - delta, a.max(b) + delta),
            )
        }
    }
    for n in &l.notes {
        if n.connection.is_some() {
            if !l.services_hidden {
                let path = n.path(l);
                add(
                    n.id,
                    2,
                    "Service route",
                    &n.text,
                    at(n.pos),
                    false,
                    bounds(path.into_iter()).unwrap(),
                );
            }
            continue;
        }
        let end = n.end.unwrap_or(n.pos);
        let name = n
            .end
            .map(|p| d(p.distance(n.pos)))
            .unwrap_or_else(|| n.text.clone());
        add(
            n.id,
            2,
            if n.end.is_some() {
                "Dimension"
            } else {
                "Label"
            },
            &name,
            at(n.pos),
            false,
            (end.min(n.pos), end.max(n.pos)),
        );
    }
    list
}

/// Explicit labels remain available while a numeric field switches between
/// its adjustment and text entry modes.
pub(super) fn field(response: &egui::Response, label: &str, focus: bool) {
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_label(tr(label));
    });
    if focus && response.enabled() {
        response.request_focus();
        response.scroll_to_me(Some(egui::Align::Center));
    }
}

/// AT-SPI exposes the name of a combo box or colour well separately from
/// its heading. Include the current choice for clients without a text value.
pub(super) fn choice(response: &egui::Response, label: &str, value: impl std::fmt::Display) {
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_label(format!("{} · {value}", tr(label)));
    });
}

pub(super) fn announce(response: &egui::Response, text: &str) {
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_role(Role::Status);
        node.set_label(text);
        node.set_live(Live::Polite);
        node.set_live_atomic();
    });
}

impl Editor {
    pub(super) fn cycle_object(&mut self, back: bool) {
        let l = self.display_floor();
        let mut groups = BTreeSet::new();
        let mut order = vec![];
        if !l.layers[0].hidden {
            order.extend(l.rooms.iter().map(|r| r.id))
        }
        if !l.layers[1].hidden {
            order.extend(
                l.items
                    .iter()
                    .filter(|i| i.group.is_none_or(|g| groups.insert(g)))
                    .map(|i| i.id),
            );
        }
        if !l.layers[0].hidden {
            for w in &l.walls {
                order.push(w.id);
                order.extend(w.openings.iter().map(|o| o.id))
            }
        }
        if !l.layers[2].hidden {
            order.extend(l.notes.iter().map(|n| n.id))
        }
        if order.is_empty() {
            self.message(tr("No visible objects on this floor."));
            return;
        }
        let current = order.iter().position(|k| self.selection.contains(k));
        let next = if back {
            (current.unwrap_or(0) + order.len() - 1) % order.len()
        } else {
            current.map_or(0, |n| (n + 1) % order.len())
        };
        let id = order[next];
        self.set_tool(Tool::Select);
        self.select(Some(id), false);
        if let Some(obj) = objects(self.floor(), self.project().imperial, false)
            .into_iter()
            .find(|o| o.id == id)
        {
            self.plan.reveal = Some((obj.bounds.0 + obj.bounds.1) / 2.);
            self.message(format!(
                "{}/{}   {} · {}",
                next + 1,
                order.len(),
                obj.label,
                obj.detail
            ));
        }
    }

    pub(super) fn describe_plan(&mut self, ui: &mut Ui, response: &egui::Response, map: plan::Map) {
        let ctx = &response.ctx;
        let l = self.floor();
        let active = ctx.accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Canvas);
            node.set_label(format!(
                "{} · {} · {}",
                tr("Floor plan"),
                l.name,
                area_text(l.area(), self.project().imperial)
            ));
            node.set_description(tr(
                "Use F6 and Shift+F6 to cycle objects. Ctrl+F searches all floors.",
            ));
            node.clear_actions();
        });
        if active.is_none() || self.modal() {
            return;
        }
        let region = area(ui, "plan objects", response.rect);
        ctx.accesskit_node_builder(region.unique_id(), |n| {
            n.set_role(Role::Group);
            n.set_label(tr("Objects on this floor"));
        });
        let mut inspect = None;
        for obj in objects(l, self.project().imperial, false) {
            let mut r = Rect::from_two_pos(map.to_px(obj.bounds.0), map.to_px(obj.bounds.1))
                .expand(3.)
                .intersect(response.rect);
            if !r.is_positive() {
                r = Rect::from_min_size(response.rect.min, Vec2::ZERO)
            }
            let id = region.id().with((l.id, obj.id));
            // Hover-only widgets establish the correct parent without taking clicks.
            // Their accessible Click action selects by permanent object ID.
            let _ = region.interact(r, id, Sense::hover());
            ctx.accesskit_node_builder(id, |n| {
                n.set_role(Role::Button);
                n.set_bounds(egui::accesskit::Rect {
                    x0: r.min.x.into(),
                    y0: r.min.y.into(),
                    x1: r.max.x.into(),
                    y1: r.max.y.into(),
                });
                n.set_label(obj.label);
                n.set_description(obj.detail);
                n.set_selected(self.selection.contains(&obj.id));
                n.add_action(Action::Click);
            });
            if ctx.input(|i| {
                i.accesskit_action_requests(id, Action::Click)
                    .next()
                    .is_some()
            }) {
                inspect = Some((obj.id, (obj.bounds.0 + obj.bounds.1) / 2.));
            }
        }
        if let Some((id, centre)) = inspect {
            self.plan.reveal = Some(centre);
            self.set_tool(Tool::Select);
            self.select(Some(id), false);
            ctx.request_repaint();
        }
    }
    pub(super) fn describe_model(&self, response: &egui::Response) {
        response.ctx.accesskit_node_builder(response.id, |n| {
            let (mode, hint) = match self.view {
                View::Orbit => (
                    "Orbit",
                    "Orbit with the mouse. F fits the view. F6 cycles objects.",
                ),
                View::Walk => ("Walk", "Use the arrow keys to walk and drag to turn."),
                View::Follow => ("Follow", "Use the arrow keys to walk and drag to turn."),
            };
            n.set_role(Role::Canvas);
            n.clear_actions();
            n.set_label(format!(
                "{} · {} · {}",
                tr("3D view"),
                tr(mode),
                self.floor().name
            ));
            n.set_description(tr(hint));
        });
    }
}
