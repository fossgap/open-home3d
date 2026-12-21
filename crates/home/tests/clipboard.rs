use home_model::*;

fn row() -> Project {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(12360., 3120.)).unwrap();
    for x in [4120., 8240.] {
        p.add_wall(0, pt(x, 0.), pt(x, 3120.));
    }
    p.detect_rooms(0).unwrap();
    for slot in 0..3 {
        let id = p.id();
        let mut opening = Opening::new(id, OpeningKind::Window, 2060. + 4120. * slot as f64);
        opening.width = 1000. + 100. * slot as f64;
        p.levels[0].walls[0].openings.push(opening);
    }
    p.levels[0].walls[0].end_height = 3200.;
    for r in &mut p.levels[0].rooms {
        r.name = format!("Room {}", (r.center().x / 4120.) as usize + 1);
    }
    p.validate().unwrap();
    p
}

fn texture(p: &mut Project, n: u8) -> String {
    let pixels = image::RgbaImage::from_pixel(8, 8, image::Rgba([n, 77, 122, 255]));
    p.asset(
        exchange::png(&pixels).unwrap(),
        format!("finish-{n}.png"),
        "image/png",
        "Test",
        "CC0",
    )
    .unwrap()
}

#[test]
fn disconnected_rooms_clip_continuous_sloping_walls_and_exclude_the_intervening_window() {
    let p = row();
    let ids = p.levels[0]
        .rooms
        .iter()
        .filter(|r| r.name != "Room 2")
        .map(|r| r.id)
        .collect::<Vec<_>>();
    let clip = Clipboard::copy(&p, 0, &ids).unwrap();
    let mut q = Project::blank();
    assert_eq!(clip.suggested_offset(&q.levels[0]), Point::ZERO);
    let selected = clip.paste(&mut q, 0, pt(800., 700.)).unwrap();
    assert_eq!(selected.len(), 10);
    let l = &q.levels[0];
    assert_eq!(l.walls.len(), 8);
    assert_eq!(l.rooms.len(), 2);
    assert!(
        l.rooms
            .iter()
            .all(|r| r.name != "Room 2" && (r.area() - 12.).abs() < 1e-6)
    );
    let windows = l.walls.iter().flat_map(|w| &w.openings).collect::<Vec<_>>();
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].width, 1000.);
    assert_eq!(windows[1].width, 1200.);
    assert!(windows.iter().all(|o| o.offset == 2060.));
    let last = l
        .walls
        .iter()
        .find(|w| w.a == pt(9040., 700.) && !w.openings.is_empty())
        .unwrap();
    assert_eq!(last.end_height, 3200.);
    assert_eq!(last.height, p.levels[0].walls[0].height_at(8240.));
    let middle = p.levels[0]
        .rooms
        .iter()
        .find(|r| r.name == "Room 2")
        .unwrap()
        .id;
    let clip = Clipboard::copy(&p, 0, &[ids[0], middle]).unwrap();
    let mut q = Project::blank();
    clip.paste(&mut q, 0, Point::ZERO).unwrap();
    assert_eq!(q.levels[0].walls.len(), 5);
    assert_eq!(q.levels[0].rooms.len(), 2);
    assert_eq!(q.levels[0].walls[0].openings.len(), 2);
}

