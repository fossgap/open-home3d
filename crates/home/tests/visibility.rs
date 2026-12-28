use home_model::{exchange::*, scene::Scene, *};

#[test]
fn visibility_round_trips_and_tracks_history_without_removing_objects() {
    let mut p = Project::prototype();
    let item = p.add_item(0, "sofa", pt(1700., 1800.)).unwrap();
    let note = p.id();
    p.levels[0].notes.push(Note {
        connection: None,
        code: None,
        style: Default::default(),
        id: note,
        hidden: false,
        pos: pt(1200., 900.),
        text: "Hidden label".into(),
        end: None,
    });
    let room = p.levels[0].rooms[0].id;
    let ids = [8, 9, room, item, note];
    let mut h = History::new(p.clone());
    h.change("Hide", |p| p.levels[0].set_hidden(&ids, true))
        .unwrap();
    let hidden = h.project().clone();
    assert_eq!(hidden.levels[0].ids().count(), p.levels[0].ids().count());
    assert_eq!(hidden.levels[0].area(), p.levels[0].area());
    for id in ids {
        assert!(hidden.levels[0].object_hidden(id));
        assert!(hidden.levels[0].editable(id).is_err());
        assert!(!hidden.levels[0].visible_ids().any(|visible| id == visible));
        assert!(
            !hidden.for_display().levels[0]
                .ids()
                .any(|shown| id == shown)
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hidden.oh3d");
    storage::save(&path, &hidden).unwrap();
    let mut reopened = storage::load(&path).unwrap();
    assert_eq!(reopened, hidden);
    reopened.levels[0].set_hidden(&ids, false).unwrap();
    assert_eq!(reopened, p);
    assert!(h.undo());
    assert_eq!(h.project(), &p);
    assert!(h.redo());
    assert_eq!(h.project(), &hidden);

    let mut copy = hidden.clone();
    copy.add_level("Copy", 2800., Some(0)).unwrap();
    assert_eq!(copy.levels[1].hidden_ids().count(), ids.len());
    assert!(copy.levels[1].hidden_ids().all(|i| !ids.contains(&i)));
    assert!(copy.validate().is_ok());
}

#[test]
fn wall_and_layer_switches_preserve_child_visibility() {
    let mut p = Project::prototype();
    let l = &mut p.levels[0];
    let initial = l.clone();
    assert!(l.set_hidden(&[8, 99000], true).is_err());
    assert_eq!(*l, initial);
    l.set_hidden(&[8], true).unwrap();
    assert!(l.object_hidden(9));
    assert!(!l.opening(9).unwrap().1.hidden);
    l.set_hidden(&[8], false).unwrap();
    assert_eq!(*l, initial);
    l.set_hidden(&[9], true).unwrap();
    l.set_hidden(&[8], true).unwrap();
    l.set_hidden(&[8], false).unwrap();
    assert!(!l.object_hidden(8));
    assert!(l.object_hidden(9));
    l.layers[0].hidden = true;
    l.set_hidden(&[9], false).unwrap();
    assert!(l.visible_ids().next().is_none());
    l.layers[0].hidden = false;
    assert_eq!(*l, initial);
}

#[test]
fn groups_lights_stairs_drawings_and_clipboard_use_the_visible_objects() {
    let mut p = Project::prototype();
    let sofa = p.add_item(0, "sofa", pt(1800., 900.)).unwrap();
    let lamp = p.add_item(0, "lamp", pt(3000., 1800.)).unwrap();
    let label = p.id();
    p.levels[0].notes.push(Note {
        connection: None,
        code: None,
        style: Default::default(),
        id: label,
        hidden: false,
        pos: pt(1700., 1900.),
        text: "Personal note".into(),
        end: None,
    });
    p.group(0, &[sofa, lamp], true).unwrap();
    let initial = p.clone();
    let scene = Scene::build(&p, 0);
    assert!(scene.lights.iter().any(|v| v.id == lamp));
    let before = Drawing::new(&p, 0, Paper::default()).unwrap().svg();
    assert!(before.contains("Personal note"));
    p.levels[0].set_hidden(&[sofa, label], true).unwrap();
    assert!(p.levels[0].object_hidden(lamp));
    let scene = Scene::update(&p, 0, Some((initial.levels[0].clone(), scene)));
    assert!(scene.lights.is_empty());
    assert!(scene.parts.iter().all(|v| v.id != sofa && v.id != lamp));
    assert!(Scene::all_levels(&p).lights.is_empty());
    let after = Drawing::new(&p, 0, Paper::default()).unwrap().svg();
    assert!(!after.contains("Personal note"));
    assert!(Clipboard::copy(&p, 0, &[sofa]).is_err());
    let room = p.levels[0]
        .rooms
        .iter()
        .find(|r| r.contains(pt(1800., 900.)))
        .unwrap()
        .id;
    let contents = Clipboard::copy(&p, 0, &[room]).unwrap();
    let mut pasted = Project::blank();
    contents.paste(&mut pasted, 0, Point::ZERO).unwrap();
    assert!(pasted.levels[0].items.is_empty() && pasted.levels[0].notes.is_empty());
    let mut catalogue = Project::blank();
    catalogue.remember(p.levels[0].item(sofa).unwrap()).unwrap();
    assert!(!catalogue.custom[0].hidden);
    p.levels[0].set_hidden(&[lamp, label], false).unwrap();
    assert_eq!(p, initial);
    let restored = Scene::update(&p, 0, Some((p.levels[0].clone(), scene)));
    assert!(restored.lights.iter().any(|v| v.id == lamp));

    let mut duplex = Project::duplex();
    let stair = duplex.stairways()[0].item;
    duplex.levels[0].set_hidden(&[stair], true).unwrap();
    assert!(duplex.stairways().is_empty());
    assert!(
        !Scene::all_levels(&duplex)
            .parts
            .iter()
            .any(|part| part.id == stair)
    );
}
