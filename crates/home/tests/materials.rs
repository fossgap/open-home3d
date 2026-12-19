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
    for (part, m) in scene.parts.iter().zip(materials) {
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
        }
    }
}
