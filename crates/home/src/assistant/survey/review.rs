//! A compact read-back of actual geometry. It never relies on the requested
//! areas, installation defaults, or a provider's summary.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Review {
    axes: bool,
    checks_only: bool,
    frame: Option<Frame>,
}
fn mm(p: Point) -> [i64; 2] {
    [p.x.round() as i64, p.y.round() as i64]
}
fn short(s: &str) -> String {
    s.chars().take(55).collect()
}
fn area(a: f64) -> f64 {
    (a * 10000.).round() / 10000.
}

impl Review {
    pub fn report(&self, p: &Project, level: usize) -> Result<Value> {
        let l = p.levels.get(level).ok_or("Unknown floor.")?;
        let rooms = l
            .rooms
            .iter()
            .take(64)
            .map(|r| {
                let (lo, hi) = bounds(r.points.iter().copied()).unwrap_or_default();
                json!([r.id, short(&r.name), area(r.area()), mm(hi - lo), r.outdoor])
            })
            .collect::<Vec<_>>();
        let mut openings = vec![];
        let mut swings = vec![];
        let mut poses = vec![];
        let mut reference = vec![];
        if let Some(frame) = self.frame {
            frame.map(frame.origin)?;
        }
        let mut linked = BTreeSet::new();
        let mut neighbors = BTreeMap::<Id, BTreeSet<Id>>::new();
        let mut count = 0;
        for w in &l.walls {
            for o in &w.openings {
                count += 1;
                let at = w.point(o.offset);
                let normal = (w.point(o.offset + 1.) - w.point(o.offset - 1.))
                    .normalize_or_zero()
                    .perp();
                let adjacent = [-1., 1.].map(|side| {
                    [8., 60., 150., 300.].into_iter().find_map(|delta| {
                        let pt = at + normal * (w.thickness * 0.5 + delta) * side;
                        l.rooms.iter().find(|r| r.contains(pt)).map(|r| r.id)
                    })
                });
                if o.walkable()
                    && let [Some(a), Some(b)] = adjacent
                    && a != b
                {
                    neighbors.entry(a).or_default().insert(b);
                    neighbors.entry(b).or_default().insert(a);
                }
                if count > 96 {
                    continue;
                }
                for leaf in o
                    .plan_leaves(w)
                    .into_iter()
                    .chain(o.window_symbol(w))
                    .take(2)
                {
                    let [hinge, tip] = leaf.panel();
                    swings.push(json!([o.id, mm(hinge), mm(tip), o.flip, o.joinery.right]));
                    if let Some(frame) = self.frame {
                        reference.push(json!([
                            o.id,
                            mm(frame.pixel(at)),
                            mm(frame.pixel(hinge)),
                            mm(frame.pixel(tip))
                        ]));
                    }
                }
                if o.kind == OpeningKind::Door {
                    poses.push(json!([
                        o.id,
                        o.joinery.open,
                        o.joinery.plan_open.unwrap_or(o.joinery.open)
                    ]));
                }
                let kind = if w.fitted_front {
                    format!("front/{:?}", o.joinery.style)
                } else if w.divider() {
                    "open".into()
                } else if o.kind == OpeningKind::Window {
                    format!("{:?}", o.joinery.sash)
                } else if o.kind == OpeningKind::Door {
                    format!("{:?}", o.joinery.style)
                } else {
                    "passage".into()
                };
                openings.push(json!([
                    o.id,
                    kind,
                    mm(at),
                    o.width.round(),
                    o.sill.round(),
                    o.joinery.fixed_lower,
                    o.joinery.shutter,
                    adjacent
                ]));
            }
        }
        let mut reached = BTreeSet::new();
        let mut pending = l
            .rooms
            .iter()
            .filter(|r| !r.outdoor && !r.floor_hidden)
            .max_by(|a, b| a.area().total_cmp(&b.area()))
            .map(|r| vec![r.id])
            .unwrap_or_default();
        while let Some(id) = pending.pop() {
            if reached.insert(id)
                && let Some(n) = neighbors.get(&id)
            {
                pending.extend(n);
            }
        }
        let routes = l
            .notes
            .iter()
            .filter_map(|n| {
                let link = n.connection.as_ref()?;
                Some(json!([
                    n.id,
                    link.system,
                    link.from,
                    link.to,
                    link.via.len()
                ]))
            })
            .take(96)
            .collect::<Vec<_>>();
        let mut dimensions = Vec::new();
        let mut keynotes = Vec::new();
        let mut truncated = false;
        for n in &l.notes {
            if let Some(link) = &n.connection {
                if link.system == Service::Lighting {
                    linked.extend([link.from, link.to].into_iter().flatten());
                }
            } else if let Some(end) = n.end {
                if dimensions.len() < 96 {
                    dimensions.push(json!([
                        n.id,
                        mm(n.pos),
                        mm(end),
                        n.pos.distance(end).round()
                    ]));
                } else {
                    truncated = true;
                }
            } else if let Some(code) = &n.code {
                if keynotes.len() < 64 {
                    keynotes.push(json!([n.id, short(code), short(&n.text)]));
                } else {
                    truncated = true;
                }
            }
        }
        let mut unlinked = vec![];
        let mut mounts = vec![];
        let mut panels = vec![];
        let fixtures = l
            .items
            .iter()
            .take(160)
            .map(|i| {
                let room = l
                    .rooms
                    .iter()
                    .find(|r| r.contains(i.room_point()))
                    .map(|r| r.id);
                if matches!(i.kind.as_str(), "dcl" | "wall-light-point") && !linked.contains(&i.id)
                {
                    unlinked.push(i.id);
                }
                if let Some((id, gap, overhang)) = fixtures::panel_gap(l, i) {
                    panels.push(json!([i.id, id, gap.round(), overhang.round()]));
                }
                if i.overhead() {
                    let gap = l
                        .overhead_plane(i)
                        .map(|height| height - i.height - i.elevation);
                    if gap.is_none_or(|d| d.abs() > 1.) {
                        mounts.push(json!([i.id, gap.map(f64::round)]));
                    }
                }
                let kind = if furniture::Design::is_assembly(i) {
                    "assembly"
                } else {
                    &i.kind
                };
                json!([
                    i.id,
                    short(kind),
                    short(&i.name),
                    room,
                    mm(i.pos),
                    (i.elevation + i.height * 0.5).round()
                ])
            })
            .collect::<Vec<_>>();
        let (perimeter, gaps) = exposed_edges(l);
        let mut report = json!({
            "units":"mm and square metres. This checks geometric adjacency via walkable openings, not egress or utility compliance.",
            "indoor_m2":area(l.area()),"outdoor_m2":area(l.outdoor_area()),"total_m2":area(l.area()+l.outdoor_area()),
            "north":p.sun.north,"rooms_id_name_area_clearBounds_outdoor":rooms,
            "ceiling_mode":if l.storey.ceiling.is_some() {"level override"} else {"follows walls"},
            "ceiling_room_id_base_rise_mm":l.rooms.iter().filter(|r| r.ceiling.is_some() && !r.floor_hidden && !r.outdoor).take(64).map(|r| {
                let (lo,_) = bounds(r.points.iter().copied()).unwrap_or_default();
                json!([r.id, r.ceiling_line(l)(lo).round(), r.slope])
            }).collect::<Vec<_>>(),
            "dimensions_id_start_end_length":dimensions,
            "keynotes_id_code_text":keynotes,
            "openings_id_type_at_width_sill_fixedLower_shutter_roomPair":openings,
            "swing_id_pivot_drawnTip_flip_right":swings,
            "door_id_open3D_openPlan_percent":poses,
            "visitor":super::super::placement::walk_report(p,level),
            "overlapping_door_panels":super::super::placement::overlapping_panels(l),
            "outdoor_edges_room_index_from_to_nearby_guards_or_walls":perimeter,
            "threshold_gap_room_edge_door_mm":gaps,
            "floorless_enclosures":l.rooms.iter().filter(|r|r.floor_hidden).take(64).map(|r|r.id).collect::<Vec<_>>(),
            "no_opening_path_from_largest_room":l.rooms.iter().filter(|r|!r.floor_hidden && !reached.contains(&r.id)).take(64).map(|r|r.id).collect::<Vec<_>>(),
            "fixtures_id_kind_name_room_at_centerHeight":fixtures,
            "routes_id_system_from_to_bends":routes,"light_points_without_pinned_route":unlinked,
            "ceiling_mounts_to_check_id_gap_mm":mounts,
            "check_control_id_panel_id_gap_overhang_mm":panels,
            "truncated":truncated || l.rooms.len()>64 || l.items.len()>160 || count>96
                || l.notes.iter().filter(|n|n.connection.is_some()).count()>96
                || self.axes && l.walls.len()>96
                || self.frame.is_some() && (l.rooms.len()>32 || l.rooms.iter().any(|r|r.points.len()>48))
                || l.rooms.iter().filter(|r|r.outdoor).map(|r|r.points.len()).sum::<usize>()>64,
        });
        // Repeat verification after repairs without carrying every object,
        // route and projected coordinate into the following model requests.
        // Keep measured values, device IDs requiring attention, warnings
        // and the truncation flag. Sheet comparisons are added by the caller.
        if self.checks_only {
            report["counts"] = json!({
                "walls":l.walls.len(), "openings":count, "fixtures":l.items.len(),
                "routes":l.notes.iter().filter(|n|n.connection.is_some()).count(),
                "keynotes":l.notes.iter().filter(|n|n.code.is_some()).count(),
            });
            for key in [
                "keynotes_id_code_text",
                "openings_id_type_at_width_sill_fixedLower_shutter_roomPair",
                "swing_id_pivot_drawnTip_flip_right",
                "door_id_open3D_openPlan_percent",
                "fixtures_id_kind_name_room_at_centerHeight",
                "routes_id_system_from_to_bends",
            ] {
                report.as_object_mut().unwrap().remove(key);
            }
        } else if let Some(frame) = self.frame {
            report["sheet_pixels"] = json!({
                "image":frame.image,
                "route_id_path":l.notes.iter().filter(|n|n.connection.is_some()).take(96)
                    .map(|n|json!([n.id,n.path(l).into_iter().map(|p|mm(frame.pixel(p))).collect::<Vec<_>>()])).collect::<Vec<_>>(),
                "swing_id_center_pivot_drawnTip":reference,
                "room_id_outline":l.rooms.iter().take(32).map(|r|json!([r.id, r.points.iter().take(48).map(|p|mm(frame.pixel(*p))).collect::<Vec<_>>()])).collect::<Vec<_>>(),
                "fixture_id_center":l.items.iter().take(160).map(|i|json!([i.id,mm(frame.pixel(i.pos))])).collect::<Vec<_>>()
            });
        }
        if self.axes {
            report["walls_id_a_b_thickness"] = json!(
                l.walls
                    .iter()
                    .take(96)
                    .map(|w| json!([w.id, mm(w.a), mm(w.b), w.thickness.round()]))
                    .collect::<Vec<_>>()
            );
        }
        // The chat transport caps a tool result at 48 KiB. Row counts
        // alone cannot bound escaped Unicode names or projected outlines.
        // Keep all totals and diagnostics even on densely annotated plans.
        for limit in [80, 40, 20, 10, 5] {
            if report.to_string().len() <= 47 * 1024 {
                break;
            }
            report["truncated"] = json!(true);
            for table in [
                "/rooms_id_name_area_clearBounds_outdoor",
                "/openings_id_type_at_width_sill_fixedLower_shutter_roomPair",
                "/swing_id_pivot_drawnTip_flip_right",
                "/door_id_open3D_openPlan_percent",
                "/fixtures_id_kind_name_room_at_centerHeight",
                "/routes_id_system_from_to_bends",
                "/dimensions_id_start_end_length",
                "/keynotes_id_code_text",
                "/walls_id_a_b_thickness",
                "/sheet_pixels/swing_id_center_pivot_drawnTip",
                "/sheet_pixels/route_id_path",
                "/sheet_pixels/room_id_outline",
                "/sheet_pixels/fixture_id_center",
            ] {
                if let Some(rows) = report.pointer_mut(table).and_then(Value::as_array_mut) {
                    rows.truncate(limit);
                }
            }
        }
        Ok(report)
    }
}

