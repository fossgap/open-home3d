use home_model::{estimate::Work, scene::Scene, *};
use std::io::Cursor;

fn house() -> (Project, Id, Id, [Id; 2]) {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(8000., 3000.)).unwrap();
    let divider = p.add_wall(0, pt(3000., 0.), pt(3000., 3000.));
    p.detect_rooms(0).unwrap();
    let l = &mut p.levels[0];
    l.rooms
        .sort_by(|a, b| a.center().x.total_cmp(&b.center().x));
    let rooms = [l.rooms[0].id, l.rooms[1].id];
    let wall = l.walls[0].id;
    (p, wall, divider, rooms)
}
fn paint(wall: Id, room: Id) -> Command {
    serde_json::from_str(&format!(r#"{{"op":"finish","id":{wall},"part":{{"room":{room}}},"finish":"brick","color":[158,82,50]}}"#)).unwrap()
}
fn brick() -> Surface {
    Surface::new([158, 82, 50], Finish::Brick)
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.00001, "Expected {b}, got {a}");
}

#[test]
fn continuous_wall_has_two_independent_rooms_and_one_exterior() {
    let (mut p, wall, divider, [left, right]) = house();
    let w = &mut p.levels[0].walls[0];
    w.height = 2500.;
    w.end_height = 3300.;
    let before = w.clone();
    p = p.preview(0, &[paint(wall, left)]).unwrap();
    let l = &p.levels[0];
    assert_eq!(l.walls[0], before);
    assert_eq!(
        l.surface_part(wall, SurfacePart::Room(left)),
        Some(&brick())
    );
    assert_eq!(
        l.surface_part(wall, SurfacePart::Room(right)),
        Some(&before.surface)
    );
    let spans = l.wall_runs();
    let spans = &spans[&wall];
    assert_eq!(spans.len(), 3);
    assert_eq!(
        spans[0],
        WallRun {
            room: None,
            side: WallSide::Left,
            from: 0.,
            to: 8000.
        }
    );
    assert_eq!(
        spans[1],
        WallRun {
            room: Some(left),
            side: WallSide::Right,
            from: 0.,
            to: 3000.
        }
    );
    assert_eq!(spans[2].room, Some(right));
    let key = Work::Wall.key(&brick());
    let check = |p: &Project, width: f64| {
        let scene = Scene::build(p, 0);
        let mesh = scene.parts.iter().find(|p| p.surface == brick()).unwrap();
        assert_eq!(mesh.id, wall);
        let (min, max) = mesh.bounds();
        close(min.x as f64, -0.06);
        close(max.x as f64, width);
        close(min.z as f64, 0.06);
        close(max.z as f64, 0.06);
        let e = p.estimate();
        close(e.materials[&key].area, width * (2.5 + 0.05 * width));
        assert_eq!(e.materials[&key].uses[0].room, Some(left));
    };
    check(&p, 3.);
    p.move_wall(0, divider, pt(600., 0.), None).unwrap();
    check(&p, 3.6);
    let p = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    check(&p, 3.6);
    let mut outside = p.clone();
    outside.levels[0]
        .apply_finish(
            wall,
            Some(WallSide::Left),
            Surface::new([32; 3], Finish::Plaster),
        )
        .unwrap();
    check(&outside, 3.6);
    outside.levels[0]
        .apply_finish(wall, Some(WallSide::Right), before.surface)
        .unwrap();
    assert!(
        outside.levels[0]
            .room(left)
            .unwrap()
            .wall_finishes
            .is_empty()
    );
    assert!(!outside.estimate().materials.contains_key(&key));
}

#[test]
fn intersecting_cut_is_deducted_once_per_side_and_exterior_gaps_are_separate() {
    let (mut p, wall, _, [left, _]) = house();
    let mut door = Opening::new(p.id(), OpeningKind::Door, 3100.);
    door.width = 1000.;
    door.height = 2000.;
    let w = &mut p.levels[0].walls[0];
    w.openings.push(door);
    w.b.x += 500.;
    p.detect_rooms(0).unwrap();
    p.pricing.outside = false;
    let q = p.preview(0, &[paint(wall, left)]).unwrap();
    let e = q.estimate();
    close(e.materials[&Work::Wall.key(&brick())].area, 3. * 2.65 - 0.8);
    close(e.walls, (8. + 3.) * 2. * 2.65 + 3. * 2. * 2.65 - 2.);
    close(p.estimate().walls, e.walls);
    let mut q = q;
    q.pricing.outside = true;
    close(
        q.estimate().walls,
        e.walls + ((8. + 3.) * 2. + 1.) * 2.65 - 2.,
    );
}

#[test]
fn finish_targets_require_matching_editable_surfaces_and_respect_textures() {
    let (mut p, w, _, [a, b]) = house();
    for (id, part) in [
        (a, SurfacePart::Left),
        (a, SurfacePart::Right),
        (w, SurfacePart::Ceiling),
        (a, SurfacePart::Room(b)),
        (w, SurfacePart::Room(w)),
    ] {
        assert!(
            p.preview(
                0,
                &[Command::Finish {
                    id,
                    part,
                    finish: Some(Finish::Tile),
                    color: [42; 3]
                }]
            )
            .is_err()
        );
    }
    let ceiling = Command::Finish {
        id: a,
        part: SurfacePart::Ceiling,
        finish: Some(Finish::Concrete),
        color: [42; 3],
    };
    let q = p.preview(0, std::slice::from_ref(&ceiling)).unwrap();
    assert_eq!(
        q.levels[0]
            .room(a)
            .unwrap()
            .ceiling
            .as_ref()
            .unwrap()
            .finish,
        Finish::Concrete
    );
    p.levels[0].rooms[0].ceiling = None;
    assert!(p.preview(0, &[ceiling]).is_err());
    let tex = p
        .asset(
            exchange::png(&image::RgbaImage::new(8, 8)).unwrap(),
            "cloth".into(),
            "image/png",
            "Test",
            "CC0",
        )
        .unwrap();
    let mut s = Surface::new([100; 3], Finish::Linen);
    s.texture = Some(tex.clone());
    s.repeat = Some([100., 200.]);
    p.levels[0].finish_in_room(w, a, s.clone()).unwrap();
    p.save_layout(0, a, "Fabric").unwrap();
    p = p.preview(0, &[paint(w, a)]).unwrap();
    assert_eq!(p.remove_unused_assets(), 0);
    p.levels[0].walls[0].locked = true;
    assert!(p.with_layout(0, a, "Fabric", true).is_err());
    assert!(p.preview(0, &[paint(w, b)]).is_err());
    p.levels[0].walls[0].locked = false;
    let clipboard = Clipboard::copy(&p, 0, &[a]).unwrap();
    let mut dst = Project::example();
    clipboard.paste(&mut dst, 0, pt(24000., 0.)).unwrap();
    assert!(dst.assets.contains_key(&tex));
    let r = dst.levels[0]
        .rooms
        .iter()
        .find(|r| !r.layouts.is_empty())
        .unwrap();
    let room = r.id;
    let new_wall = *r.wall_finishes.keys().next().unwrap();
    assert_ne!(w, new_wall);
    assert_eq!(r.wall_finishes[&new_wall], brick());
    dst = dst.with_layout(0, room, "Fabric", true).unwrap();
    assert_eq!(
        dst.levels[0].surface_part(new_wall, SurfacePart::Room(room)),
        Some(&s)
    );
    let tint = Command::Finish {
        id: new_wall,
        part: SurfacePart::Room(room),
        finish: None,
        color: [5; 3],
    };
    dst = dst.preview(0, &[tint]).unwrap();
    s.color = [5; 3];
    assert_eq!(
        dst.levels[0].surface_part(new_wall, SurfacePart::Room(room)),
        Some(&s)
    );
}
