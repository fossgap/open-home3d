use glam::{Vec3, vec3};
use home_model::{exchange::*, *};
use image::{Rgba, RgbaImage};

fn put(p: &mut Project, photo: &RgbaImage) -> String {
    p.asset(
        png(photo).unwrap(),
        "Photograph".into(),
        "image/png",
        "Studio",
        "Owned",
    )
    .unwrap()
}
fn base(p: &mut Project, photo: &RgbaImage) -> Item {
    let mut i = make("block", 0, Point::ZERO).unwrap();
    let front = put(p, photo);
    i.kind = format!("photo-{front}");
    i.name = "Display cabinet".into();
    i.surface = Surface::new([255; 3], Finish::Matte);
    i.surface.texture = Some(front);
    i.width = 1200.;
    i.height = 900.;
    i.depth = 600.;
    i
}

fn pair(textured: bool) -> (RgbaImage, RgbaImage) {
    // All silhouettes show a solid box. Only parallax reveals the three
    // inset panels. The second photograph is brighter and two pixels lower.
    let mut left = RgbaImage::new(480, 400);
    let mut right = left.clone();
    for x in 80..400u32 {
        for y in 50..350u32 {
            let shade = if textured {
                let v = (y * 480 + x).wrapping_mul(5767219);
                ((v ^ (v >> 11) ^ (v >> 24)) % 192 + 25) as u8
            } else {
                80
            };
            let shift = if (110..370).contains(&x) && (84..316).contains(&y) {
                if y < 160 {
                    32
                } else if y < 240 {
                    24
                } else {
                    40
                }
            } else {
                48
            };
            left[(x, y)] = Rgba([shade, shade, shade, 255]);
            right[(x - shift, y + 2)] = Rgba([shade + 11, shade + 11, shade + 11, 255]);
        }
    }
    (left, right)
}
fn stereo(p: &mut Project, textured: bool) -> (Item, String) {
    let (a, b) = pair(textured);
    let mut i = base(p, &a);
    let key = put(p, &b);
    let mut layer = DepthLayer::new(PhotoView::Front, false);
    layer.source = Some(DepthSource::Stereo {
        image: key.clone(),
        near: 1000,
        far: 500,
        vertical: 50,
    });
    i.set_depth_layer(layer).unwrap();
    (i, key)
}

#[test]
fn parallel_photos_measure_recesses_in_a_visually_solid_cabinet() {
    let mut p = Project::blank();
    let (mut i, key) = stereo(&mut p, true);
    let (mesh, atlas) = scene::photo_preview_mesh(&i, &p).unwrap();
    // An extrusion side without its own camera must use the solid side of
    // the front photograph's boundary, including the last texture pixel.
    for v in &mesh.vertices {
        if v.normal.x.abs() > 0.9 && v.position.x.abs() > 0.599 {
            let at = (
                (v.uv.x * atlas.width() as f32) as u32,
                (v.uv.y * atlas.height() as f32) as u32,
            );
            assert!(atlas[at][0] >= 25, "{at:?} {:?}", atlas[at]);
        }
    }
    assert!(mesh.triangle_count() <= 32768);
    // Depth is proportional to inverse disparity. Expect the front rail
    // at 0 mm and the shelves at 300, 600 and 120 mm behind that surface.
    for (y, offset) in [(0.856, 0.), (0.694, 0.3), (0.435, 0.6), (0.21, 0.12)] {
        let mut errors = vec![];
        for k in -10..=10 {
            let x = k as f32 * 0.035;
            let hit = mesh.intersect(vec3(x, y, 1.), -Vec3::Z).unwrap();
            errors.push((hit - 0.7 - offset).abs());
        }
        errors.sort_by(f32::total_cmp);
        assert!(errors[19] < 0.018, "y={y} errors={errors:?}");
    }
    bake_photos(&mut p, &mut i).unwrap();
    p.custom.push(i.clone());
    p.add_item(0, &i.kind, Point::ZERO).unwrap();
    let data = storage::bytes(&p).unwrap();
    let mut loaded = storage::decode(std::io::Cursor::new(data)).unwrap();
    assert_eq!(loaded, p);
    assert_eq!(loaded.remove_unused_assets(), 0);
    let mut library = Project::blank();
    library
        .import_catalogue(&loaded.catalogue().unwrap())
        .unwrap();
    assert_eq!(library.assets.len(), 3);
    assert!(library.assets.contains_key(&key));
    assert_eq!(
        scene::furniture_mesh(&library.custom[0], &library)
            .0
            .triangle_count(),
        mesh.triangle_count()
    );
    loaded.assets.remove(&key);
    assert!(loaded.validate().is_err());
}

#[test]
fn untextured_or_misaligned_images_are_rejected_without_inventing_details() {
    let mut p = Project::blank();
    let (mut i, _) = stereo(&mut p, false);
    assert!(matches!(scene::photo_preview_mesh(&i,&p),Err(e) if e.contains("matching details")));
    let mut layer = i.depth_layer(PhotoView::Front, false).unwrap().clone();
    let image = put(&mut p, &RgbaImage::new(128, 96));
    layer.source = Some(DepthSource::Stereo {
        image,
        near: 1000,
        far: 300,
        vertical: 0,
    });
    i.set_depth_layer(layer.clone()).unwrap();
    assert!(
        bake_photos(&mut p, &mut i)
            .unwrap_err()
            .contains("same size")
    );
    layer.opposite = true;
    assert!(i.set_depth_layer(layer.clone()).is_err());
    layer.opposite = false;
    if let Some(DepthSource::Stereo { near, .. }) = &mut layer.source {
        *near = 250;
    }
    assert!(i.set_depth_layer(layer).is_err());
}