#[test]
fn capture_is_scoped_to_the_room_and_tracks_all_its_finishes_groups_and_dimensions() {
    let mut p = Project::prototype();
    let a = p.add_item(0, "sofa", pt(1500., 900.)).unwrap();
    let b = p.add_item(0, "chair", pt(4800., 900.)).unwrap();
    p.group(0, &[a, b], true).unwrap();
    p.add_item(0, "lamp", pt(5700., 1200.)).unwrap();
    let dimension = Command::Note {
        style: Default::default(),
        at: pt(100., 2300.),
        end: Some(pt(4000., 2300.)),
        text: "Clear".into(),
    };
    dimension.apply(&mut p, 0).unwrap();
    Command::Note {
        style: Default::default(),
        at: pt(200., 1200.),
        end: Some(pt(5000., 1200.)),
        text: "Across".into(),
    }
    .apply(&mut p, 0)
    .unwrap();
    let keys = (1..=6).map(|k| texture(&mut p, k)).collect::<Vec<_>>();
    let l = &mut p.levels[0];
    l.items[0].locked = true;
    l.items[0].surface.texture = Some(keys[0].clone());
    l.walls[0].surface.texture = Some(keys[1].clone());
    l.walls[6].openings[0].finish = Some(Surface {
        texture: Some(keys[2].clone()),
        ..Surface::new([10, 20, 30], Finish::Matte)
    });
    let r = l
        .rooms
        .iter_mut()
        .find(|r| r.name == "Living room")
        .unwrap();
    r.surface.texture = Some(keys[3].clone());
    r.ceiling.as_mut().unwrap().texture = Some(keys[4].clone());
    let id = r.id;
    p.validate().unwrap();
    let clip = Clipboard::copy(&p, 0, &[id]).unwrap();
    let mut q = Project::blank();
    let selected = clip.paste(&mut q, 0, Point::ZERO).unwrap();
    let l = &q.levels[0];
    assert_eq!(l.items.len(), 2);
    assert!(l.items.iter().all(|i| !i.locked));
    assert_eq!(l.items[0].group, l.items[1].group);
    assert!(l.items[0].group.is_some());
    assert_eq!(l.rooms[0].name, "Living room");
    assert_eq!(l.notes.len(), 1);
    assert_eq!(l.notes[0].text, "Clear");
    assert_eq!(l.walls.iter().flat_map(|w| &w.openings).count(), 1);
    assert_eq!(q.assets.len(), 5);
    assert!(!q.assets.contains_key(&keys[5]));
    assert_eq!(q.remove_unused_assets(), 0);
    q.move_selection(0, &selected, pt(150., 70.)).unwrap();
    let l = &q.levels[0];
    assert_eq!(l.items[1].pos, pt(4950., 970.));
    assert_eq!(l.notes[0].end, Some(pt(4150., 2370.)));
    assert_eq!(l.walls[0].a, pt(150., 70.));
    let orig = l.rooms[0].area();
    q.rotate_selection(0, &selected, 45.).unwrap();
    let l = &q.levels[0];
    assert_eq!(l.items[1].angle, 45.);
    assert!((l.rooms[0].area() - orig).abs() < 1e-6);
    q.delete_selection(0, &selected).unwrap();
    assert_eq!(q.levels[0].ids().count(), 1);
    assert_eq!(q.remove_unused_assets(), 5);
    p.levels[0].layers[1].hidden = true;
    p.levels[0].layers[2].hidden = true;
    let clip = Clipboard::copy(&p, 0, &[id]).unwrap();
    clip.paste(&mut q, 0, Point::ZERO).unwrap();
    assert!(!q.assets.contains_key(&keys[0]));
    assert!(q.levels[0].items.is_empty() && q.levels[0].notes.is_empty());
}

