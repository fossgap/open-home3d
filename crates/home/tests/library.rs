use home_model::*;
#[test]
fn personal_catalogue_preserves_parametric_details_and_assets() {
    let mut p = Project::example();
    let key = p
        .asset(
            vec![12, 34],
            "Fabric.png".into(),
            "image/png",
            "Owner",
            "Personal",
        )
        .unwrap();
    p.asset(
        vec![98, 76],
        "scan.png".into(),
        "image/png",
        "Owner",
        "Personal",
    )
    .unwrap();
    let mut i = make("wardrobe", 0, pt(345., 567.)).unwrap();
    i.angle = 90.;
    i.name = "Hall storage".into();
    i.sections = 5;
    i.width = 2760.;
    i.price = 480.;
    i.surface.texture = Some(key);
    let id = p.remember(&i).unwrap();
    assert_eq!(p.remember(&i).unwrap(), id);
    let library = p.catalogue().unwrap();
    assert_eq!(library.custom.len(), 1);
    assert_eq!(library.assets.len(), 1);
    assert!(library.levels[0].walls.is_empty());
    let mut q = Project::blank();
    assert_eq!(q.import_catalogue(&library).unwrap(), 1);
    let new = q.add_item(0, &id, Point::ZERO).unwrap();
    q.validate().unwrap();
    let item = q.levels[0].item(new).unwrap();
    assert_eq!(item.name, "Hall storage");
    assert_eq!(item.kind, "wardrobe");
    assert_eq!(item.sections, 5);
    assert_eq!(item.width, 2760.);
    assert_eq!(item.price, 480.);
    assert_eq!(item.surface, i.surface);
    assert_eq!(item.pos, Point::ZERO);
    assert_eq!(item.angle, 0.);
    assert!(q.import_catalogue(&library).is_err())
}
#[test]
fn furnished_floor_import_maps_all_ids_and_does_not_change_source() {
    let mut original = Project::example();
    let a = original.levels[0].items[0].id;
    let b = original.levels[0].items[1].id;
    original.group(0, &[a, b], true).unwrap();
    let key = original
        .asset(vec![123], "Floor".into(), "image/png", "Owner", "Private")
        .unwrap();
    original.levels[0].rooms[0].surface.texture = Some(key.clone());
    let before = original.clone();
    let mut target = Project::prototype();
    let idx = target.import_floor(&original, 0, 2950.).unwrap();
    target.validate().unwrap();
    let copy = &target.levels[idx];
    assert_eq!(copy.items[0].group, copy.items[1].group);
    assert_eq!(copy.rooms[0].surface.texture, Some(key));
    assert_eq!(copy.elevation, 2950.);
    assert_ne!(copy.id, original.levels[0].id);
    assert_eq!(copy.area(), original.levels[0].area());
    assert_eq!(before, original);
    let data = storage::bytes(&target).unwrap();
    assert_eq!(storage::decode(std::io::Cursor::new(data)).unwrap(), target);
}
#[test]
fn remove_unused_keeps_hidden_assets_and_catalogue_entries_and_is_undoable() {
    let mut p = Project::example();
    let mut keys = vec![];
    for n in 0..5 {
        keys.push(
            p.asset(vec![n], "file".into(), "image/png", "Test", "Owned")
                .unwrap(),
        );
    }
    p.levels[0].layers[0].hidden = true;
    p.levels[0].rooms[0].ceiling.as_mut().unwrap().texture = Some(keys[0].clone());
    let mut cabinet = make("wardrobe", 0, Point::ZERO).unwrap();
    cabinet.surface.texture = Some(keys[1].clone());
    p.remember(&cabinet).unwrap();
    p.levels[0].blueprint = Some(Blueprint {
        pdf: None,
        correction: None,
        asset: keys[2].clone(),
        original: Some(keys[3].clone()),
        origin: Point::ZERO,
        width: 5050.,
        opacity: 0.6,
    });
    let mut h = History::new(p.clone());
    assert_eq!(
        h.change("Purge", |p| Ok(p.remove_unused_assets())).unwrap(),
        1
    );
    assert!(!h.project().assets.contains_key(&keys[4]));
    assert_eq!(h.project().assets.len(), 4);
    assert!(h.undo());
    assert_eq!(h.project(), &p);
}
