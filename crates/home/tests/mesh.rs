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
                diffuser: false,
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
    for (binary, name) in [
        (true, "panels.glb"),
        (false, "panels.gltf"),
        (false, "panels.zip"),
    ] {
        let path = dir.path().join(name);
        let data = if name.ends_with(".zip") {
            obj_bundle(&source, &scene).unwrap()
        } else {
            gltf(&source, &scene, binary).unwrap()
        };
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

fn wavefront_bundle(materials: &str, model: &str, other: &[(&str, Vec<u8>)]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, data) in [
        ("interior/test.obj", model.as_bytes()),
        ("interior/paint.mtl", materials.as_bytes()),
    ]
    .into_iter()
    .chain(other.iter().map(|(key, bytes)| (*key, bytes.as_slice())))
    {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn obj_material_library_and_maps_stay_portable_through_the_catalogue() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Seat.zip");
    let obj = "mtllib paint.mtl\nv -1 0 0\nv 1 0 0\nv 0 2 0\nv 0 1 1\nvt 0 0\nvt 1 0\nvt .5 1\nusemtl weave\nf 1/1 2/2 3/3\nusemtl base\nf 1 2 4";
    let mtl = "newmtl weave\nKd 1 1 1\nmap_Kd tex/linen.png\nnewmtl base\nKd 1 0 0";
    let pic = png(&RgbaImage::from_pixel(8, 8, Rgba([20, 99, 51, 255]))).unwrap();
    let data = wavefront_bundle(mtl, obj, &[("interior/tex/linen.png", pic)]);
    fs::write(&path, &data).unwrap();
    let mut source = Project::blank();
    let key = import_mesh(&mut source, &path, [600., 500., 800.]).unwrap();
    let mut other = Project::blank();
    other.import_catalogue(&source).unwrap();
    assert_eq!(other.assets.len(), 2);
    let id = other
        .add_item(
            0,
            other.custom[0].library_key().to_string().as_str(),
            Point::ZERO,
        )
        .unwrap();
    assert_eq!(source.custom[0].kind, key);
    let archive = storage::bytes(&other).unwrap();
    fs::remove_file(path).unwrap();
    let reopened = storage::decode(Cursor::new(archive)).unwrap();
    let item = reopened.levels[0].item(id).unwrap();
    assert_eq!(
        reopened.assets[item.model.as_ref().unwrap()]
            .bytes
            .as_slice(),
        data.as_slice()
    );
    let part = furniture_mesh(item, &reopened).0;
    assert_eq!(part.vertices.len(), 6);
    let image = image_for(&reopened, &part.surface).unwrap();
    for (idx, v) in part.vertices.iter().enumerate() {
        let x = (v.uv.x * image.width() as f32) as u32;
        let y = (v.uv.y * image.height() as f32) as u32;
        if idx < 3 {
            assert_eq!(image[(x, y)].0, [20, 99, 51, 255]);
            assert_eq!(v.color, [255; 3]);
        } else {
            assert_eq!(image[(x, y)].0, [255; 4]);
            assert_eq!(v.color, [255, 0, 0]);
        }
    }
}

#[test]
fn obj_zip_ignores_external_files_and_rejects_ambiguous_models() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.zip");
    let obj = "mtllib ../outside.mtl\nv 0 0 0\nv 0 1 0\nv 1 0 0\nusemtl wood\nf 1 2 3";
    let mtl = "newmtl wood\nKd 0 0 1";
    let data = wavefront_bundle("", obj, &[("outside.mtl", mtl.as_bytes().to_vec())]);
    fs::write(&path, data).unwrap();
    let mut p = Project::blank();
    import_mesh(&mut p, &path, [1000.; 3]).unwrap();
    let vertices = model_vertices(&p.assets[p.custom[0].model.as_ref().unwrap()]).unwrap();
    assert!(vertices.iter().all(|v| v.color == [255; 3]));
    fs::write(
        &path,
        wavefront_bundle(mtl, obj, &[("Second.OBJ", obj.as_bytes().to_vec())]),
    )
    .unwrap();
    assert!(
        import_mesh(&mut p, &path, [1000.; 3])
            .unwrap_err()
            .contains("exactly one")
    );
}

