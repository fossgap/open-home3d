use home_model::{assistant::*, *};
use std::collections::BTreeSet;

fn example(width: f64, depth: f64, heading: f64) -> Project {
    let mut p = Project::blank();
    let corners = rectangle(
        pt(1840., 2335.),
        pt(width + THICKNESS, depth + THICKNESS),
        heading.to_radians(),
    );
    for (a, b) in edges(&corners) {
        p.add_wall(0, a, b);
    }
    p.detect_rooms(0).unwrap();
    p
}

fn propose(p: &Project, query: &str, which: usize) -> Project {
    let edits =
        suggest(p, 0, query, which, None).unwrap_or_else(|e| panic!("{query} {which} · {e}"));
    let trial = p.preview(0, &edits).unwrap();
    assert!(warnings(p, &trial, 0).is_empty());
    let mut history = History::new(p.clone());
    history.commit("Layout", trial.clone()).unwrap();
    assert!(history.undo());
    assert_eq!(history.project(), p);
    trial
}
fn item<'a>(p: &'a Project, key: &str) -> &'a Item {
    p.levels[0]
        .items
        .iter()
        .find(|i| i.kind == key)
        .unwrap_or_else(|| {
            panic!(
                "Missing {key} among {:?}",
                p.levels[0]
                    .items
                    .iter()
                    .map(|i| &i.kind)
                    .collect::<Vec<_>>()
            )
        })
}
fn front(i: &Item) -> Point {
    rotate(Point::Y, i.angle.to_radians())
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.01, "{a} vs {b}");
}
fn near_wall(p: &Project, i: &Item) {
    let back = i.pos - front(i) * i.depth * 0.5;
    let distance = edges(&p.levels[0].rooms[0].points)
        .map(|(a, b)| segment_projection(back, a, b).1)
        .fold(f64::INFINITY, f64::min);
    near(distance, 18.);
}

#[test]
fn chairs_face_the_table_in_five_distinct_dining_arrangements() {
    for p in [Project::prototype(), example(5000., 3850., 27.)] {
        let mut variants = BTreeSet::new();
        for n in 0..5 {
            let trial = propose(&p, "Furnish a dining room", n);
            let table = item(&trial, "table");
            let mut sides = BTreeSet::new();
            for seat in trial.levels[0].items.iter().filter(|i| i.kind == "dining") {
                let edge = table.local(seat.pos + front(seat) * (seat.depth * 0.5 + 55.));
                let depth = (edge.abs() - pt(table.width, table.depth) * 0.5).max_element();
                near(depth, 0.);
                assert!(front(seat).dot(table.pos - seat.pos) > 0.);
                sides.insert((seat.angle.rem_euclid(360.) * 100.).round() as i32);
            }
            assert_eq!(
                trial.levels[0]
                    .items
                    .iter()
                    .filter(|i| i.kind == "dining")
                    .count(),
                4
            );
            assert!(sides.len() >= 2);
            variants.insert(storage::fingerprint(&trial).unwrap());
        }
        assert_eq!(variants.len(), 5);
    }
}

#[test]
fn beds_desks_cabinets_and_kitchen_runs_follow_the_inside_wall() {
    for heading in [0., 12., -38., 114.] {
        let p = example(5200., 4200., heading);
        for n in 0..5 {
            let office = propose(&p, "Furnish an office", n);
            let desk = item(&office, "desk");
            let seat = item(&office, "office");
            near(front(seat).dot(front(desk)), -1.);
            near(desk.local(seat.pos).x, 0.);
            near(
                desk.local(seat.pos).y,
                (seat.depth + desk.depth) * 0.5 + 60.,
            );
            near_wall(&office, desk);
            let bedroom = propose(&p, "Furnish a bedroom", n);
            let bed = item(&bedroom, "bed");
            let stand = item(&bedroom, "nightstand");
            near_wall(&bedroom, bed);
            near_wall(&bedroom, stand);
            near(
                bed.local(stand.pos).x.abs(),
                (bed.width + stand.width) * 0.5 + 40.,
            );
            near(front(stand).dot(front(bed)), 1.);
            let wardrobe = item(&bedroom, "wardrobe");
            let handle = wardrobe.pos + front(wardrobe) * (wardrobe.depth * 0.5 + 500.);
            assert!(inside(handle, &bedroom.levels[0].rooms[0].points));
            let kitchen = propose(&p, "Furnish a kitchen", n);
            let counter = item(&kitchen, "counter");
            let sink = item(&kitchen, "sink");
            let stove = item(&kitchen, "stove");
            for i in [sink, counter, stove, item(&kitchen, "fridge")] {
                near_wall(&kitchen, i);
                near(front(i).dot(front(counter)), 1.);
            }
            assert!(counter.local(sink.pos).x * counter.local(stove.pos).x < 0.);
            let island = item(&kitchen, "island");
            let gap = counter.local(island.pos).y - (counter.depth + island.depth) * 0.5;
            assert!((849.9..=1180.).contains(&gap));
            near(front(island).dot(front(counter)), 1.);
        }
    }
}

