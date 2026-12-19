use home_model::{exchange::*, *};
use image::{Rgba, RgbaImage};
use std::io::Cursor;

fn photograph() -> (Project, [Point; 4]) {
    // A flat gradient page photographed from the bottom. Its bottom edge is
    // 60% wider than its far edge. Independently encode the true coordinates.
    let scan = RgbaImage::from_fn(800, 600, |x, y| {
        let t = (y as f64 + 0.5 - 60.) / 480.;
        let u = ((x as f64 + 0.5) - 200. + 120. * t) / (400. + 240. * t);
        let v = t / (0.625 + 0.375 * t);
        Rgba([(u * 255.).round() as u8, (v * 255.).round() as u8, 16, 255])
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.png");
    scan.save(&path).unwrap();
    let mut p = Project::blank();
    set_blueprint(&mut p, 0, &path, 11000.).unwrap();
    let b = p.levels[0].blueprint.as_mut().unwrap();
    b.origin = pt(-803., -410.);
    b.opacity = 0.73;
    (
        p,
        [pt(0.25, 0.1), pt(0.75, 0.1), pt(0.9, 0.9), pt(0.1, 0.9)],
    )
}

fn page(p: &Project) -> &Blueprint {
    p.levels[0].blueprint.as_ref().unwrap()
}

#[test]
fn remove_keystone_effect_and_edit_again_from_source() {
    let (p, corners) = photograph();
    let mut h = History::new(p.clone());
    let size = pt(8000., 6000.);
    h.change("Adjust", |p| rectify_blueprint(p, 0, corners, size))
        .unwrap();
    let b = page(h.project());
    assert_eq!(
        (b.width, b.origin, b.opacity),
        (8000., pt(-803., -410.), 0.73)
    );
    assert_eq!(b.uncorrected(), page(&p).asset);
    let first = b.asset.clone();
    let image = decode_image(&h.project().assets[&b.asset].bytes).unwrap();
    assert_eq!(image.width() * 3, image.height() * 4);
    for (x, y, px) in image.enumerate_pixels() {
        for (c, i, span) in [(0, x, image.width()), (1, y, image.height())] {
            let expected = (i as f64 + 0.5) * 255. / span as f64;
            assert!(
                (px[c] as f64 - expected).abs() < 1.1,
                "({x},{y}) channel {c} {px:?} {expected}"
            );
        }
    }
    assert!(h.undo());
    assert_eq!(h.project(), &p);
    assert!(h.redo());
    let mut q = storage::decode(Cursor::new(storage::bytes(h.project()).unwrap())).unwrap();
    rectify_blueprint(&mut q, 0, PAGE_CORNERS, pt(3000., 8000.)).unwrap();
    assert_ne!(page(&q).asset, first);
    assert_eq!(q.remove_unused_assets(), 1);
    rectify_blueprint(&mut q, 0, corners, size).unwrap();
    assert_eq!(page(&q).asset, first);
    restore_blueprint(&mut q, 0).unwrap();
    q.remove_unused_assets();
    assert_eq!(q, p);
}

#[test]
fn invalid_or_locked_corrections_leave_the_entire_project_unchanged() {
    let (mut p, corners) = photograph();
    let mut bad = corners;
    bad.swap(2, 3);
    let mut outside = corners;
    outside[3].x = -0.1;
    let size = pt(3000., 8000.);
    let original = p.clone();
    for (points, s) in [
        (bad, size),
        (outside, size),
        ([Point::ONE; 4], size),
        (corners, Point::NAN),
        (corners, pt(8000., 80.)),
    ] {
        assert!(rectify_blueprint(&mut p, 0, points, s).is_err());
        assert_eq!(p, original);
    }
    p.levels[0].layers[3].locked = true;
    assert!(rectify_blueprint(&mut p, 0, corners, size).is_err());
    assert!(restore_blueprint(&mut p, 0).is_err());
}

#[test]
#[ignore = "uses the system mutool for loading two PDF sheets"]
fn page_switch_survives_reload_without_the_original_file() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("plans.pdf");
    let book = Paper {
        scale: 100.,
        ..Paper::default()
    }
    .pdf(&Project::duplex(), 0, true)
    .unwrap();
    std::fs::write(&pdf, &book).unwrap();
    let mut p = Project::blank();
    let empty = p.clone();
    for n in [0, 3] {
        assert!(set_blueprint_page(&mut p, 0, &pdf, 14500., n).is_err());
        assert_eq!(p, empty);
    }
    set_blueprint_page(&mut p, 0, &pdf, 14500., 2).unwrap();
    drop(dir);
    assert_eq!(page(&p).pdf, Some(PdfSheet { page: 2, pages: 2 }));
    let second = page(&p).asset.clone();
    let input = page(&p).original.clone().unwrap();
    assert_eq!(*p.assets[&input].bytes, book);
    let mut p = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    switch_page(&mut p, 0, 1).unwrap();
    assert_ne!(page(&p).asset, second);
    assert_eq!(page(&p).pdf.unwrap().page, 1);
    p.levels[0].blueprint.as_mut().unwrap().origin = pt(572., -398.);
    let pristine = p.clone();
    assert!(switch_page(&mut p, 0, 3).is_err());
    assert_eq!(p, pristine);
    rectify_blueprint(&mut p, 0, PAGE_CORNERS, pt(4000., 3000.)).unwrap();
    p.remove_unused_assets();
    assert_eq!(p.assets.len(), 3);
    assert!(p.assets.contains_key(&input));
    switch_page(&mut p, 0, 2).unwrap();
    assert_eq!(page(&p).asset, second);
    assert_eq!(page(&p).width, 14500.);
    assert_eq!(page(&p).origin, pt(572., -398.));
    assert!(page(&p).correction.is_none());
    p.remove_unused_assets();
    assert_eq!(p.assets.len(), 2);
    p.validate().unwrap();
}