#[test]
fn separate_panes_move_with_the_frame_and_survive_all_textured_formats() {
    let source = "v -1 0 0\nv 1 0 0\nv 1 2 0\nv -1 2 0\ng trim\nf 1 2 3\ng sweethome3d_window_pane_on_hinge_1\nf 3 4 1";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("partition.obj");
    fs::write(&path, source).unwrap();
    let mut p = Project::blank();
    let key = import_mesh(&mut p, &path, [2000., 60., 2000.]).unwrap();
    let id = p.add_item(0, &key, pt(1200., 500.)).unwrap();
    let initial = Scene::build(&p, 0);
    let inspect = |scene: &Scene, center: f32| {
        let mut generations = vec![];
        for glass in [false, true] {
            let parts: Vec<_> = scene
                .parts
                .iter()
                .filter(|part| part.id == id && part.role.is_glass() == glass)
                .collect();
            assert_eq!(parts.len(), 1);
            let part = parts[0];
            assert_eq!(part.triangle_count(), 1);
            let (lo, hi) = part.bounds();
            assert!(((lo.x + hi.x) / 2. - center).abs() < 0.0001);
            generations.push(part.generation);
        }
        generations
    };
    let before = inspect(&initial, 1.2);
    let previous = p.levels[0].clone();
    p.add_wall(0, Point::ZERO, pt(5000., 0.));
    let reused = Scene::update(&p, 0, Some((previous, initial)));
    assert_eq!(inspect(&reused, 1.2), before);
    let previous = p.levels[0].clone();
    p.levels[0].items[0].pos.x = 2100.;
    let mut scene = Scene::update(&p, 0, Some((previous, reused)));
    assert!(inspect(&scene, 2.1).iter().all(|n| !before.contains(n)));
    scene.parts.retain(|part| part.id == id);
    for (name, data) in [
        ("window.glb", gltf(&p, &scene, true).unwrap()),
        ("window.gltf", gltf(&p, &scene, false).unwrap()),
        ("window.zip", obj_bundle(&p, &scene).unwrap()),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, data).unwrap();
        let mut q = Project::blank();
        let key = import_mesh(&mut q, &path, [2000., 60., 2000.]).unwrap();
        assert_eq!(q.add_item(0, &key, pt(1300., 0.)).unwrap(), id);
        inspect(&Scene::build(&q, 0), 1.3);
    }
}

