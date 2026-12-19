use home_model::{exchange::*, scene::*, *};
use std::collections::BTreeSet;
use std::io::Cursor;

#[test]
fn material_samples_are_unique_deterministic_and_backed_by_portable_settings() {
    let mut p = Project::blank();
    let mut labels = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for finish in Finish::ALL {
        let mut surface = Surface::new([184, 162, 154], finish);
        assert!(labels.insert(finish.label()));
        assert!((0.0..=1.).contains(&finish.roughness()));
        assert!((0.0..=1.).contains(&finish.metallic()));
        assert!((0.0..=1.).contains(&finish.reflection()));
        assert_eq!(finish.textured(), pattern(finish).is_some());
        if finish.textured() {
            let image = pattern(finish).unwrap();
            assert!(seen.insert(storage::digest(image.as_raw())), "{finish:?}");
            let a = finish_preview(finish);
            assert_eq!(a, finish_preview(finish));
            assert_eq!(a.dimensions(), (64, 64));
            surface.repeat = Some([1200., 900.]);
        }
        p.swatches.push(Swatch {
            name: finish.label().to_string(),
            category: "Samples".into(),
            surface,
        });
    }
    let copy = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    assert_eq!(copy.swatches, p.swatches);
}
#[test]
fn exports_keep_measured_repeat_and_finish_properties() {
    let mut p = Project::prototype();
    let material = &mut p.levels[0].rooms[0].surface;
    material.finish = Finish::Marble;
    material.repeat = Some([2000., 1000.]);
    p.levels[0].walls[0].surface.finish = Finish::Brass;
    let scene = Scene::build(&p, 0);
    let floor = scene
        .parts
        .iter()
        .find(|f| f.surface.finish == Finish::Marble)
        .unwrap();
    for v in floor.vertices.iter().filter(|v| v.normal.y > 0.99) {
        assert!((v.uv.x - v.position.x / 2.).abs() < 1e-5);
        assert!((v.uv.y - v.position.z).abs() < 1e-5);
    }
    let data = gltf(&p, &scene, false).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&data).unwrap();
    let materials = doc["materials"].as_array().unwrap();
    assert_eq!(materials.len(), scene.parts.len());
    for (idx, (part, m)) in scene.parts.iter().zip(materials).enumerate() {
        let s = &m["pbrMetallicRoughness"];
        assert!(
            (s["metallicFactor"].as_f64().unwrap() as f32 - part.surface.finish.metallic()).abs()
                < 1e-6
        );
        assert!(
            (s["roughnessFactor"].as_f64().unwrap() as f32 - part.surface.finish.roughness()).abs()
                < 1e-6
        );
        if part.surface.finish.textured() {
            assert!(s.get("baseColorTexture").is_some());
            if !part.role.is_glass() {
                let n = m["normalTexture"]["index"].as_u64().unwrap() as usize;
                assert_ne!(s["baseColorTexture"]["index"], n);
                assert!(doc["images"][n]["bufferView"].is_number());
                let tangent = doc["meshes"][idx]["primitives"][0]["attributes"]["TANGENT"]
                    .as_u64()
                    .unwrap() as usize;
                assert_eq!(doc["accessors"][tangent]["count"], part.vertices.len());
                assert_eq!(doc["accessors"][tangent]["type"], "VEC4");
            }
        }
    }
}

#[test]
fn pattern_relief_uses_unit_normals_and_leaves_custom_photographs_alone() {
    for f in Finish::ALL {
        let mut s = Surface::new([230; 3], f);
        let image = normal_map(&s);
        assert_eq!(image.is_some(), f.textured());
        if let Some(map) = image {
            let mut varied = false;
            for pixel in map.pixels().step_by(17) {
                let [r, g, b, a] = pixel.0;
                let [x, y, z] = [r, g, b].map(|c| c as f32 / 127.5 - 1.);
                assert!(
                    ((x * x + y * y + z * z).sqrt() - 1.).abs() < 0.008 && z > 0.45 && a == 255,
                    "{f:?}"
                );
                varied |= (r.abs_diff(128)).max(g.abs_diff(128)) > 3;
            }
            assert!(varied, "{f:?}");
        }
        s.texture = Some("photograph".into());
        assert!(normal_map(&s).is_none());
    }
}

#[test]
fn normal_basis_tracks_rotated_and_mirrored_coordinates() {
    use glam::{Vec2, Vec3};
    let mut tri = [Vec3::ZERO, Vec3::X, Vec3::Y].map(|position| Vertex {
        position,
        normal: Vec3::Z,
        uv: position.truncate(),
        color: [255; 3],
        diffuser: false,
    });
    assert_eq!(tangent(&tri, Vec3::Z), [1., 0., 0., 1.]);
    tri[1].uv = Vec2::Y;
    tri[2].uv = Vec2::X;
    assert_eq!(tangent(&tri, Vec3::Z), [0., 1., 0., -1.]);
    tri[1].uv = Vec2::ZERO;
    let [x, y, z, w] = tangent(&tri, Vec3::Z);
    assert!((x * x + y * y - 1.).abs() < 1e-5 && z == 0. && w.abs() == 1.);
}
