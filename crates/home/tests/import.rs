use home_model::{exchange::*, scene::*, *};
#[test]
fn blueprint_to_editable_room() {
    let mut p = Project::blank();
    let mut img = image::RgbaImage::from_pixel(600, 400, image::Rgba([255; 4]));
    for x in 50..550 {
        for y in 50..350 {
            if !(56..544).contains(&x) || !(56..344).contains(&y) {
                img[(x, y)] = image::Rgba([10, 10, 10, 255])
            }
        }
    }
    let bytes = png(&img).unwrap();
    let key = p
        .asset(bytes, "scan".into(), "image/png", "Test", "Owned")
        .unwrap();
    p.levels[0].blueprint = Some(Blueprint {
        pdf: None,
        correction: None,
        asset: key,
        original: None,
        origin: Point::ZERO,
        width: 6000.,
        opacity: 0.6,
    });
    let commands = trace_blueprint(&p, 0, 100, 900.).unwrap();
    assert_eq!(commands.len(), 4);
    let draft = p.preview(0, &commands).unwrap();
    assert_eq!(draft.levels[0].rooms.len(), 1);
    assert_eq!(calibrate(1000., 200., 500.).unwrap(), 2500.);
}
#[test]
fn doorway_reaches_scene() {
    let p = Project::prototype();
    let wall = &p.levels[0].walls[6];
    let cells = wall_cells(wall);
    assert_eq!(cells.len(), 3);
    assert_eq!(cells[1].bottom, 2100.);
    let s = Scene::build(&p, 0);
    let origin = glam::vec3(3.2, 1.6, 1.56);
    let ray = glam::Vec3::X;
    let hits = |at| {
        s.parts.iter().any(|b| {
            (b.id == wall.id || b.id == wall.openings[0].id) && b.intersect(at, ray).is_some()
        })
    };
    assert!(!hits(origin));
    assert!(hits(origin + glam::Vec3::Y * 0.7));
    assert!(hits(origin + glam::Vec3::Z * 0.6));
}
#[test]
fn procedural_catalogue_is_finite() {
    let p = Project::blank();
    for product in CATALOG {
        let item = make(product.key, 1, Point::ZERO).unwrap();
        let (mesh, w) = furniture_mesh(&item, &p);
        assert!(w.is_none());
        assert!(mesh.triangle_count() > 0);
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.position.is_finite() && v.uv.is_finite() && v.normal.is_finite()),
            "{}",
            product.name
        );
    }
}
#[test]
#[ignore = "set SH3D_TEST_FILE to the official userGuideExample.sh3d"]
fn official_example_when_available() {
    let path =
        std::env::var_os("SH3D_TEST_FILE").expect("Pass the official example via SH3D_TEST_FILE");
    let migrated = import_sh3d(std::path::Path::new(&path)).unwrap();
    verify_guide(&migrated);

    // Check an older, binary-only archive without distributing the example.
    let mut source = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    // A printed image has no IDs, meshes or labels to copy from the
    // archive. Check the irregular entrance and the very short closet door.
    let scan = dir.path().join("sheet.png");
    let raster = Drawing::new(&migrated.project, 0, Paper::default())
        .unwrap()
        .raster(1800)
        .unwrap();
    std::fs::write(&scan, png(&raster).unwrap()).unwrap();
    let mut blank = Project::blank();
    set_blueprint(&mut blank, 0, &scan, 14850.).unwrap();
    let opts = TraceOptions {
        openings: true,
        ..Default::default()
    };
    let commands = trace_plan(&blank, 0, opts).unwrap();
    let draft = blank.preview(0, &commands).unwrap();
    let traced = &draft.levels[0];
    assert_eq!(traced.rooms.len(), 5);
    assert!((traced.area() - migrated.project.levels[0].area()).abs() < 0.3);
    let openings = traced
        .walls
        .iter()
        .flat_map(|w| &w.openings)
        .collect::<Vec<_>>();
    assert_eq!(openings.len(), 7);
    assert_eq!(
        openings
            .iter()
            .filter(|o| o.kind == OpeningKind::Door)
            .count(),
        5
    );
    assert_eq!(
        openings
            .iter()
            .filter(|o| o.kind == OpeningKind::Window)
            .count(),
        2
    );
    let legacy = dir.path().join("legacy.sh3d");
    let mut dest = zip::ZipWriter::new(std::fs::File::create(&legacy).unwrap());
    for i in 0..source.len() {
        let file = source.by_index(i).unwrap();
        if file.name() != "Home.xml" {
            dest.raw_copy_file(file).unwrap();
        }
    }
    dest.finish().unwrap();
    let old = import_sh3d(&legacy).unwrap();
    verify_guide(&old);
    assert_eq!(
        migrated.project.assets.keys().collect::<Vec<_>>(),
        old.project.assets.keys().collect::<Vec<_>>()
    );
    let l = &migrated.project.levels[0];
    let other = &old.project.levels[0];
    for (w, v) in l.walls.iter().zip(&other.walls) {
        assert_eq!(w.openings.len(), v.openings.len());
        for (a, b) in w.openings.iter().zip(&v.openings) {
            let ia = a.fitted_piece(w).unwrap();
            let ib = b.fitted_piece(v).unwrap();
            assert_eq!(ia.model, ib.model);
            assert!(
                ia.pos.distance(ib.pos) < 0.05 && (ia.depth - ib.depth).abs() < 0.05,
                "{ia:?} {ib:?}"
            );
            assert_eq!(a.joinery, b.joinery);
            assert_eq!(a.flip, b.flip);
            assert_eq!(a.leaves(w).len(), b.leaves(v).len());
            for (p, q) in a.leaves(w).iter().zip(b.leaves(v)) {
                for (u, z) in p.panel().iter().zip(q.panel()) {
                    assert!(u.distance(z) < 0.05);
                }
            }
        }
    }
    for (a, b) in l.items.iter().zip(&other.items) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.model, b.model);
        assert_eq!(a.lamp, b.lamp);
        assert!((a.width - b.width).abs() < 0.01);
    }
}
fn verify_guide(migrated: &Migration) {
    let l = &migrated.project.levels[0];
    eprintln!(
        "{} rooms, {} walls, {} furnishings, {} imported assets, warnings {:?}",
        l.rooms.len(),
        l.walls.len(),
        l.items.len(),
        migrated.project.assets.len(),
        migrated.warnings
    );
    assert_eq!(l.walls.len(), 19);
    assert_eq!(migrated.project.assets.len(), 66);
    assert_eq!(l.fittings().count(), 7);
    let doors = l
        .walls
        .iter()
        .flat_map(|w| &w.openings)
        .filter(|o| o.label() == "Open door")
        .collect::<Vec<_>>();
    assert_eq!(doors.len(), 3);
    assert!(
        doors
            .iter()
            .all(|o| o.walkable() && (48..=54).contains(&o.joinery.open))
    );
    assert_eq!(
        l.fittings()
            .filter(|s| s.mount.as_ref().unwrap().mirrored)
            .count(),
        1
    );
    assert!(l.notes.iter().any(|label| label.text == "My home"));
    assert!(
        l.blueprint
            .as_ref()
            .is_some_and(|b| b.width > 4800. && b.origin.x < 0.)
    );
    assert_eq!(l.shots.len(), 9);
    assert!((migrated.project.sun.north - 179.).abs() < 0.01);
    assert!((migrated.project.sun.latitude - 48.867).abs() < 0.01);
    assert_eq!(
        l.walls[0].right.as_ref().unwrap().repeat,
        Some([315., 315.])
    );
    assert_eq!(
        l.rooms
            .iter()
            .filter(|r| r.surface.texture.is_some())
            .count(),
        2
    );
    assert!(
        l.walls
            .iter()
            .any(|w| w.left.as_ref().is_some_and(|s| s.texture.is_some()))
    );
    assert_eq!(l.notes.len(), 7);
    assert_eq!(l.items.len(), 73);
    assert_eq!(l.walls.iter().map(|w| w.openings.len()).sum::<usize>(), 7);
    assert!(l.rooms.iter().any(|r| r.name == "Kitchen"));
    assert!(l.items.iter().any(|i| i.model.is_some()));
    let data = storage::bytes(&migrated.project).unwrap();
    assert_eq!(
        storage::decode(std::io::Cursor::new(data)).unwrap(),
        migrated.project
    );
    let scene = Scene::build(&migrated.project, 0);
    eprintln!("{} triangles", scene.triangles());
    assert!(scene.triangles() > 2000);
}
#[test]
fn photo_calibration_uses_the_outline_and_supports_hollow_shapes() {
    let img = image::RgbaImage::from_fn(200, 100, |x, y| {
        if (20..180).contains(&x)
            && ((10..25).contains(&y)
                || (75..90).contains(&y)
                || ((20..35).contains(&x) && (25..75).contains(&y)))
        {
            image::Rgba([35, 55, 135, 255])
        } else {
            image::Rgba([250, 250, 250, 255])
        }
    });
    let auto = PhotoMask::default();
    let spans = photo_strips(&img, &auto);
    let at_middle = spans
        .iter()
        .filter(|v| v[0] <= 0.5 && v[1] > 0.5)
        .collect::<Vec<_>>();
    assert_eq!(at_middle.len(), 2);
    let [width, height] = photo_scale(
        [200, 100],
        strip_bounds(&spans).unwrap(),
        [[2500, 1000], [7500, 1000]],
        1000.,
    )
    .unwrap();
    assert!((width - 1600.).abs() < 25.);
    assert!((height - 800.).abs() < 1.);
    assert!(photo_scale([200, 100], [0., 1., 0., 1.], [[1, 2], [1, 2]], 200.).is_err());
    let corrected = PhotoMask {
        outline: vec![[2500, 0], [7500, 0], [7500, 5000], [2500, 5000]],
        ..auto
    };
    assert!(corrected.valid());
    let fixed = photo_strips(&img, &corrected);
    assert_eq!(strip_bounds(&fixed).unwrap(), [0.25, 0.75, 0., 0.5]);
    let invalid = PhotoMask {
        outline: vec![[0, 0], [1, 1]],
        ..corrected.clone()
    };
    assert!(!invalid.valid());
    let mut p = Project::blank();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("photo.png");
    std::fs::write(&path, png(&img).unwrap()).unwrap();
    let kind = import_photo(&mut p, &path, 1600., 300., Some(800.)).unwrap();
    let id = p.add_item(0, &kind, Point::ZERO).unwrap();
    p.levels[0].items[0].photo_mask = Some(corrected);
    let preset = p.remember(&p.levels[0].items[0].clone()).unwrap();
    import_photo(&mut p, &path, 1450., 450., None).unwrap();
    assert!(p.custom.iter().any(|i| i.library_key() == preset));
    let bytes = storage::bytes(&p).unwrap();
    let q = storage::decode(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(q.levels[0].item(id), p.levels[0].item(id));
}
#[test]
#[ignore = "uses the system mutool for PDF and SVG loading"]
fn pdf_svg_blueprints_keep_the_original_and_a_traceable_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Project::blank();
    let svg = dir.path().join("plan.svg");
    let pdf = dir.path().join("paper.pdf");
    let data=br#"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400"><rect x="50" y="50" width="500" height="300" fill="none" stroke="black" stroke-width="8"/></svg>"#;
    std::fs::write(&svg, data).unwrap();
    set_blueprint(&mut p, 0, &svg, 6000.).unwrap();
    let bp = p.levels[0].blueprint.as_ref().unwrap();
    assert_eq!(
        p.assets[bp.original.as_ref().unwrap()].bytes.as_slice(),
        data
    );
    assert_eq!(p.assets[&bp.asset].media, "image/png");
    let draft = p
        .preview(0, &trace_blueprint(&p, 0, 110, 700.).unwrap())
        .unwrap();
    assert_eq!(draft.levels[0].rooms.len(), 1);
    let white = std::str::from_utf8(data).unwrap().replace("black", "white");
    std::fs::write(&svg, &white).unwrap();
    set_blueprint(&mut p, 0, &svg, 6000.).unwrap();
    let light = p
        .preview(0, &trace_blueprint(&p, 0, 110, 700.).unwrap())
        .unwrap();
    assert_eq!(light.levels[0].walls, draft.levels[0].walls);
    let drawing = Drawing::new(&Project::prototype(), 0, Paper::default())
        .unwrap()
        .pdf();
    std::fs::write(&pdf, &drawing).unwrap();
    set_blueprint(&mut p, 0, &pdf, 14850.).unwrap();
    let mut other = Project::blank();
    let dest = other.import_floor(&p, 0, 2800.).unwrap();
    let bp = other.levels[dest].blueprint.as_ref().unwrap();
    assert_eq!(
        other.assets[bp.original.as_ref().unwrap()].bytes.as_slice(),
        drawing
    );
    assert_eq!(other.assets.len(), 2);
    std::fs::write(&svg, r#"<svg><image href="other.png"/></svg>"#).unwrap();
    assert!(set_blueprint(&mut p, 0, &svg, 1000.).is_err())
}
#[test]
fn transparent_paper_is_not_mistaken_for_black_ink() {
    let mut p = Project::blank();
    let mut img = image::RgbaImage::new(300, 200);
    for x in 20..280 {
        for y in 40..45 {
            img[(x, y)] = image::Rgba([0, 0, 0, 255]);
        }
    }
    let key = p
        .asset(
            png(&img).unwrap(),
            "trace.png".into(),
            "image/png",
            "Test",
            "Owned",
        )
        .unwrap();
    p.levels[0].blueprint = Some(Blueprint {
        pdf: None,
        correction: None,
        asset: key,
        original: None,
        origin: Point::ZERO,
        width: 6000.,
        opacity: 0.6,
    });
    let commands = trace_blueprint(&p, 0, 100, 900.).unwrap();
    assert_eq!(commands.len(), 1);
}