#[test]
fn distance_images_and_sculpting_are_symmetric_on_all_six_faces() {
    let mut p = Project::blank();
    let (front, _) = pair(false);
    let mut i = base(&mut p, &front);
    let paint = i.photo_key(PhotoView::Front).unwrap().to_string();
    let map = RgbaImage::from_fn(480, 400, |x, y| {
        let grey = if (144..336).contains(&x) && (100..300).contains(&y) {
            127
        } else {
            255
        };
        Rgba([grey, grey, grey, 255])
    });
    let key = put(&mut p, &map);
    for (view, normal, length) in [
        (PhotoView::Front, Vec3::Z, 0.6),
        (PhotoView::Side, Vec3::X, 1.2),
        (PhotoView::Top, Vec3::Y, 0.9),
    ] {
        if view != PhotoView::Front {
            i.set_photo_view(view, Some(paint.clone())).unwrap();
        }
        for opposite in [false, true] {
            let dir = if opposite { -normal } else { normal };
            let mut layer = DepthLayer::new(view, opposite);
            layer.source = Some(DepthSource::Map {
                image: key.clone(),
                invert: false,
            });
            i.set_depth_layer(layer.clone()).unwrap();
            let at = vec3(0., 0.45, 0.) + dir * 2.;
            let hit = |i: &Item| {
                let (mesh, _) = scene::photo_preview_mesh(i, &p).unwrap();
                mesh.intersect(at, -dir).unwrap()
            };
            assert!((hit(&i) - 2.).abs() < 0.015, "{view:?} {opposite}");
            layer.strokes.push(DepthStroke {
                inset: 2500,
                radius: 1000,
                points: vec![[5000, 5000]],
            });
            i.set_depth_layer(layer).unwrap();
            assert!((hit(&i) - (2. - length * 0.25)).abs() < 0.015);
            i.set_depth_layer(DepthLayer::new(view, opposite)).unwrap();
        }
        if view != PhotoView::Front {
            i.set_photo_view(view, None).unwrap();
        }
    }
    assert!(i.photo_views.is_none());
    assert_eq!(i.surface.texture, Some(paint));
}

#[test]
fn automatic_stereo_finds_reference_planes_and_vertical_drift() {
    let mut p = Project::blank();
    let (mut i, key) = stereo(&mut p, true);
    let mut layer = DepthLayer::new(PhotoView::Front, false);
    layer.source = Some(DepthSource::Stereo {
        image: key,
        near: 0,
        far: 0,
        vertical: 0,
    });
    i.set_depth_layer(layer).unwrap();
    let (mesh, _) = scene::photo_preview_mesh(&i, &p).unwrap();
    for (y, offset) in [(0.856, 0.), (0.694, 0.3), (0.435, 0.6), (0.21, 0.12)] {
        let hit = mesh.intersect(vec3(0., y, 1.), -Vec3::Z).unwrap();
        assert!(
            (hit - 0.7 - offset).abs() < 0.018,
            "y={y} wanted {offset} got {}",
            hit - 0.7
        );
    }
}

#[test]
fn rounded_surface_keeps_measurements_and_has_continuous_normals() {
    let mut p = Project::blank();
    let radius = |x: u32, y: u32| ((x as f32 - 127.5) / 120.).hypot((y as f32 - 127.5) / 120.);
    let front = RgbaImage::from_fn(256, 256, |x, y| {
        if radius(x, y) < 1. {
            Rgba([90, 152, 146, 255])
        } else {
            Rgba([0; 4])
        }
    });
    let map = RgbaImage::from_fn(256, 256, |x, y| {
        let v = ((1. - radius(x, y).powi(2)).max(0.).sqrt() * 127. + 128.).round() as u8;
        Rgba([v, v, v, 255])
    });
    let mut i = base(&mut p, &front);
    let key = put(&mut p, &map);
    for opposite in [false, true] {
        let mut layer = DepthLayer::new(PhotoView::Front, opposite);
        layer.source = Some(DepthSource::Map {
            image: key.clone(),
            invert: false,
        });
        i.set_depth_layer(layer).unwrap();
    }
    i.set_photo_smoothing(true).unwrap();
    let (mesh, _) = scene::photo_preview_mesh(&i, &p).unwrap();
    let (a, b) = mesh.bounds();
    assert!(a.distance(vec3(-0.6, 0., -0.3)) < 1e-5);
    assert!(b.distance(vec3(0.6, 0.9, 0.3)) < 1e-5);
    assert!(mesh.triangle_count() <= 32768);
    assert!(mesh.triangle_count() > 1000);
    let center = (a + b) * 0.5;
    let radius = (b - a) * 0.5;
    let mut matches = 0;
    for v in &mesh.vertices {
        let q = (v.position - center) / radius;
        assert!((q.length() - 1.).abs() < 0.067);
        let expected = (q / radius).normalize();
        if v.normal.dot(expected) > 0.88 {
            matches += 1;
        }
        assert!(v.normal.is_finite() && v.normal.length() > 0.999);
    }
    assert!(
        matches * 100 > mesh.vertices.len() * 95,
        "{matches} / {}",
        mesh.vertices.len()
    );
    bake_photos(&mut p, &mut i).unwrap();
    p.custom.push(i.clone());
    p.add_item(0, &i.kind, Point::ZERO).unwrap();
    let reload = storage::decode(std::io::Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    assert!(reload.levels[0].items[0].smooth_photo());
    assert_eq!(
        scene::furniture_mesh(&i, &p).0.triangle_count(),
        mesh.triangle_count()
    );
}
