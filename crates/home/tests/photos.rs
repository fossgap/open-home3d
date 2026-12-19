use glam::{Vec3, vec3};
use home_model::{exchange::*, *};
use image::{Rgba, RgbaImage};

fn silhouette(p: &mut Project, color: Paint, inside: impl Fn(u32, u32) -> bool) -> String {
    let img = RgbaImage::from_fn(96, 96, |x, y| {
        if inside(x, y) {
            Rgba([color[0], color[1], color[2], 255])
        } else {
            Rgba([0; 4])
        }
    });
    p.asset(
        png(&img).unwrap(),
        "source".into(),
        "image/png",
        "Test",
        "Owned",
    )
    .unwrap()
}
fn table() -> (Project, Item) {
    let mut p = Project::blank();
    let mut i = make("block", 0, Point::ZERO).unwrap();
    // Coloured orthographic views of a table, each cropped differently.
    let front = silhouette(&mut p, [165, 44, 55], |x, y| {
        (8..88).contains(&x) && (8..88).contains(&y) && (y < 18 || !(18..78).contains(&x))
    });
    let side = silhouette(&mut p, [32, 155, 52], |x, y| {
        (12..84).contains(&x) && (16..80).contains(&y) && (y < 24 || !(21..75).contains(&x))
    });
    i.kind = format!("photo-{front}");
    i.name = "Worktable".into();
    i.surface = Surface::new([255; 3], Finish::Matte);
    i.surface.texture = Some(front);
    i.width = 1600.;
    i.height = 800.;
    i.depth = 700.;
    i.set_photo_view(PhotoView::Side, Some(side)).unwrap();
    (p, i)
}
#[test]
fn separate_legs_with_registered_side_and_top_textures() {
    let (mut p, mut i) = table();
    let top = silhouette(&mut p, [33, 65, 215], |x, y| {
        (8..88).contains(&x)
            && (9..87).contains(&y)
            && !((36..60).contains(&x) && (31..65).contains(&y))
    });
    i.set_photo_view(PhotoView::Top, Some(top)).unwrap();
    let (preview, atlas) = scene::photo_preview_mesh(&i, &p).unwrap();
    let [red, green, blue] = [(100, 100), (292, 100), (100, 220)].map(|k| atlas[k].0);
    assert_eq!(red, [165, 44, 55, 255]);
    assert_eq!(green, [32, 155, 52, 255]);
    assert_eq!(blue, [33, 65, 215, 255]);
    let (lo, hi) = preview.bounds();
    assert!(lo.distance(vec3(-0.8, 0., -0.35)) < 1e-6);
    assert!(hi.distance(vec3(0.8, 0.8, 0.35)) < 1e-6);
    assert!(preview.intersect(vec3(-2., 0.35, 0.), Vec3::X).is_none());
    assert!(preview.intersect(vec3(0., 0.35, -1.), Vec3::Z).is_none());
    for x in [-0.71, 0.71] {
        for z in [-0.31, 0.31] {
            let from_floor = preview.intersect(vec3(x, -1., z), Vec3::Y).unwrap();
            assert!((from_floor - 1.).abs() < 1e-6);
        }
    }
    assert!(preview.intersect(vec3(0., 1., 0.), -Vec3::Y).is_none());
    assert!(preview.intersect(vec3(0.4, 1., 0.), -Vec3::Y).is_some());
    assert!(
        preview.triangle_count() <= 120,
        "{}",
        preview.triangle_count()
    );
    // Each face must use the matching part of the one colour map.
    for v in &preview.vertices {
        assert!(v.normal.length() > 0.99);
        assert_eq!(v.uv.x > 0.5, v.normal.x.abs() > 0.9);
        assert_eq!(v.uv.y > 0.5, v.normal.y.abs() > 0.9);
    }
    bake_photos(&mut p, &mut i).unwrap();
    assert_eq!(i.asset_keys().count(), 4);
    p.custom.push(i.clone());
    p.add_item(0, &i.kind, pt(1200., 500.)).unwrap();
    let bytes = storage::bytes(&p).unwrap();
    let mut q = storage::decode(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(q, p);
    assert_eq!(q.remove_unused_assets(), 0);
    let mut library = Project::blank();
    library.import_catalogue(&q.catalogue().unwrap()).unwrap();
    assert_eq!(library.assets.len(), 4);
    assert_eq!(
        scene::furniture_mesh(&library.custom[0], &library)
            .0
            .triangle_count(),
        preview.triangle_count()
    );
    let source = i.photo_key(PhotoView::Top).unwrap();
    q.assets.remove(source);
    assert!(q.validate().is_err());
}

#[test]
fn reverse_side_and_remove_it_without_losing_the_original() {
    let (mut p, mut i) = table();
    let front = i.photo_key(PhotoView::Front).unwrap().to_string();
    let side = silhouette(&mut p, [12, 15, 167], |x, y| {
        (10..86).contains(&x) && (12..84).contains(&y) && (x < 18 || y < 21)
    });
    i.set_photo_view(PhotoView::Side, Some(side)).unwrap();
    for reversed in [false, true] {
        i.photo_views
            .as_mut()
            .unwrap()
            .side
            .as_mut()
            .unwrap()
            .reversed = reversed;
        let (part, _) = scene::photo_preview_mesh(&i, &p).unwrap();
        let distance = part.intersect(vec3(-0.71, 0.33, 1.), -Vec3::Z).unwrap();
        assert_eq!(distance > 1., reversed);
    }
    i.set_photo_view(PhotoView::Side, None).unwrap();
    assert_eq!(i.surface.texture, Some(front));
    assert!(i.photo_views.is_none());
    assert!(i.valid());
}

#[test]
fn brush_keeps_or_removes_material_and_replays_undo_exactly() {
    let image = RgbaImage::from_pixel(100, 100, Rgba([80, 30, 30, 255]));
    let mut mask = PhotoMask {
        outline: vec![[0, 0], [10000, 0], [10000, 10000], [0, 10000]],
        ..Default::default()
    };
    let original = photo_strips(&image, &mask);
    mask.corrections.push(Retouch {
        keep: false,
        radius: 500,
        points: vec![[1000, 5000], [9000, 5000]],
    });
    assert!(mask.valid());
    let inside = |m: &PhotoMask| {
        photo_strips(&image, m)
            .iter()
            .any(|&[a, b, c, d]| a <= 0.5 && b >= 0.5 && c <= 0.5 && d >= 0.5)
    };
    assert!(!inside(&mask));
    mask.corrections.push(Retouch {
        keep: true,
        radius: 600,
        points: vec![[5000, 5000]],
    });
    assert!(inside(&mask));
    mask.corrections.pop();
    assert!(!inside(&mask));
    mask.corrections.pop();
    assert_eq!(photo_strips(&image, &mask), original);
    mask.corrections.push(Retouch {
        keep: true,
        radius: 300,
        points: vec![[10001, 5000]],
    });
    assert!(!mask.valid());
}
