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
fn walking_the_centreline_of_both_example_houses() {
    for p in [Project::duplex(), Project::townhouse()] {
        let routes = p.stair_access();
        assert_eq!(routes.len(), p.levels.len() - 1);
        assert!(routes.iter().all(|r| r.blocked.is_none()), "{routes:?}");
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

fn turning(layout: StairLayout) -> Project {
    let mut p = sample();
    let i = &mut p.levels[0].items[0];
    i.width = if layout.quarter() { 3000. } else { 1800. };
    i.depth = 3000.;
    i.pos = pt(2700., 3000.);
    i.construction = Some(Box::new(Construction::Stairs(StairOptions {
        layout,
        risers: 16,
        flight_width: 900.,
        ..Default::default()
    })));
    p.validate().unwrap();
    p
}
#[test]
fn mirrored_quarter_and_return_stairs_walk_both_directions_at_a_constant_landing_height() {
    for layout in [
        StairLayout::QuarterRight,
        StairLayout::QuarterLeft,
        StairLayout::ReturnRight,
        StairLayout::ReturnLeft,
    ] {
        let p = turning(layout);
        let links = p.stairways();
        let s = &links[0];
        let sign = (layout.profile() as f64).signum();
        let left = if layout.quarter() { 1050. } else { 450. };
        let entry = pt(2700. - sign * left, 4800.);
        let first = pt(0., -2850.);
        let across = pt(sign * if layout.quarter() { 2850. } else { 900. }, 0.);
        let last = if layout.quarter() {
            Point::ZERO
        } else {
            -first
        };
        let (level, a, height) = p.walk_levels(&links, 0, entry, first);
        assert!(a.distance(entry + first) < 1e-5, "{layout:?} {a:?}");
        assert!((height - 1400.).abs() < 1e-6);
        let (level, b, height) = p.walk_levels(&links, level, a, across);
        assert!(b.distance(a + across) < 1e-5, "{layout:?} {b:?}");
        assert_eq!(height, if layout.quarter() { 2800. } else { 1400. });
        let (level, c, height) = p.walk_levels(&links, level, b, last);
        assert_eq!(level, 1);
        assert_eq!(height, 2800.);
        let (level, d, _) = p.walk_levels(&links, level, c, -last);
        let (level, e, _) = p.walk_levels(&links, level, d, -across);
        let (level, f, height) = p.walk_levels(&links, level, e, -first);
        assert_eq!(level, 0);
        assert_eq!(height, 0.);
        assert!(entry.distance(f) < 1e-5);
        assert_eq!(s.arrow(1).len(), if layout.quarter() { 4 } else { 5 });
        assert_eq!(s.treads().count(), 16);
        let (_, half, _) = p.walk_levels(&links, 0, entry, first * 0.5);
        let (_, blocked, _) = p.walk_levels(&links, 0, half, pt(1200. * sign, 0.));
        assert!(half.distance(blocked) <= 300.001, "{layout:?} {blocked:?}");
        let (_, wrong, _) = p.walk_levels(&links, 1, entry, first);
        assert!(wrong.y >= 4499.);
    }
}
#[test]
fn quarter_turn_keeps_real_slab_in_the_unused_corner_and_costs_only_the_cutout() {
    let p = turning(StairLayout::QuarterRight);
    let links = p.stairways();
    let s = &links[0];
    assert_eq!(s.outline.len(), 6);
    assert!((s.opening_area() - 4.59).abs() < 0.00001);
    let corner = pt(3300., 3500.);
    let stool = make("stool", 101, corner).unwrap();
    assert!(!s.contains(corner));
    assert_eq!(s.obstruction(1, &stool), None);
    let scene = Scene::all_levels(&p);
    let slab = scene
        .parts
        .iter()
        .find(|t| t.id == s.top_room && t.role == Role::Solid)
        .unwrap();
    for (pos, solid) in [
        (corner, true),
        (pt(1650., 3500.), false),
        (pt(3600., 1950.), false),
    ] {
        assert_eq!(slab.intersect(xyz(pos, 3600.), -Vec3::Y).is_some(), solid);
    }
    let gross = p.levels.iter().map(Level::area).sum::<f64>();
    assert!((exchange::estimate(&p).0 - gross + 4.59).abs() < 1e-8);
}

#[test]
fn a_low_cupboard_fits_under_an_open_flight_and_clearance_updates_on_edits() {
    let mut p = sample();
    p.add_item(0, "block", pt(2400., 3000.)).unwrap();
    let items = &mut p.levels[0].items;
    items[1].width = 460.;
    items[1].depth = 300.;
    items[1].height = 630.;
    for angle in [0., 33., -77.] {
        for open in [true, false, true] {
            let stair = &mut p.levels[0].items[0];
            stair.angle = angle;
            stair.construction = Some(Box::new(Construction::Stairs(StairOptions {
                open_risers: open,
                ..Default::default()
            })));
            let l = &p.levels[0];
            let links = p.stairways();
            assert_eq!(links.len(), 1);
            let mut cabinet = l.items[1].clone();
            let issues = clearance(l, 0, &cabinet, &links);
            assert_eq!(issues.is_empty(), open, "{angle} open={open} {issues:?}");
            cabinet.height = 1700.;
            assert!(
                clearance(l, 0, &cabinet, &links)
                    .iter()
                    .any(|s| s.contains("stairs"))
            );
            assert!(links[0].obstruction(1, &cabinet).is_some());
        }
    }
}

#[test]
fn crossing_under_the_high_steps_is_limited_by_the_risers_and_beams() {
    let mut p = sample();
    for open in [true, false] {
        let stair = &mut p.levels[0].items[0];
        stair.construction = Some(Box::new(Construction::Stairs(StairOptions {
            open_risers: open,
            ..Default::default()
        })));
        let links = p.stairways();
        if open {
            let cuts = p.levels[0].through_cuts();
            let start = pt(1300., 2000.);
            let delta = pt(1100., 0.);
            for (height, fits) in [(1000., true), (2450., false)] {
                let (_, end, feet) =
                    p.walk_at_height(&links, (0, start, None), delta, cuts.visitor(height));
                assert_eq!(
                    end.distance(start + delta) < 0.01,
                    fits,
                    "{height} mm at {end:?}"
                );
                assert_eq!(feet, 0.);
                assert_eq!(
                    p.visitor_landing(&links, 0, start + delta, cuts.visitor(height)),
                    fits.then_some(0.)
                );
            }
        }
        for (z, high) in [(1500., true), (3250., false)] {
            let (n, under, height) = p.walk_levels(&links, 0, pt(1300., z), pt(1100., 0.));
            assert_eq!(n, 0);
            assert_eq!(height, 0.);
            if open && high {
                assert!(under.distance(pt(2400., z)) < 0.01, "{under:?}");
                let (n, end, height) = p.walk_levels(&links, n, under, pt(1100., 0.));
                assert_eq!((n, height), (0, 0.));
                assert!(end.distance(pt(3500., z)) < 0.01, "{end:?}");
                let (n, end, height) = p.walk_levels(&links, n, under, pt(0., 2000.));
                assert_eq!((n, height), (0, 0.));
                assert!(end.y < 2800.);
            } else {
                assert!(under.x < 1900.1);
            }
        }
        let (floor, _, height) = p.walk_levels(&links, 0, pt(2400., 5000.), pt(0., -4000.));
        assert_eq!((floor, height), (1, 2800.));
    }
}
