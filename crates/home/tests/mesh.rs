use home_model::{exchange::*, scene::*, *};
use image::{Rgba, RgbaImage};
use serde_json::{Value, json};
use std::fs;
use std::io::Cursor;

fn asset(bytes: Vec<u8>, media: &str) -> Asset {
    Asset {
        name: "object".into(),
        media: media.into(),
        source: "Test".into(),
        license: "Test".into(),
        credit: "Test".into(),
        bytes: bytes.into(),
    }
}
#[test]
fn obj_preserves_paint_texture_coordinates_and_relative_indices() {
    let data=b"v -1 0 0 1 0 0\nv 1 0 0 0 1 0\nv 0 2 0 0 0 1\nvt 0 0\nvt 1 0\nvt .5 1\nf -3/1 -2/2 -1/-1\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Flag.obj");
    fs::write(&path, data).unwrap();
    let mut p = Project::blank();
    let kind = import_mesh(&mut p, &path, [2000., 100., 2000.]).unwrap();
    let id = p.add_item(0, &kind, Point::ZERO).unwrap();
    let item = p.levels[0].item(id).unwrap();
    let mesh = furniture_mesh(item, &p).0;
    assert_eq!(
        mesh.vertices.iter().map(|v| v.color).collect::<Vec<_>>(),
        [[255, 0, 0], [0, 255, 0], [0, 0, 255]]
    );
    assert_eq!(mesh.vertices[0].uv, glam::vec2(0., 1.));
    assert_eq!(mesh.vertices[2].uv, glam::vec2(0.5, 0.));
    assert_eq!(mesh.vertices[0].position, glam::vec3(-1., 0., 0.));
    assert_eq!(mesh.vertices[2].position, glam::vec3(0., 2., 0.));
    let thumb = home_model::render::thumbnail(&mesh, 80, 80, false);
    assert!(thumb.pixels().any(|p| p[0] > 25 && p[1] > 25 && p[2] > 25));
    for malformed in [
        "v 0 0 0\nf 1 1 1",
        "v 0 0 0\nf -2 -1 1",
        "v 0 0 0\nf 1/100 1 1",
        "v 0 0 0\nf 0 1 1",
    ] {
        assert!(model_vertices(&asset(malformed.into(), "model/obj")).is_err());
    }
}

fn textile_fixture() -> (Project, Scene) {
    let mut p = Project::blank();
    let mut scene = Scene::default();
    for (n, color) in [[255, 0, 0, 255], [0, 100, 255, 255], [255; 4]]
        .into_iter()
        .enumerate()
    {
        let mut paint = Surface::new([255, 188, 128], Finish::Matte);
        if n != 2 {
            let image = RgbaImage::from_pixel(8, 8, Rgba(color));
            paint.texture = Some(
                p.asset(
                    png(&image).unwrap(),
                    format!("map{n}.png"),
                    "image/png",
                    "Test",
                    "Owned",
                )
                .unwrap(),
            );
        }
        let mut part = Part::new(p.id(), &paint);
        for (u, v) in [(0., 0.), (1., 0.), (0., 1.)] {
            part.vertices.push(Vertex {
                position: glam::vec3(u + n as f32, v, 0.),
                uv: glam::vec2(u, v),
                color: part.surface.color,
                normal: glam::Vec3::Z,
            });
        }
        scene.parts.push(part);
    }
    (p, scene)
}
#[test]
fn multiple_embedded_materials_share_a_portable_atlas() {
    let dir = tempfile::tempdir().unwrap();
    let (source, scene) = textile_fixture();
    for (binary, name) in [(true, "panels.glb"), (false, "panels.gltf")] {
        let path = dir.path().join(name);
        let data = gltf(&source, &scene, binary).unwrap();
        fs::write(&path, &data).unwrap();
        let mut p = Project::blank();
        let key = import_mesh(&mut p, &path, [3000., 300., 1000.]).unwrap();
        let id = p.add_item(0, &key, Point::ZERO).unwrap();
        let q = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
        let item = q.levels[0].item(id).unwrap();
        let part = furniture_mesh(item, &q).0;
        let atlas = image_for(&q, &part.surface).unwrap();
        assert_eq!(*q.assets[item.model.as_ref().unwrap()].bytes, data);
        for (tri, expect) in
            part.vertices
                .chunks_exact(3)
                .zip([[255, 0, 0, 255], [0, 100, 255, 255], [255; 4]])
        {
            assert_eq!(tri[0].color, [255, 188, 128]);
            let pos = (tri[0].uv + tri[1].uv + tri[2].uv) / 3.;
            let pixel = atlas[(
                (pos.x * atlas.width() as f32) as u32,
                (pos.y * atlas.height() as f32) as u32,
            )];
            assert_eq!(pixel.0, expect)
        }
    }
}
#[test]
fn invalid_accessors_and_external_assets_are_rejected_without_changing_the_library() {
    let (source, scene) = textile_fixture();
    let valid: Value = serde_json::from_slice(&gltf(&source, &scene, false).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.gltf");
    let mut p = Project::blank();
    for (pointer, value) in [
        ("/accessors/0/componentType", json!(5123)),
        ("/accessors/2/componentType", json!(5125)),
        ("/accessors/3/type", json!("VEC3")),
        ("/accessors/2/count", json!(99999999)),
        ("/buffers/0/uri", json!("external.bin")),
        ("/images/0", json!({"uri":"external.png"})),
        ("/bufferViews/0/byteOffset", json!(u64::MAX)),
        ("/nodes/0", json!({"mesh":0,"children":[0]})),
    ] {
        let mut doc = valid.clone();
        *doc.pointer_mut(pointer).unwrap() = value;
        fs::write(&path, doc.to_string()).unwrap();
        assert!(
            import_mesh(&mut p, &path, [1000.; 3]).is_err(),
            "accepted {pointer}"
        );
        assert_eq!(p, Project::blank())
    }
}

#[test]
fn dense_models_are_reduced_for_editing_and_keep_the_original() {
    use std::fmt::Write as _;
    let n = 160;
    let mut grid = String::new();
    for y in 0..=n {
        for x in 0..=n {
            writeln!(grid, "v {x} {y} 0").unwrap();
        }
    }
    for y in 0..n {
        for x in 0..n {
            let i = y * (n + 1) + x + 1;
            writeln!(grid, "f {i} {} {} {}", i + 1, i + n + 2, i + n + 1).unwrap();
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dense.obj");
    fs::write(&path, &grid).unwrap();
    let mut p = Project::blank();
    let key = import_mesh(&mut p, &path, [1000.; 3]).unwrap();
    let id = p.add_item(0, &key, Point::ZERO).unwrap();
    let original = &p.assets[p.levels[0].item(id).unwrap().model.as_ref().unwrap()];
    assert_eq!(original.bytes.as_slice(), grid.as_bytes());
    assert_eq!(model_triangles(original).unwrap().len() / 3, 2 * n * n);
    p.add_item(0, &key, pt(3000., 0.)).unwrap();
    let scene = Scene::build(&p, 0);
    assert!(scene.warnings.is_empty());
    assert_eq!(scene.parts.len(), 2);
    assert!((2000..=80000).contains(&scene.triangles()));
    let before = scene.parts[0].generation;
    let old = p.levels[0].clone();
    p.levels[0].items[1].pos.y += 500.;
    let scene = Scene::update(&p, 0, Some((old, scene)));
    assert_eq!(scene.parts[0].generation, before);
    assert!((scene.parts[1].bounds().0.z - 0.5).abs() < 0.01);
}
