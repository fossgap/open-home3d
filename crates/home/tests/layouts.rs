use home_model::*;
use std::io::Cursor;

fn furnish(p: &mut Project, kind: &str, x: f64, y: f64) -> Id {
    let id = p.id();
    p.levels[0].items.push(make(kind, id, pt(x, y)).unwrap());
    id
}

fn start() -> (Project, Id, Id, Id) {
    let mut p = Project::prototype();
    let room = p.levels[0]
        .rooms
        .iter()
        .find(|r| r.name == "Living room")
        .unwrap()
        .id;
    let sofa = furnish(&mut p, "sofa", 2040., 850.);
    let table = furnish(&mut p, "coffee", 1980., 2000.);
    furnish(&mut p, "bed", 5680., 1500.);
    p.group(0, &[sofa, table], true).unwrap();
    p.save_layout(0, room, "Conversation").unwrap();
    (p, room, sofa, table)
}

#[test]
fn commands_preserve_furniture_ids_and_other_rooms_and_can_leave_finishes_alone() {
    let (p, r, sofa, _) = start();
    let command =
        |body: &str| serde_json::from_str::<Command>(&body.replace("$id", &r.to_string())).unwrap();
    let save = command(r#"{"op":"save_layout","id":$id,"name":"Reading"}"#);
    let restore = command(r#"{"op":"restore_layout","id":$id,"name":"Conversation"}"#);
    let moved = p
        .preview(
            0,
            &[
                Command::Move {
                    id: sofa,
                    delta: pt(-200., 50.),
                },
                Command::Paint {
                    id: r,
                    color: [12, 156, 181],
                },
                save,
            ],
        )
        .unwrap();
    let mut h = History::new(moved.clone());
    h.execute(0, restore).unwrap();
    let l = &h.project().levels[0];
    assert_eq!(l.items, p.levels[0].items);
    assert_eq!(l.room(r).unwrap().surface.color, [12, 156, 181]);
    assert!(h.undo());
    assert_eq!(h.project(), &moved);
    assert!(h.redo());
    let archive = storage::bytes(h.project()).unwrap();
    let q = storage::decode(Cursor::new(archive)).unwrap();
    let q = q.with_layout(0, r, "Conversation", true).unwrap();
    assert_eq!(
        q.levels[0].room(r).unwrap().surface,
        p.levels[0].room(r).unwrap().surface
    );
    let q = q.with_layout(0, r, "Reading", true).unwrap();
    assert_eq!(q, moved);
}

#[test]
fn locks_external_groups_and_adjacent_rooms_are_protected() {
    let (mut p, r, _, _) = start();
    p.levels[0].items[0].locked = true;
    p.levels[0].items[1].angle = 75.;
    assert!(p.with_layout(0, r, "Conversation", true).is_err());
    p.levels[0].items[1].angle = 0.;
    let fixed = furnish(&mut p, "plant", 320., 380.);
    p.levels[0].items.last_mut().unwrap().locked = true;
    let post = furnish(&mut p, "pillar", 3250., 2550.);
    furnish(&mut p, "lamp", 2700., 2540.);
    let q = p.with_layout(0, r, "Conversation", true).unwrap();
    assert_eq!(q.levels[0].items.len(), 5);
    for id in [fixed, post] {
        assert_eq!(q.levels[0].item(id), p.levels[0].item(id));
    }
    p.levels[0].items[1].pos = pt(5580., 2000.);
    assert!(
        p.with_layout(0, r, "Conversation", true)
            .unwrap_err()
            .contains("group")
    );
    p.levels[0].items[1].group = None;
    assert!(
        p.with_layout(0, r, "Conversation", false)
            .unwrap_err()
            .contains("another room")
    );
    p.levels[0].items[1].pos = pt(2080., 2000.);
    p.levels[0].layers[1].locked = true;
    assert!(p.with_layout(0, r, "Conversation", false).is_err());
    p.levels[0].layers[1].locked = false;
    p.levels[0].layers[0].locked = true;
    assert!(p.with_layout(0, r, "Conversation", true).is_err());
}

#[test]
fn inactive_layouts_keep_assets_move_and_turn_with_copied_rooms() {
    let (mut p, r, sofa, table) = start();
    let texture = p
        .asset(
            exchange::png(&image::RgbaImage::new(16, 16)).unwrap(),
            "finish.png".into(),
            "image/png",
            "Anna",
            "Owned",
        )
        .unwrap();
    p.levels[0].items[1].surface.texture = Some(texture.clone());
    p.save_layout(0, r, "Stone").unwrap();
    p.levels[0].items.retain(|i| i.id != sofa && i.id != table);
    assert_eq!(p.remove_unused_assets(), 0);
    let clip = Clipboard::copy(&p, 0, &[r]).unwrap();
    let delta = pt(10000., 420.);
    let selected = clip.paste(&mut p, 0, delta).unwrap();
    let copied = selected
        .iter()
        .copied()
        .find(|&id| p.levels[0].room(id).is_some())
        .unwrap();
    let center = p.levels[0].room(copied).unwrap().center();
    p.rotate_selection(0, &selected, 90.).unwrap();
    let q = p.with_layout(0, copied, "Stone", true).unwrap();
    let item = q.levels[0]
        .items
        .iter()
        .find(|i| i.kind == "coffee")
        .unwrap();
    assert_ne!(item.id, table);
    assert_eq!(item.surface.texture.as_ref(), Some(&texture));
    assert!(
        (item.pos - (center + rotate(pt(1980., 2000.) + delta - center, 90f64.to_radians())))
            .length()
            < 0.01
    );
    assert_eq!(item.angle, 90.);
    let q = q.with_layout(0, r, "Conversation", true).unwrap();
    assert!(q.levels[0].item(sofa).is_some());
    assert_eq!(q.levels[0].items.len(), 5);
    q.validate().unwrap();
    let mut new = Project::blank();
    new.import_floor(&p, 0, 3000.).unwrap();
    let other = new.levels[1]
        .rooms
        .iter()
        .find(|r| r.center().x > 9500.)
        .unwrap();
    let new = new.with_layout(1, other.id, "Stone", true).unwrap();
    assert_eq!(new.assets[&texture].credit, "Anna");
}

#[test]
fn inactive_candidates_reserve_ids_and_invalid_layouts_fail_atomically() {
    let (mut p, r, _, _) = start();
    let mut branch = p.clone();
    let new = furnish(&mut branch, "lamp", 3100., 1800.);
    let a = RoomLayout::capture(&branch.levels[0], r, "Night").unwrap();
    p.store_layout(0, r, a.clone()).unwrap();
    assert_ne!(furnish(&mut p, "lamp", 6000., 500.), new);
    let q = p.with_layout(0, r, "Night", true).unwrap();
    assert_eq!(q.levels[0].item(new).unwrap().pos, pt(3100., 1800.));
    let before = p.clone();
    assert!(p.save_layout(0, r, "  NIGHT  ").is_err());
    let mut corrupted = a;
    corrupted.name = "Attempt".into();
    corrupted.floor.texture = Some("missing".into());
    assert!(p.store_layout(0, r, corrupted).is_err());
    assert_eq!(p, before);
    let room = p.levels[0]
        .rooms
        .iter_mut()
        .find(|room| room.id == r)
        .unwrap();
    room.rename_layout("Night", "   Lamps  ").unwrap();
    assert_eq!(room.layouts[1].name, "Lamps");
    assert!(room.rename_layout("Conversation", "lamps").is_err());
}

#[test]
fn resizing_a_room_recentres_a_layout_without_scaling_furniture() {
    let (mut p, r, sofa, _) = start();
    let before = p.levels[0].item(sofa).unwrap().clone();
    p.move_wall(0, 8, pt(250., 0.), None).unwrap();
    let copy = p.with_layout(0, r, "Conversation", true).unwrap();
    let after = copy.levels[0].item(sofa).unwrap();
    assert_eq!(before.width, after.width);
    assert_eq!(before.depth, after.depth);
    assert!(after.pos.distance(before.pos + pt(125., 0.)) < 0.0001);
    let lamp = furnish(&mut p, "lamp", 350., 1840.);
    p.save_layout(0, r, "By the wall").unwrap();
    p.move_wall(0, 8, pt(-1000., 0.), None).unwrap();
    assert!(p.with_layout(0, r, "By the wall", false).is_err());
    assert_eq!(p.levels[0].item(lamp).unwrap().pos, pt(350., 1840.));
}
