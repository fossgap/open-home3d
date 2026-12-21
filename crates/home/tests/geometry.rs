use home_model::*;

#[test]
fn shared_partition_is_a_single_undoable_change() {
    let p = Project::prototype();
    p.validate().unwrap();
    let w = &p.levels[0].walls[6];
    let wall = w.id;
    let door = w.openings[0].id;
    let rooms = p.levels[0].rooms.iter().map(|r| r.id).collect::<Vec<_>>();
    let mut h = History::new(p.clone());
    let check = |p: &Project, a: f64, b: f64, x: f64| {
        let l = &p.levels[0];
        assert_eq!(l.rooms.len(), 2);
        for (name, expected) in [("Living room", a), ("Bedroom", b)] {
            let r = l.rooms.iter().find(|r| r.name == name).unwrap();
            assert!(rooms.contains(&r.id));
            assert!((r.area() - expected).abs() < 1e-8);
        }
        let (w, o) = l.opening(door).unwrap();
        assert_eq!(w.id, wall);
        assert_eq!(o.width, 900.);
        assert_eq!(w.point(o.offset), pt(x, 1560.));
        assert!(can_walk(l, pt(x, 1560.), 160.));
        assert!(!can_walk(l, pt(x, 700.), 160.));
        assert_eq!(
            walk(l, pt(x - 600., 1560.), pt(1200., 0.)),
            pt(x + 600., 1560.)
        );
    };
    check(&p, 12., 9., 4120.);
    h.execute(
        0,
        Command::Move {
            id: wall,
            delta: pt(250., 0.),
        },
    )
    .unwrap();
    check(h.project(), 12.75, 8.25, 4370.);
    assert!(h.undo());
    assert_eq!(h.project(), &p);
    assert!(!h.dirty());
    assert!(h.redo());
    check(h.project(), 12.75, 8.25, 4370.);
    let before = h.project().clone();
    assert!(
        h.change("Shorten", |p| p.move_wall(
            0,
            wall,
            pt(0., -1800.),
            Some(true)
        ))
        .is_err()
    );
    assert_eq!(h.project(), &before);
}
#[test]
fn example_has_rooms_and_real_windows() {
    let p = Project::example();
    p.validate().unwrap();
    let l = &p.levels[0];
    assert_eq!(l.rooms.len(), 3);
    assert!(l.items.len() > 20);
    assert_eq!(l.walls.iter().flat_map(|w| &w.openings).count(), 7);
    assert!(can_walk(l, walk_start(l), 160.));
    let warnings: Vec<_> = l
        .items
        .iter()
        .flat_map(|i| {
            collisions(l, i)
                .into_iter()
                .map(|message| format!("{} · {message}", i.name))
        })
        .collect();
    assert!(warnings.is_empty(), "{warnings:?}");
}
#[test]
fn split_crossing_merge_dangling_and_snap() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4120., 3120.)).unwrap();
    assert_eq!(p.levels[0].area(), 12.);
    let id = p.add_wall(0, pt(2100., 0.1), pt(2100., 3120.));
    p.detect_rooms(0).unwrap();
    assert_eq!(p.levels[0].rooms.len(), 2);
    p.add_wall(0, pt(0., 1500.), pt(4120., 1500.));
    p.detect_rooms(0).unwrap();
    assert_eq!(p.levels[0].rooms.len(), 4);
    Command::Delete { id }.apply(&mut p, 0).unwrap();
    assert_eq!(p.levels[0].rooms.len(), 2);
    p.add_wall(0, pt(0., 2100.), pt(200., 2100.));
    p.detect_rooms(0).unwrap();
    assert_eq!(p.levels[0].rooms.len(), 2);
    assert_eq!(
        snap(&p.levels[0], pt(4124., 2.), None, 50., 10., false),
        pt(4120., 0.)
    );
}
#[test]
fn editable_levels_and_history_branches() {
    let mut p = Project::example();
    let idx = p.add_level("First floor", 2800., Some(0)).unwrap();
    p.validate().unwrap();
    assert_eq!(idx, 1);
    let mut h = History::new(p);
    let first = h.project().levels[1].items[0].id;
    h.execute(
        1,
        Command::Rotate {
            id: first,
            degrees: 90.,
        },
    )
    .unwrap();
    assert!(h.undo());
    h.execute(1, Command::Delete { id: first }).unwrap();
    assert!(!h.redo());
    assert_eq!(
        h.project().levels[0].items.len(),
        h.project().levels[1].items.len() + 1
    );
}
#[test]
fn neighbour_shares_partial_runs_and_preserves_a_doorway() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4120., 3120.)).unwrap();
    let shared = p.levels[0].walls[1].id;
    Command::Open {
        height: None,
        sill: None,
        wall: shared,
        kind: OpeningKind::Door,
        offset: 1560.,
        width: 900.,
    }
    .apply(&mut p, 0)
    .unwrap();
    p.room_rect(0, pt(4120., -500.), pt(7240., 3920.)).unwrap();
    p.validate().unwrap();
    let l = &p.levels[0];
    assert_eq!(l.rooms.len(), 2);
    assert_eq!(l.walls.len(), 9);
    assert_eq!(
        l.walls
            .iter()
            .filter(|w| w.project(pt(4120., 1560.)).1 < JOIN)
            .count(),
        1
    );
    assert!(can_walk(l, pt(4120., 1560.), 160.));
}
#[test]
fn an_empty_level_shows_a_positive_zero_area() {
    assert_eq!(
        area_text(Project::blank().levels[0].area(), false),
        "0.00 m²"
    );
}
#[test]
fn corrupt_geometry_and_group_identity_are_rejected() {
    let p = Project::example();
    let mut bad = p.clone();
    bad.levels[0].items[0].group = Some(bad.levels[0].walls[0].id);
    assert!(bad.validate().is_err());
    let mut bad = p.clone();
    bad.levels[0].rooms[0].points = vec![pt(0., 0.), pt(500., 500.), pt(500., 0.), pt(0., 200.)];
    assert!(bad.validate().is_err());
    for x in [1.01e6, 1e305, f64::INFINITY, f64::NAN] {
        assert!(
            p.preview(0, &[Command::wall(pt(x, 3.), pt(x, 234.))])
                .is_err()
        );
        assert!(
            p.preview(
                0,
                &[Command::AddRoom {
                    a: pt(x, 3.),
                    b: pt(823., 234.)
                }]
            )
            .is_err()
        );
        assert!(
            p.preview(
                0,
                &[Command::Move {
                    id: p.levels[0].walls[1].id,
                    delta: pt(x, 2.)
                }]
            )
            .is_err()
        );
    }
}

