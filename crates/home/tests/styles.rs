use home_model::{assistant::*, *};
use std::io::Cursor;

#[test]
fn seven_presets_edit_physical_materials_and_restore_full_project() {
    let home = Project::example();
    let mut variants = std::collections::BTreeSet::new();
    for style in Style::ALL {
        let prompt = format!("Apply {} style", style.label());
        let edits = suggest(&home, 0, &prompt, 0, None).unwrap_or_else(|e| panic!("{prompt}: {e}"));
        let next = home.preview(0, &edits).unwrap();
        let scheme = style.scheme();
        let direct = scheme.edits(&home.levels[0], None).unwrap();
        assert_eq!(direct.preview(&home, 0).unwrap(), next);
        assert!(edits.len() > 15);
        for r in &next.levels[0].rooms {
            assert_eq!(r.surface.finish, scheme.choice(Element::Floor).finish);
            for &id in &r.boundary {
                let w = next.levels[0].wall(id).unwrap();
                assert_eq!(
                    r.wall_finish(w).finish,
                    scheme.choice(Element::Walls).finish
                );
            }
        }
        let sofa = next.levels[0]
            .items
            .iter()
            .find(|i| i.kind == "sofa")
            .unwrap();
        assert_eq!(sofa.surface.finish, scheme.choice(Element::Fabric).finish);
        let mut h = History::new(home.clone());
        h.commit("Test", next.clone()).unwrap();
        assert!(h.undo());
        assert_eq!(h.project(), &home);
        assert!(h.redo());
        assert_eq!(h.project(), &next);
        assert!(variants.insert(storage::fingerprint(&next).unwrap()));
        assert!(
            scheme
                .edits(&next.levels[0], None)
                .unwrap()
                .commands
                .is_empty()
        );
    }
}

#[test]
fn room_name_selection_and_hidden_or_locked_layers_cannot_expand_scope() {
    let p = Project::example();
    let bedroom = p.levels[0]
        .rooms
        .iter()
        .find(|r| r.name == "Bedroom")
        .unwrap()
        .id;
    let bed = p.levels[0]
        .items
        .iter()
        .find(|i| i.kind == "bed")
        .unwrap()
        .id;
    let paint = suggest(&p, 0, "Apply industrial style to the bedroom", 0, None).unwrap();
    let selected = suggest(&p, 0, "Apply industrial style", 0, Some(bed)).unwrap();
    assert_eq!(paint, selected);
    let next = p.preview(0, &paint).unwrap();
    for r in p.levels[0].rooms.iter().filter(|r| r.id != bedroom) {
        assert_eq!(next.levels[0].room(r.id), Some(r));
    }
    for text in [
        "Apply industrial style to the observatory",
        "Apply Japandi style to bedroom 2",
        "Apply Scandinavian industrial style",
    ] {
        assert!(suggest(&p, 0, text, 0, Some(bed)).is_err(), "{text}");
    }
    let mut p = p;
    let l = &mut p.levels[0];
    l.items.iter_mut().find(|i| i.id == bed).unwrap().locked = true;
    l.walls[0].locked = true;
    let plan = Style::Industrial.scheme().edits(l, None).unwrap();
    assert!(plan.protected >= 2);
    assert!(
        !plan
            .commands
            .iter()
            .any(|c| c.target() == Some(bed) || c.target() == Some(l.walls[0].id))
    );
    l.layers[1].hidden = true;
    l.layers[0].locked = true;
    let plan = Style::Industrial.scheme().edits(l, None).unwrap();
    assert!(plan.commands.is_empty());
}

#[test]
fn photo_palette_is_stable_and_ignores_transparent_pixels_and_existing_assets() {
    let image = image::RgbaImage::from_fn(160, 100, |x, _| {
        image::Rgba(match x / 40 {
            0 => [134, 16, 221, 0],
            1 => [17, 25, 32, 255],
            2 => [224, 228, 209, 255],
            _ => [218, 72, 29, 255],
        })
    });
    let bytes = exchange::png(&image).unwrap();
    let palette = PhotoPalette::from_image(&bytes).unwrap();
    assert_eq!(
        palette.colors,
        vec![[17, 25, 32], [218, 72, 29], [224, 228, 209]]
    );
    assert_eq!(
        palette.colors,
        PhotoPalette::from_image(&bytes).unwrap().colors
    );
    assert!(PhotoPalette::from_image(&[]).is_err());
    assert!(
        PhotoPalette::from_image(&exchange::png(&image::RgbaImage::new(1, 1)).unwrap()).is_err()
    );
    let mut scheme = Style::ArtDeco.scheme();
    palette.apply(&mut scheme);
    assert_eq!(scheme.choice(Element::Accent).color, [218, 72, 29]);
    scheme.choice_mut(Element::Wood).enabled = false;
    scheme.colors_only = true;
    let mut p = Project::example();
    let key = p
        .asset(
            exchange::png(&image::RgbaImage::new(5, 5)).unwrap(),
            "existing.png".into(),
            "image/png",
            "Test",
            "CC0",
        )
        .unwrap();
    p.levels[0].rooms[0].surface.texture = Some(key);
    p.levels[0].rooms[1].surface.repeat = Some([400., 440.]);
    let changes = scheme.edits(&p.levels[0], None).unwrap();
    assert!(changes.protected >= 1);
    let q = changes.preview(&p, 0).unwrap();
    assert_eq!(q.assets, p.assets);
    assert_eq!(q.levels[0].rooms[0].surface, p.levels[0].rooms[0].surface);
    assert_eq!(q.levels[0].rooms[1].surface.repeat, Some([400., 440.]));
    for (a, b) in p.levels[0].items.iter().zip(&q.levels[0].items) {
        assert_eq!(a.price, b.price);
        assert_eq!(a.surface.finish, b.surface.finish);
        if matches!(
            a.kind.as_str(),
            "bookcase" | "counter" | "wardrobe" | "table" | "stove" | "plant"
        ) {
            assert_eq!(a, b)
        }
    }
    for cmd in changes.commands {
        assert!(matches!(cmd, Command::Finish { finish: None, .. }));
    }
    let saved = storage::bytes(&q).unwrap();
    assert_eq!(storage::decode(Cursor::new(saved)).unwrap(), q);
    scheme.reset(Style::Coastal);
    assert!(scheme.colors_only);
    assert!(!scheme.choice(Element::Wood).enabled);
}