#[test]
fn a_table_and_its_contents_stay_fixed_while_the_chairs_move() {
    for locked in [true, false] {
        let mut p = example(4400., 4000., 16.);
        let at = p.levels[0].rooms[0].center();
        let mut table = make("round", p.id(), at).unwrap();
        table.locked = locked;
        table.angle = 16.;
        table.width = 1280.;
        let mut bowl = make("vase", p.id(), at).unwrap();
        bowl.elevation = table.height;
        p.levels[0].items.push(table.clone());
        if !locked {
            p.levels[0].items.push(bowl.clone());
        }
        let before = p.clone();
        let trial = propose(&p, "Furnish my dining room", 1);
        assert_eq!(item(&trial, "round"), &table);
        if !locked {
            assert_eq!(item(&trial, "vase"), &bowl);
        }
        let mut n = 0;
        for i in &trial.levels[0].items {
            assert_ne!(i.kind, "table");
            if i.kind == "dining" {
                assert!(front(i).dot((at - i.pos).normalize()) > 0.97);
                n += 1;
            }
        }
        assert_eq!(n, 4);
        assert_eq!(p, before);
    }
}

#[test]
fn a_rearrangement_preserves_custom_dimensions_and_costs_and_never_adds_items() {
    let mut p = example(5000., 4100., 0.);
    let mut desk = make("desk", p.id(), pt(1840., 1900.)).unwrap();
    desk.width = 1770.;
    desk.price = 1111.25;
    desk.surface.color = [109, 96, 138];
    let chair = make("office", p.id(), pt(1400., 3000.)).unwrap();
    p.levels[0].items.extend([desk.clone(), chair.clone()]);
    let next = propose(&p, "Rearrange the office", 1);
    assert_eq!(next.levels[0].items.len(), 2);
    let desk_after = item(&next, "desk");
    let seat_after = item(&next, "office");
    assert_eq!(desk_after.id, desk.id);
    assert_eq!(desk_after.price, desk.price);
    assert_eq!(desk_after.surface, desk.surface);
    assert_eq!(desk_after.width, desk.width);
    assert_eq!(seat_after.id, chair.id);
    near(front(seat_after).dot(front(desk_after)), -1.);
    assert!(desk_after.pos.distance(desk.pos) > 500.);
}

#[test]
fn moving_a_kitchen_run_carries_the_kettle_and_respects_its_lock() {
    let mut p = example(5600., 4400., 0.);
    let at = p.levels[0].rooms[0].center() + pt(2150., 0.);
    let mut counter = make("counter", p.id(), at).unwrap();
    counter.angle = 90.;
    let mut kettle = make("kettle", p.id(), at + pt(-30., 165.)).unwrap();
    kettle.angle = 125.;
    kettle.elevation = counter.height;
    assert!(counter.supports(&kettle));
    p.levels[0].items.extend([counter.clone(), kettle.clone()]);
    let query = "Move the kitchen against the north wall";
    let next = propose(&p, query, 0);
    let worktop = item(&next, "counter");
    let moved = item(&next, "kettle");
    assert!(worktop.supports(moved));
    near(moved.elevation, worktop.height);
    near(
        worktop.local(moved.pos).distance(counter.local(kettle.pos)),
        0.,
    );
    near(moved.angle, 35.);
    p.levels[0].items[1].locked = true;
    assert!(suggest(&p, 0, query, 0, None).is_err());
}

#[test]
fn furnishing_a_set_leaves_extra_copies_in_place() {
    let p = Project::stress(1000);
    for text in ["Furnish the dining room", "Furnish the living room"] {
        let proposal = suggest(&p, 0, text, 0, None).unwrap();
        assert!(proposal.len() <= 12, "{text} · {} edits", proposal.len());
        let next = p.preview(0, &proposal).unwrap();
        assert!(next.levels[0].items.len() >= 1000);
        let moved = p.levels[0]
            .items
            .iter()
            .filter(|i| next.levels[0].item(i.id) != Some(i))
            .count();
        assert!(moved <= 6);
    }
}

#[test]
fn direct_and_json_previews_honour_cancellation_and_replay_exactly() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let p = Project::prototype();
    let stop = AtomicBool::new(true);
    let query = "Furnish the living room";
    assert!(matches!(prepare(&p, 0, query, 0, None, &stop), Err(e) if e == "Stopped."));
    stop.store(false, Ordering::Relaxed);
    let ready = prepare(&p, 0, query, 0, None, &stop).unwrap();
    assert_eq!(p.preview(0, &ready.commands).unwrap(), ready.draft);
    assert!(ready.warnings.is_empty());
    let json = serde_json::to_string(&ready.commands).unwrap();
    let replayed = prepare(&p, 0, &json, 0, None, &stop).unwrap();
    assert_eq!(replayed.draft, ready.draft);
    let id = ready.draft.levels[0].items[0].id;
    let colliding = serde_json::to_string(&[Command::Move {
        id,
        delta: pt(50000., 0.),
    }])
    .unwrap();
    let atypical = prepare(&ready.draft, 0, &colliding, 0, None, &stop).unwrap();
    assert!(
        atypical
            .warnings
            .iter()
            .any(|text| text.contains("Outside the floor plan"))
    );
    let prompt = format!("Move #{id} 50 m east");
    assert!(
        suggest(&ready.draft, 0, &prompt, 0, None)
            .unwrap_err()
            .contains("Outside the floor plan")
    );
    stop.store(true, Ordering::Relaxed);
    assert!(matches!(prepare(&p, 0, &json, 0, None, &stop), Err(e) if e == "Stopped."));
    assert_eq!(p, Project::prototype());
}
