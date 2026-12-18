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
            p.preview(
                0,
                &[Command::AddWall {
                    a: pt(x, 3.),
                    b: pt(x, 234.)
                }]
            )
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
