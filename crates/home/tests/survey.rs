use home_model::{
    assistant::{
        checked_preview,
        survey::{Frame, Survey},
    },
    *,
};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

fn example() -> Value {
    // Measured sketch in pixels. Faces have different widths, with a
    // five-sided room and a full-height open partition shared between them.
    json!({
        "frame":{"image":1,"origin":[100,100],"mm_per_pixel":10},
        "project":"Show house","level_name":"Upper floor","north":-30,
        "walls":[{"points":[[100,100],[820,100],[820,402],[715,506],[100,506],[100,100]],"thickness":160},
                 {"points":[[411,100],[411,506]],"open":true}],
        "rooms":[{"name":"Study","at":[200,230],"area_m2":12.0,"width":3000,"depth":4000},
                 {"name":"Library","at":[500,300],"area_m2":15.5,"finish":"tile"}],
        "spans":[{"axis":"x","at":[530,200],"mm":4000}],
        "openings":[{"kind":"window","at":[225,100],"sill":250,"height":1900,"width":1200,"hinge":[285,100],"toward":[200,200],
                   "settings":{"sash":"tilt_turn","fixed_lower":600,"shutter":"remote"}},
                 {"kind":"door","at":[560,506],"width":1650,"toward":[560,300],"settings":{"style":"double","glazed":true}}]
    })
}

fn make(value: Value) -> Survey {
    serde_json::from_value(value).unwrap()
}

#[test]
fn calibrated_faces_use_measured_inside_spans_and_survive_replay() {
    let p = Project::blank();
    let stop = AtomicBool::new(false);
    let (edits, metrics) = make(example()).commands(&p, 0, &stop).unwrap();
    assert_eq!(metrics["check_dimensions"], false, "{metrics}");
    let draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    assert!(p.levels[0].walls.is_empty());
    assert_eq!(draft.name, "Show house");
    assert_eq!(draft.sun.north, -30.);
    let level = &draft.levels[0];
    assert_eq!(level.name, "Upper floor");
    assert_eq!(level.rooms.len(), 2);
    assert!((level.area() - 27.5).abs() < 0.001);
    let mut openings = level.walls.iter().flat_map(|w| &w.openings);
    let window = openings.next().unwrap();
    assert_eq!(window.joinery.sash, WindowSash::TiltTurn);
    assert!(window.joinery.right);
    assert_eq!(window.joinery.shutter, Shutter::Remote);
    assert_eq!(openings.next().unwrap().joinery.style, DoorStyle::Double);
    assert_eq!(openings.next().unwrap().kind, OpeningKind::Passage);
    assert_eq!(
        draft,
        serde_json::from_str::<Project>(&serde_json::to_string(&draft).unwrap()).unwrap()
    );
}

