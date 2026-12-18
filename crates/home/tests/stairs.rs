use glam::Vec3;
use home_model::{scene::*, *};
fn sample() -> Project {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(5500., 6000.)).unwrap();
    p.add_level("Landing", 2800., Some(0)).unwrap();
    p.add_item(0, "stairs", pt(2400., 3000.)).unwrap();
    p.validate().unwrap();
    p
}
#[test]
fn staircase_cuts_both_slabs_only_in_the_combined_building() {
    let p = sample();
    let links = p.stairways();
    assert_eq!(links.len(), 1);
    let s = &links[0];
    let whole = Scene::all_levels(&p);
    for (room, role) in [(s.bottom_room, Role::Ceiling), (s.top_room, Role::Solid)] {
        let slab = whole
            .parts
            .iter()
            .find(|t| t.id == room && t.role == role)
            .unwrap();
        assert!(slab.intersect(Vec3::new(2.4, 3.8, 3.), -Vec3::Y).is_none());
        assert!(slab.intersect(Vec3::new(1.0, 3.8, 3.), -Vec3::Y).is_some());
    }
    let top = Scene::build(&p, 1);
    let floor = top
        .parts
        .iter()
        .find(|t| t.id == s.top_room && t.role == Role::Solid)
        .unwrap();
    assert!(floor.intersect(Vec3::new(2.4, 3.8, 3.), -Vec3::Y).is_some());
}
#[test]
fn walk_up_and_down_following_the_slope() {
    let p = sample();
    let links = p.stairways();
    let a = pt(2400., 5000.);
    let (level, b, h) = p.walk_levels(&links, 0, a, pt(0., -2000.));
    assert!(b.distance(pt(2400., 3000.)) < 1e-6);
    assert!((h - 1400.).abs() < 1e-6);
    let (_, side, _) = p.walk_levels(&links, level, b, pt(1500., 0.));
    assert!(side.x <= 2750.);
    let (level, c, h) = p.walk_levels(&links, level, b, pt(0., -2000.));
    assert_eq!(level, 1);
    assert_eq!(h, 2800.);
    let (level, back, h) = p.walk_levels(&links, level, c, pt(0., 4000.));
    assert_eq!(level, 0);
    assert_eq!(h, 0.);
    assert!(a.distance(back) < 1e-6);
}
#[test]
fn skip_stairs_that_miss_the_landing() {
    let mut p = sample();
    p.levels[1].elevation = 3500.;
    assert!(p.stairways().is_empty());
    p.levels[1].elevation = 2800.;
    p.levels[0].items[0].angle = 17.;
    assert_eq!(p.stairways().len(), 1);
    p.levels[0].items[0].pos.x = 500.;
    assert!(p.stairways().is_empty());
}
#[test]
fn orbit_all_covers_each_floor_in_narrow_and_wide_views() {
    let mut p = sample();
    p.add_level("Cellar", -3150., Some(0)).unwrap();
    for aspect in [0.35, 1.8] {
        let pose = CameraPose::building(&p, aspect, 0.5, 0.85, 1., Point::ZERO);
        let forward = (pose.target - pose.eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        for part in Scene::all_levels(&p).parts {
            for v in part.vertices {
                let delta = v.position - pose.eye;
                let scale = delta.dot(forward) * (pose.fov / 2.).tan();
                assert!(
                    scale > 0.
                        && delta.dot(right).abs() < scale * aspect
                        && delta.dot(up).abs() < scale
                )
            }
        }
    }
}

#[test]
fn duplex_has_a_clear_route_from_the_door_to_the_landing() {
    let p = Project::duplex();
    p.validate().unwrap();
    let links = p.stairways();
    assert_eq!(links.len(), 1);
    assert_eq!(p.levels[1].rooms.len(), 3);
    for l in &p.levels {
        let warnings: Vec<_> = l
            .items
            .iter()
            .flat_map(|i| {
                collisions(l, i)
                    .into_iter()
                    .map(|message| (i.id, i.name.clone(), message))
            })
            .collect();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(l.shots.len(), 2);
        for shot in &l.shots {
            assert!(can_walk(l, on_plan(shot.pose.eye), 160.));
        }
    }
    let (a, yaw) = Stairway::entrance(&p.levels[0], 0, &links);
    assert!(yaw.abs() < 0.001 && a.y > 5000., "{a}, {yaw}");
    let (level, b, h) = p.walk_levels(&links, 0, a, pt(0., -4700.));
    assert_eq!(level, 1);
    assert!(b.y < 1000.);
    assert_eq!(h, 2800.);
    let (level, back, h) = p.walk_levels(&links, 1, b, pt(0., 4700.));
    assert_eq!(level, 0);
    assert!(a.distance(back) < 1e-6);
    assert_eq!(h, 0.);
}

#[test]
fn plans_show_rotated_flights_and_estimates_exclude_the_opening_once() {
    use exchange::{Drawing, Mark, Paper};
    let mut p = sample();
    p.levels[0].items[0].angle = 28.;
    let links = p.stairways();
    let flight = &links[0];
    assert_eq!(flight.opening_area(), 3.5);
    assert_eq!(flight.treads().count(), 15);
    let gross = p.levels.iter().map(Level::area).sum::<f64>();
    assert!((exchange::estimate(&p).0 - gross + 3.5).abs() < 1e-8);
    let [bottom, top] = flight.arrow(0)[0];
    assert!(top.x > bottom.x && top.y < bottom.y);
    assert_eq!(flight.arrow(1)[0], [top, bottom]);
    for (level, direction) in [(0, "UP"), (1, "DN")] {
        let d = Drawing::new(&p, level, Paper::default()).unwrap();
        assert!(
            d.marks
                .iter()
                .any(|m| matches!(m, Mark::Label {text, ..} if text == direction))
        );
        for segment in flight.treads() {
            let line = segment.map(|q| d.point(q));
            assert!(
                d.marks
                    .iter()
                    .any(|m| matches!(m, Mark::Path{points,..} if points == &line))
            );
        }
        let length = d.point(bottom).distance(d.point(top));
        assert!((length - 3500. * 0.72 / 50.).abs() < 0.0001);
    }
    p.levels[0].layers[1].hidden = true;
    assert!(p.stairways().is_empty());
    assert!((exchange::estimate(&p).0 - gross + 3.5).abs() < 1e-8);
    p.levels[0].items.clear();
    assert_eq!(exchange::estimate(&p).0, gross);
}

#[test]
fn the_upper_guard_leaves_the_top_open_for_the_walker() {
    let p = sample();
    let s = &p.stairways()[0];
    let whole = Scene::all_levels(&p);
    let guard = whole
        .parts
        .iter()
        .find(|part| part.id == s.top_room && part.role == Role::Solid && part.bounds().1.y > 3.5)
        .unwrap();
    let mid = xyz(pt(2400., 3000.), 3760.);
    for side in [Vec3::X, -Vec3::X, Vec3::Z] {
        assert!(guard.intersect(mid, side).is_some());
    }
    assert!(guard.intersect(mid, -Vec3::Z).is_none());
}

#[test]
fn furniture_placement_keeps_the_opening_and_landings_clear() {
    let p = sample();
    let links = p.stairways();
    let shelf = catalog::make("bookcase", 9999, pt(2400., 3000.)).unwrap();
    assert_eq!(
        clearance(&p.levels[1], 1, &shelf, &links),
        ["Overlaps the stair opening"]
    );
    let mut plant = catalog::make("plant", 9998, pt(2400., 900.)).unwrap();
    assert_eq!(
        clearance(&p.levels[1], 1, &plant, &links),
        ["Blocks the stair landing"]
    );
    plant.pos.y = 5100.;
    assert_eq!(
        clearance(&p.levels[0], 0, &plant, &links),
        ["Blocks the stair landing"]
    );
    assert!(clearance(&p.levels[1], 1, &plant, &links).is_empty());
    for variant in 0..5 {
        let cmd = assistant::suggest(&p, 1, "Furnish the living room", variant, None).unwrap();
        let trial = p.preview(1, &cmd).unwrap();
        assert!(trial.levels[1].items.len() >= 3);
        assert!(assistant::warnings(&p, &trial, 1).is_empty());
        for item in &trial.levels[1].items {
            assert!(!overlap(&item.points(), &links[0].corners));
        }
    }
}
