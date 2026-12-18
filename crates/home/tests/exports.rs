use home_model::{exchange::*, scene::*, *};
#[test]
fn print_is_metric_vector_and_same_geometry_at_each_scale() {
    let p = Project::prototype();
    let r = &p.levels[0].rooms[0];
    let d = Drawing::new(&p, 0, Paper::default()).unwrap();
    let (a, b) = bounds(r.points.iter().map(|v| d.point(*v))).unwrap();
    assert_eq!(b.y - a.y, 60.);
    let svg = d.svg();
    assert!(svg.contains("297mm") && svg.contains("210mm"));
    let data = d.pdf();
    assert!(data.starts_with(b"%PDF-1.4"));
    let pdf = String::from_utf8(data).unwrap();
    assert!(pdf.contains("2.8346456693 0 0 -2.8346456693"));
    let token = |q: Point| format!("{:.5} {:.5}", q.x as f32, q.y as f32);
    assert!(pdf.contains(&token(a)) && pdf.contains(&token(b)));
    assert_eq!(d.raster(1000).unwrap().width(), 1000);
    for view in [SheetView::South, SheetView::Section] {
        let drawing = Drawing::new(
            &p,
            0,
            Paper {
                view,
                ..Paper::default()
            },
        )
        .unwrap();
        assert!(drawing.marks.len() > 5)
    }
    assert!(
        Drawing::new(
            &p,
            0,
            Paper {
                scale: 10.,
                ..Paper::default()
            }
        )
        .is_err()
    );
}
#[test]
fn models_round_trip() {
    let p = Project::example();
    let s = Scene::build(&p, 0);
    for (bytes, mime) in [
        (obj(&p, &s).into_bytes(), "model/obj"),
        (gltf(&p, &s, true).unwrap(), "model/gltf-binary"),
        (gltf(&p, &s, false).unwrap(), "model/gltf+json"),
    ] {
        let asset = Asset {
            bytes: std::sync::Arc::new(bytes),
            name: "Room".into(),
            media: mime.into(),
            source: String::new(),
            license: String::new(),
            credit: String::new(),
        };
        assert_eq!(model_triangles(&asset).unwrap().len() / 3, s.triangles())
    }
}
#[test]
fn measured_photograph_archive_and_copy() {
    let dir = tempfile::tempdir().unwrap();
    let image = image::RgbaImage::from_fn(160, 80, |x, y| {
        if (20..140).contains(&x) && y > 5 {
            image::Rgba([90, 60, 30, 255])
        } else {
            image::Rgba([255; 4])
        }
    });
    let path = dir.path().join("sofa.png");
    std::fs::write(&path, png(&image).unwrap()).unwrap();
    let mut p = Project::blank();
    let key = import_photo(&mut p, &path, 1800., 900., None).unwrap();
    let id = p.add_item(0, &key, pt(300., 300.)).unwrap();
    let i = p.levels[0].item(id).unwrap();
    assert_eq!(i.height, 900.);
    assert!(furniture_mesh(i, &p).0.triangle_count() > 100);
    let clip = Clipboard::copy(&p, 0, &[id]).unwrap();
    let mut q = Project::blank();
    clip.paste(&mut q, 0, Point::ZERO).unwrap();
    q.validate().unwrap();
    assert_eq!(q.assets, p.assets);
}

#[test]
fn offline_page_is_self_contained_and_does_not_inject_names() {
    let mut p = Project::prototype();
    p.name = "</script><img src=x onerror=alert(1)>".into();
    p.asset(
        vec![4, 1],
        "private-plan.pdf".into(),
        "application/pdf",
        "Nobody",
        "Private",
    )
    .unwrap();
    assert!(credits(&p, &Scene::build(&p, 0)).is_empty());
    let page = String::from_utf8(html(&p, 0).unwrap()).unwrap();
    assert!(!page.contains(&p.name));
    assert_eq!(page.matches("</script>").count(), 1);
    assert!(page.contains("WebAssembly.instantiate") && page.contains("getContext('webgl2'"));
    assert!(!page.contains("@MODEL@") && !page.contains("@SKY@") && !page.contains("https://"));
    assert!(!page.contains("fetch("))
}