#[test]
fn authored_normals_survive_a_round_trip_and_resize_with_the_mesh() {
    use glam::{Vec3, vec3};
    let mut p = Project::blank();
    let mut scene = Scene::default();
    let mut part = Part::new(p.id(), &Surface::new([255; 3], Finish::Matte));
    let input = [vec3(0.25, -2., 1.), vec3(-0.3, -1., 1.), vec3(0., -3., 1.)];
    for (point, n) in [Vec3::ZERO, Vec3::X * 2., vec3(0., 1., 3.)]
        .into_iter()
        .zip(input)
    {
        part.vertices.push(Vertex {
            position: point,
            normal: n.normalize(),
            color: [255; 3],
            diffuser: false,
            uv: glam::Vec2::ZERO,
        });
    }
    scene.parts.push(part);
    let dir = tempfile::tempdir().unwrap();
    let gltf_json = gltf(&p, &scene, false).unwrap();
    let mut reflected: Value = serde_json::from_slice(&gltf_json).unwrap();
    reflected["nodes"][0]["scale"] = json!([-1., 1., 1.]);
    for (filename, bytes, mirror) in [
        (
            "reflect.gltf",
            serde_json::to_vec(&reflected).unwrap(),
            true,
        ),
        ("surface.gltf", gltf_json, false),
        ("surface.glb", gltf(&p, &scene, true).unwrap(), false),
        ("surface.obj", obj(&p, &scene).into_bytes(), false),
        ("surface.zip", obj_bundle(&p, &scene).unwrap(), false),
    ] {
        let path = dir.path().join(filename);
        fs::write(&path, bytes).unwrap();
        let mut q = Project::blank();
        let key = import_mesh(&mut q, &path, [4000., 1500., 500.]).unwrap();
        let id = q.add_item(0, &key, Point::ZERO).unwrap();
        q.levels[0].items[0].angle = 60.;
        let scene = Scene::all_levels(&q);
        let part = scene.parts.iter().find(|p| p.id == id).unwrap();
        assert_eq!(part.vertices.len(), 3);
        let rotation = glam::Mat3::from_rotation_y(-60f32.to_radians());
        let scale = vec3(if mirror { -2. } else { 2. }, 0.5, 0.5);
        for (k, v) in part.vertices.iter().enumerate() {
            let n = input[if mirror { [0, 2, 1][k] } else { k }];
            let expected = rotation * (n / scale).normalize();
            assert!(
                expected.distance(v.normal) < 1e-5,
                "{filename} {k} {expected} != {}",
                v.normal
            );
        }
    }
}

#[test]
fn obj_smooth_groups_use_shared_indices_and_respect_explicit_normals() {
    let source=b"v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nvn 1 0 0\ns 4\nf 1 2 3//-1\nf 1 4 2\ns off\nf 1 3 4\n";
    let v = model_vertices(&asset(source.to_vec(), "model/obj")).unwrap();
    let n = glam::vec3(0., 1., 1.).normalize();
    for i in [0, 1, 3, 5] {
        assert!(v[i].normal.distance(n) < 1e-6)
    }
    assert_eq!(v[2].normal, glam::Vec3::X);
    assert_eq!(v[4].normal, glam::Vec3::Y);
    assert_eq!(v[6].normal, glam::Vec3::ZERO);
}

#[test]
fn self_lit_panels_keep_distinct_colours_and_emissive_strength_after_storage() {
    let dir = tempfile::tempdir().unwrap();
    let (source, mut scene) = textile_fixture();
    let light = [
        glam::vec3(3.2, 0.2, 0.1),
        glam::vec3(0., 0.125, 0.75),
        glam::Vec3::ZERO,
    ];
    for (p, n) in scene.parts.iter_mut().zip(light) {
        p.emission = n
    }
    for (file, data) in [
        ("lights.glb", gltf(&source, &scene, true).unwrap()),
        ("lights.gltf", gltf(&source, &scene, false).unwrap()),
        ("lights.zip", obj_bundle(&source, &scene).unwrap()),
    ] {
        let path = dir.path().join(file);
        fs::write(&path, data).unwrap();
        let mut p = Project::blank();
        let kind = import_mesh(&mut p, &path, [3000., 100., 1000.]).unwrap();
        let id = p.add_item(0, &kind, Point::ZERO).unwrap();
        let q = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
        let saved = Scene::all_levels(&q);
        assert!(saved.lights.is_empty());
        let panels: Vec<_> = saved.parts.iter().filter(|p| p.id == id).collect();
        assert_eq!(panels.len(), 3, "{file}");
        for part in panels {
            let at = (part.bounds().0.x + 1.5).round() as usize;
            assert!(
                part.emission.distance(light[at]) < 1e-5,
                "{file} {at} {:?}",
                part.emission
            );
        }
        let json: Value = serde_json::from_slice(&gltf(&q, &saved, false).unwrap()).unwrap();
        assert!(json["materials"].as_array().unwrap().iter().any(|m| {
            m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"]
                .as_f64()
                .is_some_and(|s| (s - 3.2).abs() < 0.0001)
        }));
    }
}
