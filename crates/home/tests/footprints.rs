use home_model::*;

fn oval(id: Id, size: Point, angle: f64) -> Item {
    let mut i = make("oval", id, pt(123., -321.)).unwrap();
    i.width = size.x;
    i.depth = size.y;
    i.angle = angle;
    i
}

fn extreme(item: &Item, normal: Point) -> Point {
    let axes = pt(item.width, item.depth) * 0.5;
    let local = rotate(normal, -item.angle.to_radians());
    rotate((local * axes).normalize() * axes, item.angle.to_radians())
}

#[test]
fn a_visitor_can_round_both_ends_of_a_rotated_oval() {
    let i = oval(2, pt(2000., 800.), 37.);
    let mut p = Project::blank();
    p.levels[0].items.push(i.clone());
    for k in 0..96 {
        let n = Point::from_angle(std::f64::consts::TAU * k as f64 / 96.);
        let edge = i.pos + extreme(&i, n);
        assert!(i.contains(edge - n * 0.1));
        assert!(!i.contains(edge + n * 0.1));
        assert!(!can_walk(&p.levels[0], edge + n * 159., 160.));
        assert!(can_walk(&p.levels[0], edge + n * 161., 160.));
        let mut book = make("books", 3, edge).unwrap();
        book.width = 100.;
        book.depth = 150.;
        book.angle = n.to_angle().to_degrees();
        for (gap, expected) in [(0., false), (1., false), (-1., true)] {
            book.pos = edge + n * (50. + gap);
            assert_eq!(i.overlaps_item(&book), expected);
            assert_eq!(book.overlaps_item(&i), expected);
        }
    }
}

#[test]
fn contact_is_symmetric_for_rotated_and_resized_ellipses() {
    let a = oval(10, pt(2400., 560.), 27.);
    for size in [pt(225., 225.), pt(300., 850.), pt(700., 3200.)] {
        for turn in 0..12 {
            let mut b = oval(11, size, turn as f64 * 15. - 7.);
            for k in 0..24 {
                let n = Point::from_angle(std::f64::consts::TAU * k as f64 / 24.);
                let tangent = a.pos + extreme(&a, n) + extreme(&b, n);
                for (gap, expected) in [(0., false), (0.25, false), (-0.25, true)] {
                    b.pos = tangent + n * gap;
                    assert_eq!(a.overlaps_item(&b), expected, "{size} {turn} {k} {gap}");
                    assert_eq!(b.overlaps_item(&a), expected, "{size} {turn} {k} {gap}");
                }
            }
        }
    }
}

#[test]
fn voids_in_corner_furniture_are_free_but_do_not_support_objects() {
    for (name, empty_x, solid_x) in [
        ("corner-desk", 0.23, -0.28),
        ("corner-unit", 0.32, -0.26),
        ("corner-sofa", -0.18, 0.28),
    ] {
        let mut i = make(name, 2, pt(3000., 4000.)).unwrap();
        i.width = 2400.;
        i.depth = 1800.;
        i.angle = -58.;
        let mut p = Project::blank();
        p.levels[0].items.push(i.clone());
        let points = i.footprint();
        for (x, solid) in [(empty_x, false), (solid_x, true)] {
            let q = i.pos + rotate(pt(i.width * x, i.depth * 0.32), i.angle.to_radians());
            let mut v = make("vase", 3, q).unwrap();
            v.width = 75.;
            v.depth = 100.;
            assert_eq!(i.contains(q), solid);
            assert_eq!(inside(q, &points), solid);
            assert_eq!(i.overlaps_item(&v), solid);
            assert_eq!(v.overlaps_item(&i), solid);
            assert_eq!(can_walk(&p.levels[0], q, 160.), !solid);
            assert_eq!(i.supports(&v), solid && i.has_work_surface());
        }
    }
}

#[test]
fn a_thin_object_between_old_swing_samples_still_blocks_the_door() {
    let mut p = Project::blank();
    p.add_wall(0, Point::ZERO, pt(6000., 0.));
    let w = &mut p.levels[0].walls[0];
    let mut door = Opening::new(4, OpeningKind::Door, 3000.);
    door.width = 3000.;
    let leaf = door.leaves(w)[0];
    let [a, b] = leaf.at(1. / 32.);
    let mut chair = make("chair", 5, a.lerp(b, 0.93)).unwrap();
    chair.width = 10.;
    chair.depth = 10.;
    assert!(leaf.obstructed(&chair.points()));
    w.openings.push(door);
    assert_eq!(collisions(&p.levels[0], &chair), ["Blocks door 4"]);
    chair.pos = a + (b - a) * 1.03;
    assert!(collisions(&p.levels[0], &chair).is_empty());
    p.levels[0].walls[0].openings[0].convert(OpeningKind::Passage);
    chair.pos = pt(3000., 0.);
    assert_eq!(collisions(&p.levels[0], &chair), ["Blocks passage 4"]);
    p.levels[0].walls[0].openings[0].convert(OpeningKind::Window);
    chair.elevation = 1200.;
    assert_eq!(collisions(&p.levels[0], &chair), ["Touches window 4"]);
}

#[test]
fn the_low_end_of_a_sloping_wall_does_not_hit_an_elevated_piece() {
    let mut p = Project::blank();
    let id = p.add_wall(0, Point::ZERO, pt(4000., 0.));
    let w = &mut p.levels[0].walls[0];
    w.height = 1000.;
    w.end_height = 3000.;
    let mut i = make("bookcase", 4, pt(1000., 0.)).unwrap();
    i.elevation = 1650.;
    i.width = 600.;
    assert!(collisions(&p.levels[0], &i).is_empty());
    i.pos.x += 1.;
    assert_eq!(collisions(&p.levels[0], &i), [format!("Touches wall {id}")]);
}

#[test]
fn the_entrance_belongs_to_the_room_at_the_doorway() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(8000., 3000.)).unwrap();
    p.add_wall(0, pt(3000., 0.), pt(3000., 3000.));
    p.detect_rooms(0).unwrap();
    let level = &mut p.levels[0];
    level
        .rooms
        .sort_by(|a, b| a.center().x.total_cmp(&b.center().x));
    let w = &mut level.walls[0];
    w.openings.push(Opening::new(90, OpeningKind::Door, 5100.));
    let jamb = w.point(5100.);
    let (p, heading) = visit_start(level);
    assert!(inside(p, &level.rooms[1].points));
    assert!((p.x - jamb.x).abs() < 0.01 && p.y > jamb.y && p.y < jamb.y + 1400.);
    assert!(heading.cos() < -0.75);
}

#[test]
fn the_visitor_steps_over_a_low_sill_and_clears_the_sloped_portion_only() {
    let mut p = Project::blank();
    p.add_wall(0, Point::ZERO, pt(4000., 0.));
    let w = &mut p.levels[0].walls[0];
    w.height = 10.;
    w.end_height = 60.;
    assert!(can_walk(&p.levels[0], pt(1839., 0.), 160.));
    assert!(!can_walk(&p.levels[0], pt(1845., 0.), 160.));
    let w = &mut p.levels[0].walls[0];
    w.height = 2600.;
    w.end_height = 2600.;
    let mut pass = Opening::new(4, OpeningKind::Passage, 2000.);
    pass.sill = 35.;
    w.openings.push(pass);
    assert!(can_walk(&p.levels[0], pt(2000., 0.), 160.));
    p.levels[0].walls[0].openings[0].sill = 38.;
    assert!(!can_walk(&p.levels[0], pt(2000., 0.), 160.));
}
