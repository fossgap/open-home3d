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
    assert!(!page.contains("@IMMERSIVE@") && page.contains("XRWebGLLayer"));
    assert!(!page.contains("@LOCALES@") && page.contains("navigator.languages"));
    assert!(page.contains("Gespeicherte Ansichten") && page.contains("Vistas guardadas"));
    assert!(!page.contains("xrTest") && page.contains("gl.scissor("));
    assert!(!page.contains("@RASTER@") && !page.contains("@SOFTWARE@"));
    assert!(page.contains("raster.prepare("));
    assert!(!page.contains("fetch("))
}

#[test]
fn tours_are_scoped_to_the_active_floor_unless_sharing_all() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    fn tour_data(data: Vec<u8>) -> serde_json::Value {
        let page = String::from_utf8(data).unwrap();
        let data = page
            .split_once("const tour=parse(decode('")
            .unwrap()
            .1
            .split_once("'")
            .unwrap()
            .0;
        serde_json::from_slice(&STANDARD.decode(data).unwrap()).unwrap()
    }
    let mut p = Project::duplex();
    p.add_level("Private attic", 5800., None).unwrap();
    let single = tour_data(html(&p, 1).unwrap());
    assert_eq!(single["floors"].as_array().unwrap().len(), 1);
    let floor = &single["floors"][0];
    assert_eq!(floor["level"], "Upstairs");
    assert_eq!(floor["shots"].as_array().unwrap().len(), 2);
    assert_eq!(floor["y"], 0.);
    assert_eq!(single["flights"], serde_json::json!([]));
    assert!(
        single["roles"]
            .as_array()
            .unwrap()
            .iter()
            .all(|role| role[0] == 1)
    );
    let full = tour_data(
        Output::Html
            .bytes(&p, 1, Paper::default(), 600, true)
            .unwrap(),
    );
    assert_eq!(full["floors"].as_array().unwrap().len(), 2);
    assert_eq!(full["initial"], 1);
    assert_eq!(full["flights"][0]["upper"], 1);
    assert_eq!(full["floors"][1]["y"], 2.8);
    assert_eq!(
        full["roles"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|role| role[2] == 1)
            .count(),
        1
    );
    assert!(!full.to_string().contains("Private attic"));
    p.levels[1].layers[0].hidden = true;
    let private = tour_data(tour(&p, 1, true).unwrap());
    assert_eq!(private["flights"], serde_json::json!([]));
    assert_eq!(private["floors"][1]["rooms"], serde_json::json!([]));
    assert_eq!(private["floors"][1]["area"], 0.);
    assert!(!private.to_string().contains("Bedroom"));
}

#[test]
fn the_printed_living_room_label_clears_the_coffee_table_and_stairs() {
    let p = Project::duplex();
    let floor = &p.levels[0];
    let room = &floor.rooms[0];
    let d = Drawing::new(&p, 0, Paper::default()).unwrap();
    let label = d
        .marks
        .iter()
        .find_map(|mark| match mark {
            Mark::Label { at, text, .. } if text == &room.name => Some(*at),
            _ => None,
        })
        .unwrap();
    let on_floor = (label + pt(0., 1.7) - d.offset) * d.scale;
    let box_mm = rectangle(on_floor, pt(22., 7.5) * d.scale, 0.);
    assert!(box_mm.iter().all(|q| inside(*q, &room.points)));
    for item in &floor.items {
        if item.kind != "rug" {
            assert!(
                !overlap(&box_mm, &item.points()),
                "Text overlaps {}",
                item.name
            );
        }
    }
}

#[test]
fn bedroom_print_label_avoids_the_door_swing() {
    let p = Project::example();
    let d = Drawing::new(&p, 0, Paper::default()).unwrap();
    let label = d
        .marks
        .iter()
        .find_map(|m| match m {
            Mark::Label { at, text, .. } if text == "Bedroom" => Some(*at),
            _ => None,
        })
        .unwrap();
    let at = (label + pt(0., 1.7) - d.offset) * d.scale;
    let room = p.levels[0]
        .rooms
        .iter()
        .find(|r| r.name == "Bedroom")
        .unwrap();
    let shape = rectangle(at, pt(16., 7.5) * d.scale, 0.);
    assert!(shape.iter().all(|q| inside(*q, &room.points)));
    for wall in &p.levels[0].walls {
        for door in wall.openings.iter().filter(|o| o.kind == OpeningKind::Door) {
            let hinge = wall.point(door.range().0);
            let arm = wall.point(door.range().1) - hinge;
            let turn = if door.flip { -1. } else { 1. };
            for i in 0..=24 {
                let v = rotate(arm, turn * std::f64::consts::FRAC_PI_2 * i as f64 / 24.);
                assert!(!overlap(
                    &shape,
                    &rectangle(hinge + v * 0.5, pt(v.length(), 20.), v.to_angle())
                ));
            }
        }
    }
}