#[test]
fn failed_measurement_reports_the_discrepancy_and_does_not_invent_area() {
    let mut spec = example();
    spec["rooms"][0]["area_m2"] = json!(1234.56);
    spec["max_shift"] = json!(0.);
    let (edits, metrics) = make(spec)
        .commands(&Project::blank(), 0, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(metrics["check_dimensions"], true);
    assert!(metrics["measurements"][0]["area_m2"].as_f64().unwrap() < 13.);
    assert!(!edits.is_empty());
}

#[test]
fn registrations_reject_an_invalid_scale_and_can_have_different_xy_resolutions() {
    let mut frame: Frame =
        serde_json::from_value(json!({"image":2,"origin":[80,10],"offset":[500,50],
        "mm_per_pixel":20,"y_mm_per_pixel":12,"degrees":90}))
        .unwrap();
    assert!(frame.map(pt(81., 13.)).unwrap().distance(pt(464., 70.)) < 1e-6);
    frame.mm_per_pixel = -12.;
    assert!(frame.map(pt(20., 50.)).is_err());
}

#[test]
fn measured_drafts_are_atomic_and_require_an_empty_level() {
    let mut p = Project::blank();
    let stop = AtomicBool::new(false);
    let mut invalid = example();
    invalid["rooms"][1]["at"] = json!([220, 250]);
    assert!(
        make(invalid)
            .commands(&p, 0, &stop)
            .unwrap_err()
            .contains("same face")
    );
    assert!(
        make(example())
            .commands(&p, 0, &AtomicBool::new(true))
            .is_err()
    );
    p.add_item(0, "chair", pt(100., 50.)).unwrap();
    assert!(
        make(example())
            .commands(&p, 0, &stop)
            .unwrap_err()
            .contains("empty")
    );
}

#[test]
fn outdoor_floor_is_fitted_and_joins_the_facade_without_changing_living_area() {
    use home_model::assistant::survey::Outdoor;
    let mut p = Project::blank();
    let stop = AtomicBool::new(false);
    Command::AddRoom {
        a: pt(0., 0.),
        b: pt(4050., 3200.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let area = p.levels[0].area();
    let spec = json!({"name":"Balcony","points":[[0,3320],[3980,3320],[4720,4060],[4160,5280],[0,5280]],
        "area_m2":8.8,"lengths":[{"edge":0,"mm":4000},{"edge":4,"mm":2000}],"align_edge":0,
        "rails":[2,3,4],"screens":[1],"screen_height":2100});
    let (edits, metrics) = serde_json::from_value::<Outdoor>(spec.clone())
        .unwrap()
        .commands(&p, 0, &stop)
        .unwrap();
    assert_eq!(metrics["check_dimensions"], false, "{metrics}");
    let draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let l = &draft.levels[0];
    assert_eq!(l.area(), area);
    assert!((l.outdoor_area() - 8.8).abs() < 0.0001);
    let terrace = l.rooms.iter().find(|r| r.outdoor).unwrap();
    assert!((terrace.points[0].y - 3260.).abs() < 0.01);
    assert_eq!(l.items.iter().filter(|i| i.kind == "guardrail").count(), 3);
    assert_eq!(
        l.items
            .iter()
            .find(|i| i.kind == "privacy-screen")
            .unwrap()
            .height,
        2100.
    );
    assert!(
        serde_json::from_value::<Outdoor>(spec)
            .unwrap()
            .commands(&draft, 0, &stop)
            .is_err()
    );
}

#[test]
fn symbols_from_an_independently_calibrated_sheet_hit_the_correct_wall_face() {
    use home_model::assistant::survey::Fixtures;
    let mut p = Project::blank();
    Command::AddRoom {
        a: pt(0., 0.),
        b: pt(4500., 4000.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let room = p.levels[0].rooms[0].id;
    let stop = AtomicBool::new(false);
    let mut spec = json!({"frame":{"image":2,"origin":[20,30],"mm_per_pixel":8},"room":room,
        "items":[{"kind":"stove","at":[200,80],"wall":"north"},
                 {"kind":"cable-outlet","at":[200,35],"wall":"north","name":"Dedicated supply","center_height":300},
                 {"kind":"dcl","at":[320,280]},
                 {"kind":"switch","at":[577,150],"wall":"east","center_height":1080},
                 {"kind":"radiator","at":[35,340],"wall":"west","size":[760,95,580]}]});
    let (edits, _) = serde_json::from_value::<Fixtures>(spec.clone())
        .unwrap()
        .commands(&p, 0, &stop)
        .unwrap();
    let draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let l = &draft.levels[0];
    assert_eq!(l.items.len(), 5);
    assert_eq!(l.items[1].name, "Dedicated supply");
    assert_eq!(l.items[1].elevation + l.items[1].height * 0.5, 300.);
    assert_eq!(l.items[2].pos, pt(2400., 2000.));
    assert_eq!(l.items[2].elevation + l.items[2].height, HEIGHT);
    assert_eq!(l.items[3].angle, 90.);
    assert_eq!(l.items[3].elevation, 1039.);
    assert_eq!(l.items[4].angle, 270.);
    for item in &l.items {
        assert!(geometry::collisions(l, item).is_empty());
    }
    spec["items"][3] = spec["items"][0].clone();
    assert!(
        serde_json::from_value::<Fixtures>(spec)
            .unwrap()
            .commands(&p, 0, &stop)
            .unwrap_err()
            .contains("items[3]")
    );
    assert!(p.levels[0].items.is_empty());
}

#[test]
fn unlike_wall_thicknesses_finish_on_the_adjoining_face() {
    let mut p = Project::blank();
    let w = p.add_wall(0, pt(1600., 0.), pt(1600., 2600.));
    p.levels[0].walls[0].thickness = 560.;
    p.add_wall(0, pt(0., 2600.), pt(4500., 2600.));
    p.detect_rooms(0).unwrap();
    let l = &p.levels[0];
    assert_eq!(l.wall(w).unwrap().caps(), [1., 120. / 560.]);
    let mut sink = make_item("sink", pt(1600., 2980.));
    assert!(geometry::collisions(l, &sink).is_empty());
    sink.pos.y -= 30.;
    assert!(!geometry::collisions(l, &sink).is_empty());
}
fn make_item(kind: &str, pos: Point) -> Item {
    home_model::make(kind, 200, pos).unwrap()
}

#[test]
fn services_attach_to_devices_and_hide_independently_of_their_meshes() {
    use home_model::assistant::survey::Connections;
    let mut p = Project::blank();
    Command::AddRoom {
        a: pt(0., 0.),
        b: pt(3000., 3200.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let id = p.add_item(0, "switch", pt(90., 1900.)).unwrap();
    let light = p.add_item(0, "dcl", pt(1400., 1600.)).unwrap();
    let spec = json!({"frame":{"image":1,"origin":[5,8],"mm_per_pixel":10},"routes":[
        {"name":"Study light","system":"lighting","from":id,"to":light,"via":[[145,198]]}]});
    let stop = AtomicBool::new(false);
    let commands = serde_json::from_value::<Connections>(spec)
        .unwrap()
        .commands(&p, 0, &stop)
        .unwrap();
    let mut project = checked_preview(&p, 0, commands, &stop).unwrap().draft;
    let l = &mut project.levels[0];
    let route = l.notes[0].id;
    assert_eq!(
        l.notes[0].path(l),
        vec![pt(90., 1900.), pt(1400., 1900.), pt(1400., 1600.)]
    );
    l.items[1].pos.x = 1500.;
    assert_eq!(l.notes[0].path(l)[1], pt(1500., 1900.));
    assert_eq!(l.service_marks(80., false).len(), 2);
    l.services_hidden = true;
    assert!(!l.visible_ids().any(|key| key == route));
    assert_eq!(l.service_marks(80., false).len(), 0);
    let view = project.for_display();
    assert!(view.levels[0].notes.is_empty());
    assert_eq!(view.levels[0].items.len(), 2);
    assert_eq!(project.levels[0].notes.len(), 1);
    project.validate().unwrap();
}

#[test]
fn concealed_outlets_keep_their_height_without_ignoring_clearance() {
    use home_model::assistant::survey::{Fixtures, Review};
    let mut p = Project::blank();
    Command::AddRoom {
        a: pt(0., 0.),
        b: pt(4200., 3300.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let room = p.levels[0].rooms[0].id;
    let stop = AtomicBool::new(false);
    let sample = |width| {
        serde_json::from_value::<Fixtures>(json!({"room":room,
        "items":[{"kind":"stove","at":[1000,300],"wall":"north","gap":0},
                 {"kind":"cable-outlet","at":[1000,0],"wall":"north","size":[width,12,80],"center_height":300}]})).unwrap()
    };
    let (edits, metrics) = sample(80).commands(&p, 0, &stop).unwrap();
    assert_eq!(metrics["installed"][1]["recessed"], true);
    let mut draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let report = Review::default().report(&draft, 0).unwrap();
    assert_eq!(
        report["fixtures_id_kind_name_room_at_centerHeight"][1][3],
        room
    );
    let l = &mut draft.levels[0];
    assert_eq!(l.items[1].pos, pt(1000., 54.));
    assert!(geometry::collisions(l, &l.items[1]).is_empty());
    l.items[1].pos.y -= 15.;
    assert!(!geometry::collisions(l, &l.items[1]).is_empty());
    assert!(sample(600).commands(&p, 0, &stop).is_err());
}

#[test]
fn dimensions_and_review_follow_real_geometry() {
    use home_model::assistant::survey::Review;
    let mut spec = example();
    spec["show_dimensions"] = json!(true);
    let p = Project::blank();
    let stop = AtomicBool::new(false);
    let (edits, _) = make(spec).commands(&p, 0, &stop).unwrap();
    let draft = p.preview(0, &edits).unwrap();
    let n = &draft.levels[0].notes[0];
    assert!((n.end.unwrap().distance(n.pos) - 4000.).abs() < 1.);
    let report = Review::default().report(&draft, 0).unwrap();
    assert_eq!(report["no_opening_path_from_largest_room"], json!([]));
    assert_eq!(report["dimensions_id_start_end_length"][0][0], n.id);
    assert_eq!(report["dimensions_id_start_end_length"][0][3], 4000.);
    assert_eq!(report["truncated"], false);
}

#[test]
fn an_enclosed_shaft_has_walls_but_no_usable_floor() {
    use home_model::assistant::survey::Review;
    let input = json!({
        "walls":[{"points":[[0,0],[3600,0],[3600,4100],[0,4100],[0,0]],"thickness":100},
                 {"points":[[550,0],[550,4100]],"thickness":100}],
        "rooms":[{"name":"Riser","at":[200,1000],"shaft":true},
                 {"name":"Bed","at":[1000,1000]}]
    });
    let p = Project::blank();
    let stop = AtomicBool::new(false);
    let (edits, _) = make(input).commands(&p, 0, &stop).unwrap();
    let mut draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let riser = draft.levels[0]
        .rooms
        .iter()
        .find(|r| r.name == "Riser")
        .unwrap()
        .id;
    let review = Review::default().report(&draft, 0).unwrap();
    assert_eq!(review["floorless_enclosures"], json!([riser]));
    assert_eq!(review["no_opening_path_from_largest_room"], json!([]));
    assert_eq!(draft.levels[0].area(), 11.8);
    draft.detect_rooms(0).unwrap();
    assert_eq!(draft.levels[0].area(), 11.8);
    Command::SetFloorVisible {
        id: riser,
        visible: true,
    }
    .apply(&mut draft, 0)
    .unwrap();
    assert!((draft.levels[0].area() - 13.6).abs() < 1e-10);
}

#[test]
fn only_estimated_partitions_move_to_reconcile_spans() {
    let mut input = json!({
        "walls":[{"points":[[0,0],[6100,0],[6100,6100],[0,6100],[0,0]],"thickness":100},
                 {"points":[[3050,0],[3050,6100]],"thickness":100},
                 {"points":[[0,3000],[3050,3000]],"thickness":60}],
        "rooms":[{"name":"Bed","at":[1200,1000],"depth":2900},
                 {"name":"Den","at":[1200,4000],"depth":3000},
                 {"name":"Hall","at":[4100,1700],"depth":6000}]
    });
    let p = Project::blank();
    let stop = AtomicBool::new(false);
    let (_, fixed) = make(input.clone()).commands(&p, 0, &stop).unwrap();
    assert_eq!(fixed["check_dimensions"], true);
    input["walls"][2]["thickness_tolerance"] = json!(50);
    let (edits, fitted) = make(input.clone()).commands(&p, 0, &stop).unwrap();
    assert_eq!(fitted["check_dimensions"], false, "{fitted}");
    let draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    assert!((draft.levels[0].walls[5].thickness - 100.).abs() < 0.1);
    assert_eq!(draft.levels[0].walls[0].thickness, 100.);
    input["walls"][2]["thickness_tolerance"] = json!(10);
    let (_, limited) = make(input).commands(&p, 0, &stop).unwrap();
    assert_eq!(limited["check_dimensions"], true);
    assert_eq!(limited["adjusted_thickness_mm_by_wall_index"]["2"], 70.);
}

#[test]
fn projected_and_clear_dimensions_differ_on_a_sloping_facade() {
    let spec = json!({
        "max_shift":0, "show_dimensions":true,
        "walls":[{"points":[[0,0],[3000,0],[5000,2000],[5000,4000],[0,4000],[0,0]],"thickness":100}],
        "rooms":[{"name":"Studio","at":[2000,2000]}],
        "spans":[{"at":[4000,2000],"axis":"y","mm":3900,"extent":true},
                 {"at":[4000,2000],"axis":"y","mm":2879}]
    });
    let p = Project::blank();
    let stop = AtomicBool::new(false);
    let (edits, report) = make(spec).commands(&p, 0, &stop).unwrap();
    assert_eq!(report["check_dimensions"], false, "{report}");
    let draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let notes = &draft.levels[0].notes;
    assert_eq!(notes[0].pos.distance(notes[0].end.unwrap()), 3900.);
    assert!((notes[1].pos.distance(notes[1].end.unwrap()) - 2879.).abs() < 1.);
}

#[test]
fn changing_thickness_at_a_joint_does_not_taper_the_room() {
    let spec = json!({
        "walls":[{"points":[[0,0],[2000,0]],"thickness":200},
                 {"points":[[2000,0],[4000,0],[4000,4000],[0,4000],[0,0]],"thickness":100}],
        "rooms":[{"name":"Annex","at":[2000,2000]}],
        "spans":[{"at":[1500,1000],"axis":"y","mm":3850},
                 {"at":[2500,1000],"axis":"y","mm":3900}],
        "max_shift":0
    });
    let (_, report) = make(spec)
        .commands(&Project::blank(), 0, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(report["check_dimensions"], false, "{report}");
}

#[test]
fn a_registered_opening_revision_keeps_unrelated_joinery_and_all_dimensions() {
    use home_model::assistant::survey::{Refit, Review};
    let p = Project::blank();
    let stop = AtomicBool::new(false);
    let (edits, _) = make(example()).commands(&p, 0, &stop).unwrap();
    let built = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let before = &built.levels[0];
    let (wall, o) = before
        .walls
        .iter()
        .find_map(|w| {
            w.openings
                .iter()
                .find(|o| o.kind == OpeningKind::Window)
                .map(|o| (w, o))
        })
        .unwrap();
    let frame = example()["frame"].clone();
    let review: Review = serde_json::from_value(json!({"frame":frame})).unwrap();
    let report = review.report(&built, 0).unwrap();
    let pivot = report["sheet_pixels"]["swing_id_center_pivot_drawnTip"][0][2][0]
        .as_i64()
        .unwrap();
    assert!(pivot > 225);
    let spec = json!({"frame":frame,"openings":[{"id":o.id,"hinge":[165,100],"toward":[200,50],"settings":{"sash":"casement"}}]});
    let change: Refit = serde_json::from_value(spec).unwrap();
    let edits = change.commands(&built, 0).unwrap();
    let corrected = checked_preview(&built, 0, edits, &stop).unwrap().draft;
    let after = &corrected.levels[0];
    assert_eq!(before.area(), after.area());
    let (_, new) = after.opening(o.id).unwrap();
    assert_eq!(new.joinery.sash, WindowSash::Casement);
    assert_eq!(new.joinery.shutter, Shutter::Remote);
    assert_eq!(new.joinery.fixed_lower, o.joinery.fixed_lower);
    assert!(new.flip && !new.joinery.right);
    let [a, b] = new.window_symbol(wall).unwrap().panel();
    assert!(a.x < wall.point(o.offset).x && b.y < a.y);
    assert!(!new.walkable());
    assert!(change.commands(&corrected, 0).is_err());
}

#[test]
fn revising_a_mounted_device_in_place_keeps_id_height_and_route() {
    use home_model::assistant::survey::{Connections, Fixtures};
    let mut p = Project::blank();
    let stop = AtomicBool::new(false);
    p.room_rect(0, pt(0., 0.), pt(4500., 4000.)).unwrap();
    let input: Fixtures = serde_json::from_value(json!({"items":[
        {"kind":"switch","wall":"west","at":[100,500],"center_height":1150},
        {"kind":"dcl","at":[1800,1900]}
    ]}))
    .unwrap();
    let (edits, _) = input.commands(&p, 0, &stop).unwrap();
    let p = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let (a, b) = (p.levels[0].items[0].id, p.levels[0].items[1].id);
    let links: Connections = serde_json::from_value(
        json!({"routes":[{"name":"Study","system":"lighting","from":a,"to":b}]}),
    )
    .unwrap();
    let edits = links.commands(&p, 0, &stop).unwrap();
    let mut p = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let input: Fixtures = serde_json::from_value(json!({"items":[
        {"id":a,"wall":"east","at":[4400,850]}
    ]}))
    .unwrap();
    let (edits, result) = input.commands(&p, 0, &stop).unwrap();
    assert_eq!(edits.len(), 1);
    let draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let floor = &draft.levels[0];
    assert_eq!(floor.items.len(), 2);
    assert_eq!(result["installed"][0]["id"], a);
    let moved = floor.item(a).unwrap();
    assert_eq!(moved.elevation + moved.height * 0.5, 1150.);
    assert!(moved.pos.x > 4400. && (moved.pos.y - 850.).abs() < 1e-6);
    assert_eq!(
        floor.notes[0].path(floor),
        [moved.pos, floor.item(b).unwrap().pos]
    );
    let review = assistant::survey::Review::default();
    assert_eq!(
        review.report(&p, 0).unwrap()["light_points_without_pinned_route"],
        json!([])
    );
    p.levels[0].notes[0].connection.as_mut().unwrap().system = Service::Reference;
    assert_eq!(
        review.report(&p, 0).unwrap()["light_points_without_pinned_route"],
        json!([b])
    );
    p.levels[0].items[0].locked = true;
    assert!(input.commands(&p, 0, &stop).is_err());
}

#[test]
fn label_layout_avoids_room_names_dimension_text_and_reference_codes() {
    let mut p = Project::blank();
    let id = p.add_item(0, "outlet", pt(2000., 1600.)).unwrap();
    Command::Keynote {
        at: pt(2000., 1600.),
        code: "P".into(),
        text: "Outlet".into(),
        color: None,
    }
    .apply(&mut p, 0)
    .unwrap();
    let review = assistant::survey::Review::default().report(&p, 0).unwrap();
    let key = &review["keynotes_id_code_text"][0];
    assert_eq!(key[1], "P");
    assert_eq!(key[2], "Outlet");
    let (at, half) = (pt(2000., 1762.5), pt(275., 120.));
    let layout = p.levels[0].service_layout(50., false, vec![(at, half)]);
    assert_eq!(layout.marks[0].id, id);
    let tag = layout.tags[&p.levels[0].notes[0].id];
    assert!(((tag - at).abs() - half).max_element() > 0.);
    let pos = layout.marks[0].label.as_ref().unwrap().0;
    assert!(((pos - at).abs() - half).max_element() > 0.);
    assert!(pos.distance(tag) > 100.);
}

#[test]
fn fitted_front_keeps_the_cupboard_in_its_room_and_draws_the_real_door_pose() {
    let stop = AtomicBool::new(false);
    let mut p = Project::blank();
    p.room_rect(0, pt(0., 0.), pt(2000., 2600.)).unwrap();
    let rooms = p.levels[0].rooms.clone();
    let request: assistant::survey::Refit = serde_json::from_value(json!({
        "frame":{"image":1,"origin":[5,5],"mm_per_pixel":10},
        "fronts":[{"a":[5,85],"b":[205,85],"width":960,"height":2340,"toward":[70,110],"settings":{"open":33}}]
    })).unwrap();
    let edits = request.commands(&p, 0).unwrap();
    let mut after = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    after.detect_rooms(0).unwrap();
    after.validate().unwrap();
    let l = &after.levels[0];
    assert_eq!(l.rooms, rooms);
    let front = l.walls.last().unwrap();
    assert!(front.fitted_front);
    assert_eq!(front.caps(), [0., 0.]);
    let door = &front.openings[0];
    assert_eq!(door.range(), (0., 960.));
    let leaf = door.leaves(front)[0];
    let [a, b] = leaf.panel();
    assert!(b.y > a.y && b.x > a.x);
    assert!(((b - a).to_angle().to_degrees() - 29.7).abs() < 0.001);
    assert!(leaf.trace().last().unwrap().distance(b) < 1e-6);
    let r = assistant::survey::Review::default()
        .report(&after, 0)
        .unwrap();
    assert_eq!(
        r["openings_id_type_at_width_sill_fixedLower_shutter_roomPair"][0][1],
        "front/Hinged"
    );
    assert_eq!(
        r["swing_id_pivot_drawnTip_flip_right"][0][2][0],
        b.x.round() as i64
    );
    assert_eq!(
        after,
        serde_json::from_value(serde_json::to_value(&after).unwrap()).unwrap()
    );
}

#[test]
fn moving_an_opening_rechecks_standing_furniture_and_actual_door_panels() {
    let stop = AtomicBool::new(false);
    let mut p = Project::blank();
    p.room_rect(0, pt(0., 0.), pt(2400., 2600.)).unwrap();
    let front = |a, b, toward, width| {
        let request: assistant::survey::Refit = serde_json::from_value(json!({
            "fronts":[{"a":a,"b":b,"width":width,"height":2340,"toward":toward}]
        }))
        .unwrap();
        request.commands(&p, 0).unwrap()
    };
    let first = front([100, 800], [2100, 800], [500, 1000], 950);
    let next = checked_preview(&p, 0, first.clone(), &stop).unwrap().draft;
    let other = front([600, 1400], [600, 2100], [300, 1400], 675);
    let err = checked_preview(&next, 0, other, &stop).err().unwrap();
    assert!(
        err.starts_with("Door panels") && err.ends_with("percentages."),
        "{err}"
    );
    let place: Command =
        serde_json::from_value(json!({"op":"place","kind":"chair","at":[490,1280]})).unwrap();
    let furnished = p.preview(0, &[place]).unwrap();
    let err = checked_preview(&furnished, 0, first, &stop).err().unwrap();
    assert!(err.contains("Blocks door"), "{err}");
}

#[test]
fn reference_traces_retain_source_colours_without_assigning_a_circuit() {
    let p = Project::blank();
    let stop = AtomicBool::new(false);
    let r: assistant::survey::Connections = serde_json::from_value(json!({
        "routes":[{"name":"Unlabelled line","system":"reference","color":[15,175,54],
            "from":[10,20],"via":[[30,60]],"to":[30,90]}]
    }))
    .unwrap();
    let edits = r.commands(&p, 0, &stop).unwrap();
    let after = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let level = &after.levels[0];
    let note = &level.notes[0];
    assert_eq!(
        note.path(level),
        vec![pt(10., 20.), pt(30., 60.), pt(30., 90.)]
    );
    let link = note.connection.as_ref().unwrap();
    assert_eq!(link.system, Service::Reference);
    assert_eq!(link.ink(), [15, 175, 54]);
    assert_eq!(link.strokes(note.pos, note.end.unwrap(), 1.).count(), 1);
    assert!(dashes(note.pos, note.end.unwrap(), 1.).count() > 1);
}

#[test]
fn the_visitor_check_distinguishes_an_ajar_door_from_a_clear_path() {
    // Two connected rooms whose common door is only symbolically ajar.
    let stop = AtomicBool::new(false);
    let p = Project::blank();
    let spec = make(json!({
        "walls":[{"points":[[0,0],[6500,0],[6500,3600],[0,3600],[0,0]]},
                 {"points":[[2750,0],[2750,3600]]}],
        "rooms":[{"name":"Study","at":[1000,1000]},{"name":"Lounge","at":[4000,2000]}],
        "openings":[{"kind":"door","at":[2750,1750],"width":830,"toward":[2000,1500],"settings":{"open":18}}]
    }));
    let (edits, _) = spec.commands(&p, 0, &stop).unwrap();
    let before = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let review = assistant::survey::Review::default();
    let initial = review.report(&before, 0).unwrap();
    assert_eq!(initial["no_opening_path_from_largest_room"], json!([]));
    let blocked = before.levels[0]
        .rooms
        .iter()
        .find(|r| r.name == "Study")
        .unwrap()
        .id;
    assert_eq!(
        initial["visitor"]["rooms_without_clear_route"],
        json!([blocked])
    );
    let id = before.levels[0]
        .walls
        .iter()
        .flat_map(|w| &w.openings)
        .next()
        .unwrap()
        .id;
    let edit: assistant::survey::Refit = serde_json::from_value(json!({
        "openings":[{"id":id,"settings":{"open":66,"plan_open":18}}]
    }))
    .unwrap();
    let after = checked_preview(&before, 0, edit.commands(&before, 0).unwrap(), &stop)
        .unwrap()
        .draft;
    let updated = review.report(&after, 0).unwrap();
    assert_eq!(updated["visitor"]["rooms_without_clear_route"], json!([]));
    assert_eq!(
        updated["door_id_open3D_openPlan_percent"],
        json!([[id, 66, 18]])
    );
    assert_eq!(
        updated["swing_id_pivot_drawnTip_flip_right"],
        initial["swing_id_pivot_drawnTip_flip_right"]
    );
    let print = |p: &Project| {
        exchange::Drawing::new(p, 0, exchange::Paper::default())
            .unwrap()
            .svg()
    };
    assert_eq!(print(&before), print(&after));
    let (w, o) = after.levels[0].opening(id).unwrap();
    assert_ne!(o.plan_leaves(w)[0].panel(), o.leaves(w)[0].panel());
    let mut invalid = after;
    let door = invalid.levels[0]
        .walls
        .iter_mut()
        .flat_map(|w| &mut w.openings)
        .next()
        .unwrap();
    door.joinery.plan_open = Some(101);
    assert!(invalid.validate().is_err());
}

#[test]
fn ceiling_mounts_follow_soffits_and_allow_precise_height_only_repairs() {
    use home_model::assistant::survey::{Fixtures, Review};
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(5800., 4400.)).unwrap();
    p.levels[0].storey.ceiling = Some(2850.);
    let stop = AtomicBool::new(false);
    let place = |p: &Project, items: Value| {
        let batch: Fixtures = serde_json::from_value(json!({"items":items})).unwrap();
        let edits = batch.commands(p, 0, &stop)?.0;
        checked_preview(p, 0, edits, &stop).map(|s| s.draft)
    };
    let p = place(
        &p,
        json!([
            {"kind":"soffit","at":[2000,1100],"size":[2000,800,400]},
            {"kind":"dcl","at":[2000,1100]},
            {"kind":"dcl","at":[3300.312,3300.414],"center_height":2450},
            {"kind":"smoke-alarm","at":[4400,2000]}
        ]),
    )
    .unwrap();
    let l = &p.levels[0];
    let top = |i: &Item| i.elevation + i.height;
    assert_eq!(l.items[0].elevation, 2450.);
    assert_eq!(top(&l.items[1]), 2450.);
    assert_eq!(top(&l.items[3]), 2850.);
    let floating = &l.items[2];
    let id = floating.id;
    let review = Review::default();
    let key = "ceiling_mounts_to_check_id_gap_mm";
    assert_eq!(review.report(&p, 0).unwrap()[key], json!([[id, 386.]]));
    let mut fixed = place(&p, json!([{"id":id,"ceiling":true}])).unwrap();
    let repaired = fixed.levels[0].item(id).unwrap();
    assert_eq!(floating.pos, repaired.pos);
    assert_eq!(top(repaired), 2850.);
    assert_eq!(review.report(&fixed, 0).unwrap()[key], json!([]));
    assert!(place(&p, json!([{"id":id,"ceiling":true,"center_height":2200}])).is_err());
    assert!(place(&p, json!([{"kind":"outlet","at":[900,900],"ceiling":true}])).is_err());
    assert!(place(&p, json!([{"kind":"dcl"}])).is_err());
    fixed.levels[0].rooms[0].ceiling = None;
    assert!(place(&fixed, json!([{"id":id,"ceiling":true}])).is_err());
    assert_eq!(review.report(&fixed, 0).unwrap()[key][2], json!([id, null]));
}

#[test]
fn terrace_review_recognises_an_upstand_built_along_its_depth() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4000., 3000.)).unwrap();
    let r = &mut p.levels[0].rooms[0];
    r.outdoor = true;
    r.ceiling = None;
    let (a, b) = edges(&r.points)
        .find(|(a, b)| (a.x - b.x).abs() < 0.1)
        .unwrap();
    let id = p.add_item(0, "curb", (a + b) * 0.5).unwrap();
    let curb = &mut p.levels[0].items[0];
    curb.width = 120.;
    curb.depth = a.distance(b);
    let review = assistant::survey::Review::default().report(&p, 0).unwrap();
    let records = review["outdoor_edges_room_index_from_to_nearby_guards_or_walls"]
        .as_array()
        .unwrap();
    let side = records
        .iter()
        .find(|row| row[4].as_array().unwrap().contains(&json!(id)))
        .unwrap();
    assert_eq!(side[2][0], side[3][0]);
    assert_eq!(side[2][0], a.x.round() as i64);
}

#[test]
fn terrace_alignment_closes_a_skew_threshold_at_both_ends() {
    use home_model::assistant::survey::{Outdoor, Review};
    let mut p = Project::blank();
    let stop = AtomicBool::new(false);
    p.room_rect(0, pt(0., 0.), pt(4000., 3200.)).unwrap();
    let wall = p.levels[0]
        .walls
        .iter()
        .find(|w| w.a.y == 3200. && w.b.y == 3200.)
        .unwrap()
        .id;
    let door = Command::Open {
        wall,
        kind: OpeningKind::Door,
        width: 1160.,
        offset: 2000.,
        height: None,
        sill: None,
    }
    .apply(&mut p, 0)
    .unwrap()
    .unwrap();
    let outline = [
        pt(0., 3280.),
        pt(4000., 3260.),
        pt(4010., 5260.),
        pt(10., 5280.),
    ];
    let place = |points: Vec<Point>, align_edge: Option<usize>| {
        let outside: Outdoor =
            serde_json::from_value(json!({"name":"Deck","points":points,"snap":0.,
            "align_edge":align_edge, "lengths":[{"edge":0,"mm":4000.05}]}))
            .unwrap();
        let (edits, metrics) = outside.commands(&p, 0, &stop).unwrap();
        let draft = checked_preview(&p, 0, edits, &stop).unwrap().draft;
        let review = Review::default().report(&draft, 0).unwrap();
        (
            draft,
            metrics,
            review["threshold_gap_room_edge_door_mm"].clone(),
        )
    };
    let (_, _, gaps) = place(outline.to_vec(), None);
    assert_eq!(gaps[0][2], door);
    assert_eq!(gaps[0][3], 10.);
    for points in [
        outline.to_vec(),
        vec![outline[1], outline[0], outline[3], outline[2]],
    ] {
        let (draft, metrics, gaps) = place(points, Some(0));
        assert_eq!(gaps, json!([]));
        assert!(metrics["alignment_degrees"].as_f64().unwrap().abs() > 0.1);
        let r = draft.levels[0].rooms.iter().find(|r| r.outdoor).unwrap();
        for pt in &r.points[..2] {
            assert!((pt.y - 3260.).abs() < 0.001);
        }
        assert!((r.points[0].distance(r.points[1]) - 4000.05).abs() < 0.001);
        assert!((r.area() - 8.0002).abs() < 0.0001);
    }
}

#[test]
fn a_registered_opening_can_move_and_resize_atomically_without_redrawing() {
    use home_model::assistant::survey::Refit;
    let stop = AtomicBool::new(false);
    let p = Project::blank();
    let (edits, _) = make(example()).commands(&p, 0, &stop).unwrap();
    let original = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let wall = &original.levels[0].walls[0];
    let id = wall.openings[0].id;
    let request: Refit = serde_json::from_value(json!({
        "frame": example()["frame"],
        "openings":[{"id":id, "at":[300,104], "width":950, "height":550,
                     "sill":1750, "hinge":[252.5,100], "settings":{"fixed_lower":150}}]
    }))
    .unwrap();
    let commands = request.commands(&original, 0).unwrap();
    assert!(matches!(commands.as_slice(), [Command::SetOpening { .. }]));
    let replay: Vec<Command> =
        serde_json::from_value(serde_json::to_value(commands).unwrap()).unwrap();
    let draft = checked_preview(&original, 0, replay, &stop).unwrap().draft;
    let (owner, updated) = draft.levels[0].opening(id).unwrap();
    assert_eq!(owner.id, wall.id);
    assert!((updated.offset - wall.project(pt(2000., 40.)).0).abs() < 0.01);
    assert_eq!(
        (updated.width, updated.height, updated.sill),
        (950., 550., 1750.)
    );
    assert_eq!(updated.joinery.fixed_lower, 150.);
    assert_eq!(updated.joinery.sash, WindowSash::TiltTurn);
    assert_eq!(updated.joinery.shutter, Shutter::Remote);
    assert!(!updated.joinery.right);
    assert_eq!(updated.flip, wall.openings[0].flip);
    assert_eq!(draft.levels[0].rooms, original.levels[0].rooms);
    let mut expected = original.clone();
    expected.levels[0].walls[0].openings[0] = updated.clone();
    assert_eq!(draft, expected);
}

#[test]
fn opening_repairs_keep_junctions_other_glazing_and_dividers_intact() {
    use home_model::assistant::survey::Refit;
    let stop = AtomicBool::new(false);
    let p = Project::blank();
    let mut spec = example();
    spec["openings"].as_array_mut().unwrap().push(json!({
        "kind":"window","at":[310,100],"width":350,"height":1200,"sill":800
    }));
    spec["walls"][1] = json!({"points":[[411,100],[411,506]],"thickness":80});
    let (edits, _) = make(spec).commands(&p, 0, &stop).unwrap();
    let original = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let id = original.levels[0].walls[0].openings[0].id;
    let attempt = |change: Value| {
        let fix: Refit =
            serde_json::from_value(json!({"frame":example()["frame"],"openings":[change]}))
                .unwrap();
        let mut copy = original.clone();
        let fail = fix
            .commands(&original, 0)
            .and_then(|cmds| cmds[0].apply(&mut copy, 0))
            .unwrap_err();
        assert_eq!(original, copy);
        fail
    };
    assert!(attempt(json!({"id":id,"at":[410,100]})).contains("junction"));
    assert!(attempt(json!({"id":id,"at":[310,100]})).contains("overlap"));
    assert!(attempt(json!({"id":id,"at":[260,300]})).contains("existing wall"));
    assert!(attempt(json!({"id":id,"height":2550})).contains("fit wall"));
    assert!(attempt(json!({"id":id,"width":0})).contains("fit wall"));

    let (edits, _) = make(example()).commands(&p, 0, &stop).unwrap();
    let mut divided = checked_preview(&p, 0, edits, &stop).unwrap().draft;
    let divider = divided.levels[0]
        .walls
        .iter()
        .find(|w| w.divider())
        .unwrap();
    let fix: Refit =
        serde_json::from_value(json!({"openings":[{"id":divider.openings[0].id,"width":900}]}))
            .unwrap();
    let mut command = fix.commands(&divided, 0).unwrap();
    assert!(
        command
            .pop()
            .unwrap()
            .apply(&mut divided, 0)
            .unwrap_err()
            .contains("open boundaries")
    );
    assert!(divided.levels[0].walls.iter().any(Wall::divider));
}

#[test]
fn explicit_ceiling_height_follows_the_shell_without_closing_open_boundaries() {
    use home_model::assistant::survey::Review;
    let stop = AtomicBool::new(false);
    let p = Project::blank();
    let mut spec = example();
    let (_, default) = make(spec.clone()).commands(&p, 0, &stop).unwrap();
    assert_eq!(default["ceiling_mm"], HEIGHT);
    assert!(
        default["ceiling_source"]
            .as_str()
            .unwrap()
            .contains("default")
    );
    spec["ceiling_mm"] = json!(3090);
    spec["openings"][0]["height"] = json!(2750);
    let (edits, metrics) = make(spec.clone()).commands(&p, 0, &stop).unwrap();
    assert_eq!(metrics["ceiling_mm"], 3090.);
    let replay = serde_json::from_value(serde_json::to_value(edits).unwrap()).unwrap();
    let built = checked_preview(&p, 0, replay, &stop).unwrap().draft;
    let l = &built.levels[0];
    assert!(
        l.walls
            .iter()
            .all(|w| w.height == 3090. && w.end_height == 3090.)
    );
    assert!(l.walls.iter().any(Wall::divider));
    assert_eq!(l.walls[0].openings[0].height, 2750.);
    assert_eq!(l.ceiling_at(pt(1500., 1500.)), 3090.);
    let review = Review::default().report(&built, 0).unwrap();
    assert_eq!(review["ceiling_room_id_base_rise_mm"][0][1], 3090.);
    assert_eq!(review["ceiling_mode"], "level override");
    assert!(
        built
            .preview(
                0,
                &[Command::SetCeiling {
                    height: 2500.,
                    align_walls: true
                }]
            )
            .is_err()
    );
    spec["ceiling_mm"] = json!(-1);
    assert!(make(spec).commands(&p, 0, &stop).is_err());
}

#[test]
fn ceiling_revision_moves_only_seated_fixtures_and_respects_locks() {
    use home_model::assistant::survey::Fixtures;
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(5800., 4400.)).unwrap();
    let stop = AtomicBool::new(false);
    let batch: Fixtures = serde_json::from_value(json!({"items":[
        {"kind":"soffit","at":[2000,1100],"size":[2000,800,400]},
        {"kind":"dcl","at":[2000,1100]},
        {"kind":"dcl","at":[3200,3300],"center_height":2200},
        {"kind":"smoke-alarm","at":[4400,2000]}
    ]}))
    .unwrap();
    let mut built = checked_preview(&p, 0, batch.commands(&p, 0, &stop).unwrap().0, &stop)
        .unwrap()
        .draft;
    let change = Command::SetCeiling {
        height: 2500.,
        align_walls: false,
    };
    let adjusted = checked_preview(&built, 0, vec![change.clone()], &stop)
        .unwrap()
        .draft;
    let l = &adjusted.levels[0];
    assert_eq!(l.storey.ceiling, Some(2500.));
    assert_eq!(l.walls, built.levels[0].walls);
    assert_eq!(l.items[0].elevation, 2100.);
    assert_eq!(l.items[1].elevation + l.items[1].height, 2100.);
    assert_eq!(l.items[2], built.levels[0].items[2]);
    assert_eq!(l.items[3].elevation + l.items[3].height, 2500.);
    let too_low = Command::SetCeiling {
        height: 2100.,
        align_walls: false,
    };
    assert!(
        too_low
            .apply(&mut built, 0)
            .unwrap_err()
            .contains("Lower or resize")
    );
    built.levels[0].items[1].locked = true;
    let unchanged = built.clone();
    assert!(change.apply(&mut built, 0).is_err());
    assert_eq!(built, unchanged);
}

#[test]
fn cabinet_controls_snap_to_the_real_face_and_fit_within_the_edges() {
    use home_model::assistant::survey::{Fixtures, Review};
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(5000., 4800.)).unwrap();
    let stop = AtomicBool::new(false);
    let place = |p: &Project, items: Value| {
        let batch: Fixtures = serde_json::from_value(json!({"items":items})).unwrap();
        let (edits, _) = batch.commands(p, 0, &stop)?;
        checked_preview(p, 0, edits, &stop).map(|s| s.draft)
    };
    let p = place(
        &p,
        json!([{"kind":"panel-cabinet","at":[2000,1700],"size":[350,600,2400],"angle":90}]),
    )
    .unwrap();
    let support = p.levels[0].items[0].id;
    let p = place(
        &p,
        json!([
            {"kind":"switch","front_of":support,"center_height":1100},
            {"kind":"thermostat","front_of":support,"center_height":1200},
            {"kind":"switch","at":[1675,1850],"angle":90,"center_height":1100}
        ]),
    )
    .unwrap();
    let first = &p.levels[0].items[1];
    let second = &p.levels[0].items[2];
    let original = &p.levels[0].items[3];
    assert!(first.pos.distance(pt(1695., 1700.)) < 0.001);
    assert_eq!(first.angle, 90.);
    assert!(second.pos.distance(pt(1676., 1700.)) < 0.001);
    let field = "check_control_id_panel_id_gap_overhang_mm";
    assert_eq!(
        Review::default().report(&p, 0).unwrap()[field],
        json!([[original.id, support, 20., 16.]])
    );
    let input = json!([{"id":original.id,"front_of":support,"adjust":20}]);
    let fixed = place(&p, input).unwrap();
    let third = fixed.levels[0].item(original.id).unwrap();
    assert!(third.pos.distance(pt(1695., 1830.)) < 0.001);
    assert_eq!(third.elevation, original.elevation);
    assert_eq!(
        Review::default().report(&fixed, 0).unwrap()[field],
        json!([])
    );
    let wrong = [
        json!({"front_of":support,"kind":"outlet","at":[2000,2300]}),
        json!({"front_of":support,"kind":"outlet","center_height":2500}),
        json!({"front_of":support,"kind":"outlet","wall":"west"}),
        json!({"front_of":support,"kind":"outlet","angle":0}),
        json!({"front_of":support,"kind":"outlet","center_height":1100}),
        json!({"front_of":support,"kind":"dcl"}),
        json!({"front_of":first.id,"kind":"switch"}),
    ];
    for item in wrong {
        assert!(place(&fixed, json!([item])).is_err(), "{item}");
    }
}

#[test]
fn a_downstand_matches_the_room_and_tracks_the_ceiling_with_its_light_and_chase() {
    use home_model::assistant::survey::{Fixtures, Review};
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4800., 3400.)).unwrap();
    let room = &p.levels[0].rooms[0];
    let (a, b) = bounds(room.points.iter().copied()).unwrap();
    let batch: Fixtures = serde_json::from_value(json!({"room":room.id,"items":[
        {"kind":"drop-beam","at":[4770,1400],"wall":"east","span_room":true,"size":[1000,210,180]},
        {"kind":"dcl","at":[b.x-105.1,1500.]},
        {"kind":"chase","at":[500,500]},
        {"kind":"chase","at":[1900,500],"size":[200,250,1090]}
    ]}))
    .unwrap();
    let stop = AtomicBool::new(false);
    let (mut commands, info) = batch.commands(&p, 0, &stop).unwrap();
    assert_eq!(info["installed"][0]["length_mm"], (b.y - a.y).round());
    commands.push(Command::SetCeiling {
        height: 2500.,
        align_walls: true,
    });
    let next = checked_preview(&p, 0, commands, &stop).unwrap().draft;
    let l = &next.levels[0];
    let beam = &l.items[0];
    assert!(beam.ceiling_drop());
    assert!((beam.width - (b.y - a.y - 0.2)).abs() < 0.01);
    assert!((beam.pos.x - (b.x - 105.1)).abs() < 0.01);
    assert_eq!(beam.elevation, 2320.);
    assert_eq!(l.items[1].height + l.items[1].elevation, 2320.);
    assert_eq!(l.items[2].height, 2500.);
    assert_eq!(l.items[3].height, 1090.);
    assert!(
        Review::default().report(&next, 0).unwrap()["ceiling_mounts_to_check_id_gap_mm"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(l.area(), p.levels[0].area());
}

#[test]
fn a_beam_respects_both_corners_on_an_angled_wall_and_clearance_over_a_fitted_front() {
    use home_model::assistant::survey::{Fixtures, Refit};
    let mut p = Project::blank();
    Command::AddFloor {
        points: vec![
            pt(0., 0.),
            pt(3000., 0.),
            pt(5000., 2000.),
            pt(5000., 3000.),
            pt(0., 3000.),
        ],
        name: "Bay".into(),
    }
    .apply(&mut p, 0)
    .unwrap();
    let stop = AtomicBool::new(false);
    let beam: Fixtures = serde_json::from_value(json!({"room":"Bay","items":[
        {"kind":"drop-beam","at":[1000,1000],"span_room":true,"size":[1200,400,200]}
    ]}))
    .unwrap();
    assert!(
        beam.commands(&p, 0, &stop)
            .unwrap_err()
            .contains("flat interior ceiling")
    );
    p.levels[0].rooms[0].ceiling = Some(Surface::new([221; 3], Finish::Matte));
    let (commands, _) = beam.commands(&p, 0, &stop).unwrap();
    let draft = checked_preview(&p, 0, commands, &stop).unwrap().draft;
    let beam_item = &draft.levels[0].items[0];
    assert!((beam_item.width - 3799.8).abs() < 0.01);
    assert!(
        beam_item
            .points()
            .iter()
            .all(|&v| draft.levels[0].rooms[0].contains(v))
    );
    let request: Refit = serde_json::from_value(
        json!({"fronts":[{"a":[600,300],"b":[600,1700],"height":2520,"toward":[900,900]}]}),
    )
    .unwrap();
    let before = checked_preview(&p, 0, request.commands(&p, 0).unwrap(), &stop)
        .unwrap()
        .draft;
    assert!(beam.commands(&before, 0, &stop).is_err());
    let id = before.levels[0].walls[0].openings[0].id;
    let change: Refit =
        serde_json::from_value(json!({"openings":[{"id":id,"height":2420}]})).unwrap();
    let after = checked_preview(&before, 0, change.commands(&before, 0).unwrap(), &stop)
        .unwrap()
        .draft;
    let wall = &after.levels[0].walls[0];
    assert!(wall.fitted_front);
    assert_eq!((wall.height, wall.end_height), (2420., 2420.));
    let (edits, _) = beam.commands(&after, 0, &stop).unwrap();
    assert!(checked_preview(&after, 0, edits, &stop).is_ok());
}

#[test]
fn margin_references_are_not_duplicated_unless_the_legend_does_not_fit() {
    use home_model::exchange::{Drawing, Mark, Paper};
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4600., 3000.)).unwrap();
    for (at, code, text) in [
        (pt(2200., 1800.), "PL", "Cupboard"),
        (pt(5600., 2200.), "H", "Ceiling height"),
    ] {
        Command::Keynote {
            at,
            code: code.into(),
            text: text.into(),
            color: None,
        }
        .apply(&mut p, 0)
        .unwrap();
    }
    let count = |d: &Drawing, s: &str| {
        d.marks
            .iter()
            .filter(|m| matches!(m,Mark::Label{text,..} if text==s))
            .count()
    };
    let wide = Drawing::new(&p, 0, Paper::default()).unwrap();
    assert_eq!(count(&wide, "H"), 1);
    assert_eq!(count(&wide, "Ceiling height"), 1);
    assert_eq!(count(&wide, "PL"), 2);
    let narrow = Drawing::new(
        &p,
        0,
        Paper {
            size: [170., 190.],
            ..Paper::default()
        },
    )
    .unwrap();
    assert_eq!(count(&narrow, "Legend"), 0);
    assert_eq!(count(&narrow, "H"), 1);
    assert_eq!(count(&narrow, "PL"), 1);
    assert_eq!(p.levels[0].notes.len(), 2);
}

#[test]
fn revising_bends_preserves_moved_pins_style_and_identity() {
    use home_model::assistant::survey::Connections;
    let mut p = Project::blank();
    Command::AddRoom {
        a: pt(0., 0.),
        b: pt(4000., 4200.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let from = p.add_item(0, "switch", pt(100., 1500.)).unwrap();
    let to = p.add_item(0, "dcl", pt(1600., 2000.)).unwrap();
    let stop = AtomicBool::new(false);
    let id = Command::Connect {
        name: "Light".into(),
        system: Service::Lighting,
        color: Some([10, 40, 120]),
        points: vec![pt(100., 1500.), pt(100., 2000.), pt(1600., 2000.)],
        from: Some(from),
        to: Some(to),
    }
    .apply(&mut p, 0)
    .unwrap()
    .unwrap();
    p.levels[0].items[0].pos.x = 120.;
    p.levels[0].items[1].pos.y = 2200.;
    let spec = json!({"frame":{"image":1,"origin":[5,8],"mm_per_pixel":10,"y_mm_per_pixel":20},
        "reroute":[{"id":id,"via":[[45,83],[45,118]]}]});
    let commands = serde_json::from_value::<Connections>(spec)
        .unwrap()
        .commands(&p, 0, &stop)
        .unwrap();
    let json = serde_json::to_string(&commands).unwrap();
    let preview = checked_preview(&p, 0, serde_json::from_str(&json).unwrap(), &stop).unwrap();
    assert_eq!(preview.draft.next_id, p.next_id);
    assert_eq!(preview.draft.levels[0].items, p.levels[0].items);
    let mut revised = preview.draft;
    let l = &mut revised.levels[0];
    assert_eq!(l.notes.len(), 1);
    let n = &l.notes[0];
    assert_eq!(n.id, id);
    assert_eq!(n.text, "Light");
    let link = n.connection.as_ref().unwrap();
    assert_eq!((link.from, link.to), (Some(from), Some(to)));
    assert_eq!(link.color, Some([10, 40, 120]));
    assert_eq!(
        n.path(l),
        vec![
            pt(120., 1500.),
            pt(400., 1500.),
            pt(400., 2200.),
            pt(1600., 2200.)
        ]
    );
    l.items[1].pos.y += 60.;
    assert_eq!(l.notes[0].path(l)[2], pt(400., 2260.));
    Command::Reroute { id, via: vec![] }
        .apply(&mut revised, 0)
        .unwrap();
    assert_eq!(
        revised.levels[0].notes[0].path(&revised.levels[0]),
        vec![pt(120., 1500.), pt(1600., 2260.)]
    );
    let invalid = |id, via| Command::Reroute { id, via };
    for bad in [
        invalid(from, vec![]),
        invalid(id, vec![pt(120., 1500.)]),
        invalid(id, vec![pt(400., 1500.); 2]),
        invalid(id, vec![pt(1600., 2200.)]),
        invalid(id, (1..35).map(|i| pt(i as f64, 10.)).collect()),
    ] {
        let mut copy = p.clone();
        assert!(bad.apply(&mut copy, 0).is_err());
        assert_eq!(p, copy);
    }
    let dup = json!({"reroute":[{"id":id,"via":[]},{"id":id,"via":[]}]});
    assert!(
        serde_json::from_value::<Connections>(dup)
            .unwrap()
            .commands(&p, 0, &stop)
            .is_err()
    );
    p.levels[0].layers[2].locked = true;
    assert!(checked_preview(&p, 0, commands, &stop).is_err());
}