#[test]
fn fit_a_loose_opening_under_a_slope_between_existing_cuts_or_roll_back() {
    let mut p = Project::prototype();
    let wood = texture(&mut p, 5);
    let door = &mut p.levels[0].walls[6].openings[0];
    door.finish = Some(Surface {
        texture: Some(wood.clone()),
        ..Surface::new([90, 65, 41], Finish::Oak)
    });
    let id = door.id;
    let clip = Clipboard::copy(&p, 0, &[id]).unwrap();
    let mut q = Project::blank();
    let w = q.add_wall(0, pt(0., 5000.), Point::ZERO);
    let occupied = q.id();
    let wall = &mut q.levels[0].walls[0];
    wall.height = 1300.;
    wall.end_height = 3300.;
    wall.openings
        .push(Opening::new(occupied, OpeningKind::Door, 3500.));
    let other = q.add_wall(0, Point::ZERO, pt(700., 0.));
    let before = q.clone();
    assert!(clip.paste_on(&mut q, 0, Point::ZERO, Some(other)).is_err());
    assert_eq!(before, q);
    let keys = clip.paste_on(&mut q, 0, Point::ZERO, Some(w)).unwrap();
    let (_, o) = q.levels[0].opening(keys[0]).unwrap();
    assert!(o.joinery.right && o.flip);
    assert!(o.range().0 >= 2000. && o.range().1 <= 3050. || o.range().0 >= 3950.);
    assert_eq!(q.assets[&wood], p.assets[&wood]);
    q.validate().unwrap();
    q.levels[0].walls[0].locked = true;
    let prior = q.clone();
    assert!(clip.paste_on(&mut q, 0, Point::ZERO, Some(w)).is_err());
    assert_eq!(prior, q);
}

#[test]
fn duplicating_a_room_nudging_and_deleting_the_copy_are_independent_undo_steps() {
    let orig = Project::example();
    let base = orig.levels[0].clone();
    for r in &base.rooms {
        let clip = Clipboard::copy(&orig, 0, &[r.id]).unwrap();
        let shift = clip.suggested_offset(&base);
        let mut h = History::new(orig.clone());
        let keys = h.change("Paste", |p| clip.paste(p, 0, shift)).unwrap();
        let pasted = h.project().clone();
        assert_eq!(pasted.levels[0].rooms.len(), base.rooms.len() + 1);
        let twin = pasted.levels[0].room(keys[0]).unwrap();
        assert_eq!(twin.name, r.name);
        assert!(twin.center().distance(r.center() + shift) < 1e-6);
        h.change("Nudge", |p| p.move_selection(0, &keys, pt(10., 0.)))
            .unwrap();
        let moved = h.project().clone();
        assert!(
            (moved.levels[0].room(keys[0]).unwrap().center() - twin.center() - pt(10., 0.))
                .length()
                < 1e-6
        );
        h.change("Remove", |p| p.delete_selection(0, &keys))
            .unwrap();
        assert_eq!(h.project().levels[0], base);
        assert!(h.undo());
        assert_eq!(h.project(), &moved);
        assert!(h.undo());
        assert_eq!(h.project(), &pasted);
        assert!(h.undo());
        assert_eq!(h.project(), &orig);
        assert!(h.redo());
        assert_eq!(h.project(), &pasted);
    }
}

#[test]
fn locks_protect_joined_walls_groups_and_each_destination_layer() {
    let mut p = Project::prototype();
    p.levels[0].walls[1].locked = true;
    let a = p.add_item(0, "sofa", pt(2000., 1000.)).unwrap();
    let b = p.add_item(0, "chair", pt(2400., 2100.)).unwrap();
    p.group(0, &[a, b], true).unwrap();
    let clip = Clipboard::copy(&p, 0, &[a]).unwrap();
    p.levels[0].layers[1].locked = true;
    let prior = p.clone();
    assert!(clip.paste(&mut p, 0, Point::ZERO).is_err());
    assert!(p.move_selection(0, &[2, 8], pt(10., 0.)).is_err());
    assert_eq!(prior, p);
    p.levels[0].layers[1].locked = false;
    p.levels[0].items[1].locked = true;
    let prior = p.clone();
    assert!(Clipboard::cut(&mut p, 0, &[a]).is_err());
    assert_eq!(prior, p);
    p.levels[0].items[1].locked = false;
    let clip = Clipboard::cut(&mut p, 0, &[a]).unwrap();
    assert!(p.levels[0].items.is_empty());
    let ids = clip.paste(&mut p, 0, Point::ZERO).unwrap();
    assert_eq!(ids.len(), 2);
    assert!(p.levels[0].items[0].group.is_some());
    assert_ne!(p.levels[0].items[0].group, prior.levels[0].items[0].group);
}
