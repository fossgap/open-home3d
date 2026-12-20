use home_model::{scene::*, *};

#[test]
fn secondary_finishes_keep_one_id_one_price_and_no_duplicate_geometry() {
    for entry in CATALOG.iter().take(42) {
        let mut p = Project::blank();
        let id = p.add_item(0, entry.key, pt(2800., 1300.)).unwrap();
        let i = &mut p.levels[0].items[0];
        i.angle = 28.;
        i.elevation = 65.;
        let item = i.clone();
        let price = p.estimate().furniture;
        let scene = Scene::build(&p, 0);
        let full = furniture_mesh(&item, &p).0;
        let far = distant_furniture(&item, &p).unwrap();
        assert_eq!(scene.triangles(), full.triangle_count(), "{}", entry.key);
        assert!(
            scene
                .parts
                .iter()
                .all(|p| p.id == id && !p.vertices.is_empty())
        );
        let mut count = 0;
        for batch in &scene.parts {
            assert_eq!(batch.vertices.len() % 3, 0);
            let Some(reduced) = batch.distant(&item, &p) else {
                continue;
            };
            assert_eq!(reduced.detail_finish(), batch.detail_finish());
            assert_eq!(reduced.surface.finish, batch.surface.finish);
            count += reduced.triangle_count();
        }
        assert_eq!(count, far.triangle_count(), "{}", entry.key);
        assert_eq!(p.estimate().furniture, price);
    }
}

#[test]
fn repainting_fabric_preserves_walnut_feet_and_linen_pillows() {
    let mut p = Project::blank();
    p.add_item(0, "sofa", Point::ZERO).unwrap();
    let before = Scene::build(&p, 0);
    let old = p.levels[0].clone();
    assert_eq!(before.parts.len(), 3);
    let previous: Vec<_> = before.parts[1..]
        .iter()
        .map(|p| p.vertices.clone())
        .collect();
    p.levels[0].items[0].surface = Surface::new([141, 97, 62], Finish::Leather);
    p.levels[0].items[0].surface.repeat = Some([400., 900.]);
    let after = Scene::update(&p, 0, Some((old, before)));
    assert_eq!(after.parts[0].surface.finish, Finish::Leather);
    assert_eq!(after.parts[0].detail_finish(), None);
    for ((part, finish), vertices) in after.parts[1..]
        .iter()
        .zip([Finish::Walnut, Finish::Linen])
        .zip(previous)
    {
        assert_eq!(part.detail_finish(), Some(finish));
        assert_eq!(part.surface.finish, finish);
        assert_ne!(part.surface.repeat, Some([400., 900.]));
        assert_eq!(part.vertices, vertices);
    }
    let scene = Scene::build(&p, 0);
    for (a, b) in scene.parts.iter().zip(after.parts) {
        assert_eq!(a.surface, b.surface);
        assert_eq!(a.vertices, b.vertices);
    }
}