#[test]
fn visits_start_inside_the_entrance_or_facing_the_shared_door() {
    let home = Project::example();
    let level = &home.levels[0];
    let (p, yaw) = visit_start(level);
    assert!(can_walk(level, p, 190.));
    assert!(level.rooms.iter().any(|r| inside(p, &r.points)));
    assert!(p.y > 4100. && p.x > 3200. && yaw < 0.);
    let forward = rotate(-Point::Y, yaw as f64);
    assert!(walk(level, p, forward * 650.).distance(p) > 600.);
    let prototype = Project::prototype();
    let level = &prototype.levels[0];
    let (p, yaw) = visit_start(level);
    assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 0.0001);
    let far = walk(level, p, rotate(-Point::Y * 5400., yaw as f64));
    assert!(far.x > 6900. && far.x < 7100.);
}

#[test]
fn exact_rooms_from_blank_share_a_partition_and_retain_true_areas() {
    let mut p = Project::blank();
    let first = Command::AddMeasuredRoom {
        a: Point::ZERO,
        clear: pt(4000., 3000.),
    };
    let second = Command::AddMeasuredRoom {
        a: pt(4120., 0.),
        clear: pt(3000., 3000.),
    };
    let id = first.apply(&mut p, 0).unwrap().unwrap();
    let other = second.apply(&mut p, 0).unwrap().unwrap();
    let l = &p.levels[0];
    assert_eq!(l.walls.len(), 7);
    assert_eq!(l.room(id).unwrap().area(), 12.);
    assert_eq!(l.room(other).unwrap().area(), 9.);
    let wall = l
        .walls
        .iter()
        .find(|w| w.a.x == 4120. && w.b.x == 4120.)
        .unwrap()
        .id;
    let opening = Command::Open {
        height: None,
        sill: None,
        wall,
        kind: OpeningKind::Door,
        offset: 1560.,
        width: 900.,
    }
    .apply(&mut p, 0)
    .unwrap()
    .unwrap();
    let before = p.clone();
    assert!(second.apply(&mut p, 0).is_err());
    assert_eq!(p, before);
    assert!(
        Command::AddMeasuredRoom {
            a: pt(1000., 0.),
            clear: pt(4000., 3000.)
        }
        .apply(&mut p, 0)
        .is_err()
    );
    assert_eq!(p, before);
    Command::Move {
        id: wall,
        delta: pt(250., 0.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let l = &p.levels[0];
    assert_eq!(l.room(id).unwrap().area(), 12.75);
    assert_eq!(l.room(other).unwrap().area(), 8.25);
    assert_eq!(l.opening(opening).unwrap().0.id, wall);
}

#[test]
fn exact_room_accounts_for_nonstandard_shared_walls_in_both_directions() {
    for sx in [-1., 1.] {
        for sy in [-1., 1.] {
            let mut p = Project::blank();
            p.add_wall(0, Point::ZERO, pt(0., 3120. * sy));
            p.levels[0].walls[0].thickness = 260.;
            let clear = pt(sx * 4000., sy * 3000.);
            let end = measured_corner(&p.levels[0], Point::ZERO, clear).unwrap();
            assert_eq!(end, pt(4190. * sx, 3120. * sy));
            let room = Command::AddMeasuredRoom {
                a: Point::ZERO,
                clear,
            }
            .apply(&mut p, 0)
            .unwrap()
            .unwrap();
            assert_eq!(p.levels[0].room(room).unwrap().area(), 12.);
        }
    }
}

#[test]
fn extending_in_any_direction_preserves_the_original_room_name_and_material() {
    for (a, clear) in [
        (Point::ZERO, pt(-3000., 3000.)),
        (Point::ZERO, pt(4000., -2100.)),
        (pt(4120., 3120.), pt(3000., -3000.)),
        (pt(4120., 3120.), pt(-4000., 2100.)),
    ] {
        let mut p = Project::blank();
        p.room_rect(0, Point::ZERO, pt(4120., 3120.)).unwrap();
        let original = &mut p.levels[0].rooms[0];
        original.name = "Workshop".into();
        original.surface.color = [130, 130, 220];
        let keep = original.clone();
        let added = Command::AddMeasuredRoom { a, clear }
            .apply(&mut p, 0)
            .unwrap()
            .unwrap();
        let l = &p.levels[0];
        let existing = l.room(keep.id).unwrap();
        assert_eq!(existing.name, keep.name);
        assert_eq!(existing.surface, keep.surface);
        assert_eq!(
            existing.center(),
            keep.center(),
            "existing room moved when adding {a:?} {clear:?}"
        );
        assert_ne!(added, keep.id);
        assert_ne!(l.room(added).unwrap().name, keep.name);
    }
}
#[test]
fn visitor_height_matches_walking_and_plan_placement_clearances() {
    let mut p = Project::prototype();
    let opening = &mut p.levels[0].walls[6].openings[0];
    opening.kind = OpeningKind::Passage;
    opening.height = 1600.;
    let shelf = pt(2000., 1800.);
    p.add_item(0, "sofa", shelf).unwrap();
    let item = &mut p.levels[0].items[0];
    item.elevation = 1950.;
    item.height = 250.;
    let l = &p.levels[0];
    let cuts = l.through_cuts();
    let threshold = l.walls[6].point(l.walls[6].openings[0].offset);
    let offset = pt(650., 0.);
    for (height, fits_door, fits_shelf) in [
        (1200., true, true),
        (scene::VISITOR_HEIGHT, false, true),
        (2100., false, false),
    ] {
        let visitor = cuts.visitor(height);
        for (point, fits) in [(threshold, fits_door), (shelf, fits_shelf)] {
            assert_eq!(visitor.can_walk(l, point, 160.), fits);
            assert_eq!(p.visitor_landing(&[], 0, point, visitor).is_some(), fits);
        }
        let start = threshold - offset;
        let delta = 2. * offset;
        let single = visitor.walk(l, start, delta);
        let (_, building, feet) = p.walk_at_height(&[], (0, start, None), delta, visitor);
        assert_eq!(single.x > threshold.x, fits_door);
        assert_eq!(building.x > threshold.x, fits_door);
        assert_eq!(feet, 0.);
    }
    assert_eq!(
        cuts.can_walk(l, shelf, 160.),
        cuts.visitor(scene::VISITOR_HEIGHT).can_walk(l, shelf, 160.)
    );
}
