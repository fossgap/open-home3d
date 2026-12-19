use home_model::{exchange::*, scene::*, *};
use std::io::Cursor;

fn court() -> Project {
    let mut p = Project::blank();
    let id = Command::AddFloor {
        name: "Courtyard".into(),
        points: rectangle(pt(4000., 3000.), pt(8000., 6000.), 0.).to_vec(),
    }
    .apply(&mut p, 0)
    .unwrap()
    .unwrap();
    // Same winding as the outer path, as can happen with keyboard insertion.
    let cmd = Command::CutFloor {
        id,
        points: rectangle(pt(4000., 3000.), pt(4000., 3000.), 0.).to_vec(),
    };
    p.levels[0].rooms[0].ceiling = Some(Surface::new([221; 3], Finish::Matte));
    p.preview(0, &[cmd]).unwrap()
}

#[test]
fn plans_ceilings_estimates_and_navigation_leave_the_courtyard_empty() {
    let mut p = court();
    let r = &p.levels[0].rooms[0];
    assert_eq!(r.area(), 36.);
    assert_eq!(p.levels[0].area(), 36.);
    assert_eq!((p.estimate().floors, p.estimate().ceilings), (36., 36.));
    let center = r.center();
    assert!(!r.contains(center));
    for (x, clear) in [
        (4000., false),
        (6000., false),
        (6159., false),
        (6161., true),
    ] {
        assert_eq!(can_walk(&p.levels[0], pt(x, 3000.), 160.), clear);
    }
    let start = visit_start(&p.levels[0]).0;
    assert!(r.contains(start));
    assert!(can_walk(&p.levels[0], start, 160.));
    let (verts, indices) = r.triangles().unwrap();
    let area = indices
        .chunks_exact(3)
        .map(|t| {
            signed_area(&[
                verts[t[0] as usize],
                verts[t[1] as usize],
                verts[t[2] as usize],
            ])
            .abs()
        })
        .sum::<f64>();
    assert_eq!(area, 36e6);
    let s = Scene::build(&p, 0);
    for dy in [glam::Vec3::Y, glam::Vec3::NEG_Y] {
        assert!(
            s.parts
                .iter()
                .all(|part| part.intersect(xyz(center, 1234.), dy).is_none())
        );
        assert!(
            s.parts
                .iter()
                .any(|part| part.intersect(xyz(pt(1000., 1500.), 1234.), dy).is_some())
        );
    }
    let d = Drawing::new(&p, 0, Paper::default()).unwrap();
    assert!(d.svg().contains("fill-rule=\"evenodd\""));
    let scan = d.raster(1800).unwrap();
    let pixel = |pos| {
        let v = d.point(pos) * (1800. / d.page.x);
        scan.get_pixel(v.x as u32, v.y as u32).0
    };
    assert_eq!(pixel(center), [255; 4]);
    assert_ne!(pixel(pt(1300., 800.)), [255; 4]);
    p.levels[0].rooms[0].floor_hidden = true;
    assert_eq!(p.levels[0].area(), 0.);
    assert_eq!((p.estimate().floors, p.estimate().ceilings), (0., 36.));
    assert!(
        Scene::build(&p, 0)
            .parts
            .iter()
            .all(|part| part.role == Role::Ceiling)
    );
}

#[test]
fn courtyard_moves_with_the_outline_and_survives_clipboard_rotation_and_reload() {
    let mut p = court();
    let room = &p.levels[0].rooms[0];
    let id = room.id;
    let clip = Clipboard::copy(&p, 0, &[id]).unwrap();
    let moved = pt(12000., 0.);
    let other = clip.paste(&mut p, 0, moved).unwrap()[0];
    p.rotate_selection(0, &[other], 90.).unwrap();
    p.move_selection(0, &[other], pt(100., 50.)).unwrap();
    assert_eq!(p.levels[0].area(), 72.);
    let copy = p.levels[0].room(other).unwrap();
    assert_eq!(copy.voids.len(), 1);
    let (a, b) = bounds(copy.voids[0].iter().copied()).unwrap();
    assert_eq!(b - a, pt(3000., 4000.));
    assert_eq!((a + b) * 0.5, pt(16100., 3050.));
    assert_eq!(
        storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap(),
        p
    );
}

#[test]
fn reject_touches_crossings_and_nested_cuts_and_keep_the_assistant_off_the_void() {
    let mut p = court();
    let id = p.levels[0].rooms[0].id;
    for center in [
        pt(200., 500.),
        pt(3000., 2000.),
        pt(1850., 1560.),
        pt(8200., 1000.),
    ] {
        let c = Command::CutFloor {
            id,
            points: rectangle(center, pt(400., 400.), 0.).to_vec(),
        };
        assert!(p.preview(0, &[c]).is_err());
    }
    let chair = p.add_item(0, "stool", pt(1000., 2700.)).unwrap();
    let after = p
        .preview(
            0,
            &[Command::Move {
                id: chair,
                delta: pt(2800., 0.),
            }],
        )
        .unwrap();
    assert!(assistant::check_placement(&p, &after, 0).is_err());
    for variant in 0..5 {
        let cmds = assistant::suggest(&p, 0, "Add a plant", variant, Some(id)).unwrap();
        let q = p.preview(0, &cmds).unwrap();
        let plant = q.levels[0].items.last().unwrap();
        assert!(
            plant
                .points()
                .iter()
                .all(|q| p.levels[0].rooms[0].contains(*q))
        );
    }
}

#[test]
fn separate_rooms_cover_a_terrace_opening_but_leave_the_uncovered_moat_blocked() {
    let mut p = court();
    let center = pt(4000., 3000.);
    Command::AddFloor {
        name: "Garden room".into(),
        points: rectangle(center, pt(3000., 2000.), 0.).to_vec(),
    }
    .apply(&mut p, 0)
    .unwrap();
    let l = &p.levels[0];
    assert!(can_walk(l, center, 160.));
    assert!(can_walk(l, pt(2661., 3000.), 160.));
    assert!(!can_walk(l, pt(2659., 3000.), 160.));
    assert!(!can_walk(l, pt(2250., 3000.), 160.));
    assert!(can_walk(l, pt(1800., 3000.), 160.));
    let mut stool = make("stool", 50_000, center).unwrap();
    assert!(collisions(l, &stool).is_empty());
    stool.pos.x = 2550.;
    assert!(
        collisions(l, &stool)
            .iter()
            .any(|w| w == "Crosses a floor cutout")
    );
    p.levels[0].rooms[1].floor_hidden = true;
    assert!(!can_walk(&p.levels[0], center, 160.));
    p.levels[0].rooms[1].floor_hidden = false;
    // Fill the complete gap with a separate floor. No edge is left to block
    // movement at the outline of the first room.
    p.levels[0].rooms[1].points = p.levels[0].rooms[0].voids[0].clone();
    assert!(can_walk(&p.levels[0], pt(2000., 3000.), 160.));
    let to = walk(&p.levels[0], pt(1800., 3000.), pt(4600., 0.));
    assert!(to.distance(pt(6400., 3000.)) < 0.01);
}
