use glam::Vec3;
use home_model::{scene::*, *};
use std::io::Cursor;

fn example(kind: OpeningKind) -> (Project, Id) {
    let mut p = Project::blank();
    let wall = p.add_wall(0, Point::ZERO, pt(5000., 0.));
    let id = Command::Open {
        height: None,
        sill: None,
        wall,
        kind,
        width: 1200.,
        offset: 2500.,
    }
    .apply(&mut p, 0)
    .unwrap()
    .unwrap();
    (p, id)
}
#[test]
fn moving_panels_match_rays_walk_and_door_sweeps() {
    for style in [
        DoorStyle::Hinged,
        DoorStyle::Double,
        DoorStyle::Sliding,
        DoorStyle::Folding,
    ] {
        for right in [true, false] {
            for flip in [true, false] {
                for open in [0, 30, 100] {
                    let (p, id) = example(OpeningKind::Door);
                    let settings = Joinery {
                        style,
                        right,
                        open,
                        ..Default::default()
                    };
                    let p = p
                        .preview(0, &[Command::Fit { id, settings, flip }])
                        .unwrap();
                    let l = &p.levels[0];
                    let (w, o) = l.opening(id).unwrap();
                    let leaves = o.leaves(w);
                    if style == DoorStyle::Folding {
                        let [_, joint] = leaves[0].panel();
                        let [next, end] = leaves[1].panel();
                        assert!(joint.distance(next) < 1e-6 && end.y.abs() < 1e-6);
                    }
                    let scene = Scene::build(&p, 0);
                    for [from, to] in leaves.iter().map(Leaf::panel) {
                        let middle = from.lerp(to, 0.5);
                        let normal = (to - from).normalize().perp();
                        // Shoot from the gap between the folded panels. At
                        // 100 mm the other panel can occlude the target.
                        let origin = xyz(middle + normal * 30., 1300.);
                        let ray = xyz(-normal * 1000., 0.);
                        assert!(
                            scene.parts.iter().any(|part| {
                                part.id == id
                                    && part
                                        .intersect(origin, ray)
                                        .is_some_and(|t| (0.007..0.012).contains(&t))
                            }),
                            "{style:?} {right} {flip} {open} {middle}"
                        );
                        assert!(!can_walk(l, middle, 160.));
                    }
                    let start = pt(2500., -1800.);
                    let end = walk(l, start, pt(0., 3600.));
                    if open == 100 {
                        assert!(end.y > 1799., "{style:?} {flip} {right} {end}");
                    }
                    if open == 0 {
                        assert!(end.y < 0.);
                        let eye = Vec3::new(2.5, 1.2, -1.);
                        assert!(
                            scene
                                .parts
                                .iter()
                                .any(|p| p.id == id && p.intersect(eye, Vec3::Z).is_some())
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn panel_count_finish_price_and_history_survive_a_round_trip() {
    let (p, id) = example(OpeningKind::Window);
    let mut h = History::new(p.clone());
    let settings = Joinery {
        columns: 4,
        rows: 3,
        price: 478.50,
        ..Default::default()
    };
    h.execute(
        0,
        Command::Fit {
            id,
            settings,
            flip: false,
        },
    )
    .unwrap();
    h.execute(
        0,
        Command::Paint {
            id,
            color: [30, 44, 52],
        },
    )
    .unwrap();
    let current = h.project();
    let scene = Scene::build(current, 0);
    let frame = scene
        .parts
        .iter()
        .find(|f| f.id == id && !f.role.is_glass())
        .unwrap();
    assert_eq!(frame.surface.color, [30, 44, 52]);
    // Two jambs, head, sill, three mullions and two transoms.
    assert_eq!(frame.triangle_count(), 9 * 12);
    assert_eq!(current.estimate().furniture, 478.50);
    assert!(exchange::shopping(current).contains("478.50,Opening,"));
    assert_eq!(
        &storage::decode(Cursor::new(storage::bytes(current).unwrap())).unwrap(),
        current
    );
    assert!(h.undo() && h.undo());
    assert_eq!(h.project(), &p);
    assert!(h.redo() && h.redo());
    let rev = h.revision();
    for settings in [
        Joinery {
            rows: 0,
            ..Default::default()
        },
        Joinery {
            open: 110,
            ..Default::default()
        },
        Joinery {
            style: DoorStyle::Sliding,
            ..Default::default()
        },
        Joinery {
            price: -0.1,
            ..Default::default()
        },
    ] {
        assert!(
            h.execute(
                0,
                Command::Fit {
                    id,
                    settings,
                    flip: false
                }
            )
            .is_err()
        );
    }
    assert_eq!(rev, h.revision());
}

#[test]
fn door_clearance_tests_the_entire_sweep_on_the_correct_face_and_above_the_sill() {
    let (mut p, id) = example(OpeningKind::Door);
    let mut item = make("stool", 70, pt(2300., 650.)).unwrap();
    item.width = 80.;
    item.depth = 80.;
    let blocked = |p: &Project, i: &Item| {
        collisions(&p.levels[0], i)
            .iter()
            .any(|s| s == &format!("Blocks door {id}"))
    };
    assert!(blocked(&p, &item));
    p.levels[0].walls[0].openings[0].joinery.open = 0;
    assert!(blocked(&p, &item));
    p.levels[0].walls[0].openings[0].flip = true;
    assert!(!blocked(&p, &item));
    item.pos.y = -650.;
    assert!(blocked(&p, &item));
    p.levels[0].walls[0].openings[0].sill = 500.;
    item.height = 430.;
    assert!(!blocked(&p, &item));
    item.elevation = 180.;
    assert!(blocked(&p, &item));
}

#[test]
fn full_height_glass_blocks_walk_and_a_passage_stays_open() {
    let (mut p, _) = example(OpeningKind::Window);
    let opening = &mut p.levels[0].walls[0].openings[0];
    opening.sill = 0.;
    opening.height = 2100.;
    assert!(!can_walk(&p.levels[0], pt(2500., 0.), 160.));
    p.levels[0].walls[0].openings[0].kind = OpeningKind::Passage;
    assert!(can_walk(&p.levels[0], pt(2500., 0.), 160.));
}

#[test]
fn convert_preserves_the_lintel_finish_cost_and_wall_link() {
    let (mut p, id) = example(OpeningKind::Door);
    let frame = &mut p.levels[0].walls[0].openings[0];
    frame.joinery.style = DoorStyle::Folding;
    frame.joinery.price = 210.;
    frame.finish_mut().color = [10, 20, 30];
    frame.convert(OpeningKind::Window);
    assert_eq!((frame.sill, frame.height), (850., 1250.));
    assert_eq!(frame.joinery.style, DoorStyle::Hinged);
    frame.convert(OpeningKind::Passage);
    assert_eq!((frame.sill, frame.height), (0., 2100.));
    assert_eq!(frame.finish_mut().color, [10, 20, 30]);
    assert_eq!(frame.joinery.price, 210.);
    assert!(p.levels[0].opening(id).unwrap().1.walkable());
    p.validate().unwrap();
}

#[test]
fn a_fanlight_and_door_share_the_same_run_without_losing_the_lintel() {
    let (mut p, id) = example(OpeningKind::Door);
    let mut glass = Opening::new(p.id(), OpeningKind::Window, 2500.);
    glass.width = 900.;
    glass.sill = 2190.;
    glass.height = 280.;
    let wall = &mut p.levels[0].walls[0];
    wall.height = 2700.;
    wall.end_height = 2700.;
    wall.openings.insert(0, glass);
    let area = 5. * 2.7 - 1.2 * 2.1 - 0.9 * 0.28;
    let cells = wall_cells(wall);
    let spans: Vec<_> = cells
        .iter()
        .filter(|c| c.left < 2500. && c.right > 2500.)
        .map(|c| (c.bottom, c.top[0]))
        .collect();
    assert_eq!(spans, [(2100., 2190.), (2470., 2700.)]);
    wall.openings.reverse();
    assert_eq!(cells, wall_cells(wall));
    p.validate().unwrap();
    assert!((p.estimate().walls - 2. * area).abs() < 1e-8);
    assert!(p.levels[0].opening(id).is_some());
    let saved = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    assert_eq!(p, saved);
    p.levels[0].walls[0].openings[1].sill = 2000.;
    assert!(p.validate().unwrap_err().contains("overlap"));
}

#[test]
fn a_gable_or_ramp_can_taper_all_the_way_to_the_ground_at_either_end() {
    let mut p = Project::blank();
    p.add_wall(0, Point::ZERO, pt(3000., 0.));
    for (a, b) in [(0., 1700.), (1700., 0.)] {
        let w = &mut p.levels[0].walls[0];
        w.height = a;
        w.end_height = b;
        w.validate().unwrap();
        assert_eq!(wall_cells(w)[0].top, [a, b]);
        assert!((p.estimate().walls - 5.1).abs() < 1e-8);
        let mesh = Scene::build(&p, 0);
        assert!(mesh.triangles() > 0);
        assert!(
            mesh.parts
                .iter()
                .flat_map(|p| &p.vertices)
                .all(|v| v.normal.is_finite() && v.position.is_finite())
        );
    }
    let wall = &mut p.levels[0].walls[0];
    wall.height = 0.;
    assert!(wall.validate().is_err());
    wall.height = -0.1;
    wall.end_height = 3000.;
    assert!(wall.validate().is_err());
}