/// Report nearby parallel elements for comparison with the sheet. This
/// inventory says nothing about structural adequacy or railing compliance.
fn exposed_edges(l: &Level) -> (Vec<Value>, Vec<Value>) {
    let mut output = Vec::new();
    let mut gaps = Vec::new();
    for r in l.rooms.iter().filter(|r| r.outdoor) {
        let sign = signed_area(&r.points).signum();
        for (index, (a, b)) in edges(&r.points).enumerate() {
            if output.len() >= 64 {
                return (output, gaps);
            }
            let direction = (b - a).normalize_or_zero();
            let overlaps = |start: Point, end: Point, thickness: f64| {
                let axis = (end - start).normalize_or_zero();
                let (u, v) = (direction.dot(start - a), direction.dot(end - a));
                let common = u.max(v).min(a.distance(b)) - u.min(v).max(0.);
                direction.dot(axis).abs() > 0.98
                    && common > 20.
                    && direction.perp_dot((start + end) * 0.5 - a).abs() < thickness * 0.5 + 160.
            };
            let walls = l
                .walls
                .iter()
                .filter(|w| !w.divider() && !w.fitted_front && overlaps(w.a, w.b, w.thickness))
                .map(|w| {
                    // A sub-grid gap can disappear between two visitor samples.
                    // Measure to the outside face at the actual door centre.
                    if w.arc.abs() < 0.001 {
                        let axis = (w.b - w.a).normalize_or_zero();
                        let normal = axis.perp() * sign * direction.dot(axis).signum();
                        for o in w.openings.iter().filter(|o| o.walkable()) {
                            if gaps.len() == 32 {
                                break;
                            }
                            let face = w.point(o.offset) + normal * (w.thickness * 0.5);
                            let along = direction.dot(face - a);
                            let gap = direction.perp_dot(a - face) * sign;
                            if along >= 0. && along <= a.distance(b) && (1.0..=160.).contains(&gap)
                            {
                                gaps.push(json!([r.id, index, o.id, gap.round()]));
                            }
                        }
                    }
                    w.id
                });
            let guards = l
                .items
                .iter()
                .filter(|i| {
                    if !matches!(i.kind.as_str(), "guardrail" | "privacy-screen" | "curb") {
                        return false;
                    }
                    // A solid upstand can be drawn along either local axis.
                    // Screens and framed rails always span their local width.
                    let axis = Point::from_angle(i.angle.to_radians());
                    let (arm, thickness) = if i.kind == "curb" && i.depth > i.width {
                        (axis.perp() * (i.depth * 0.5), i.width)
                    } else {
                        (axis * (i.width * 0.5), i.depth)
                    };
                    overlaps(i.pos - arm, i.pos + arm, thickness)
                })
                .map(|i| i.id);
            let nearby = walls.chain(guards).take(16).collect::<Vec<_>>();
            output.push(json!([r.id, index, mm(a), mm(b), nearby]));
        }
    }
    (output, gaps)
}
