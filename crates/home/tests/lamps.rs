use glam::{Vec3, vec3};
use home_model::{exchange::*, render::*, scene::*, *};
use std::io::{Cursor, Read};

#[test]
fn only_the_diffuser_glows_at_both_detail_levels() {
    for entry in CATALOG.iter().filter(|e| e.category == "Lighting") {
        let mut p = Project::blank();
        p.add_item(0, entry.key, pt(3000., 4000.)).unwrap();
        let item = &mut p.levels[0].items[0];
        item.angle = 62.;
        item.surface.color = [254; 3];
        item.lamp = Some(LampSettings {
            power: 50,
            color: [0, 0, 255],
        });
        let item = item.clone();
        let original = furniture_mesh(&item, &p).0;
        let low = distant_furniture(&item, &p).unwrap();
        let scene = Scene::build(&p, 0);
        assert_eq!(scene.parts.len(), 2, "{}", entry.key);
        assert_eq!(original.triangle_count(), scene.triangles());
        let mut far = 0;
        for (index, part) in scene.parts.iter().enumerate() {
            let small = part.distant(&item, &p).unwrap();
            far += small.triangle_count();
            for component in [&small, part] {
                assert!(
                    component
                        .vertices
                        .iter()
                        .all(|v| v.diffuser == (index == 1))
                );
                assert_eq!(
                    component.emission,
                    if index == 1 {
                        vec3(0., 0., 0.85)
                    } else {
                        Vec3::ZERO
                    }
                );
            }
        }
        assert_eq!(low.triangle_count(), far);
        let before = p.levels[0].clone();
        p.levels[0].items[0].lamp.as_mut().unwrap().power = 0;
        let dark = Scene::update(&p, 0, Some((before, scene)));
        assert!(dark.lights.is_empty());
        assert_eq!(dark.triangles(), original.triangle_count());
        assert!(dark.parts.iter().all(|part| part.emission == Vec3::ZERO));
    }
}

#[test]
fn physical_exports_keep_a_separate_bulb_material_and_place_the_light_at_height() {
    let mut p = Project::blank();
    p.add_item(0, "task-lamp", pt(2000., 1000.)).unwrap();
    p.levels[0].elevation = 3000.;
    let item = &mut p.levels[0].items[0];
    item.angle = 90.;
    item.lamp = Some(LampSettings {
        power: 250,
        color: [0, 255, 0],
    });
    let scene = Scene::all_levels(&p);
    let doc: serde_json::Value = serde_json::from_slice(&gltf(&p, &scene, false).unwrap()).unwrap();
    assert_eq!(
        doc["extensionsUsed"],
        serde_json::json!(["KHR_materials_emissive_strength", "KHR_lights_punctual"])
    );
    let mats = doc["materials"].as_array().unwrap();
    assert!(mats[0].get("emissiveFactor").is_none());
    assert_eq!(mats[1]["emissiveFactor"], serde_json::json!([0., 1., 0.]));
    assert_eq!(
        mats[1]["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        4.25
    );
    let lamp = &doc["extensions"]["KHR_lights_punctual"]["lights"][0];
    assert_eq!(lamp["color"], serde_json::json!([0., 1., 0.]));
    assert!((lamp["intensity"].as_f64().unwrap() - 159.155).abs() < 0.01);
    let node = &doc["nodes"][2];
    assert_eq!(node["extensions"]["KHR_lights_punctual"]["light"], 0);
    assert_eq!(
        node["translation"],
        serde_json::json!(scene.lights[0].position.to_array())
    );
    assert!(scene.lights[0].position.y > 3.);
    let mut bundle = zip::ZipArchive::new(Cursor::new(obj_bundle(&p, &scene).unwrap())).unwrap();
    let mut mtl = String::new();
    bundle
        .by_name("scene.mtl")
        .unwrap()
        .read_to_string(&mut mtl)
        .unwrap();
    assert!(mtl.contains("Ke 0.0000000 4.2500000 0.0000000"), "{mtl}");
}

fn fixture(device: RenderDevice, power: u16, color: Paint) -> [u8; 4] {
    let mut p = Project::blank();
    p.sun.hour = 0.;
    p.add_item(0, "lamp", pt(0., 0.)).unwrap();
    let lamp = &mut p.levels[0].items[0];
    lamp.lamp = Some(LampSettings { power, color });
    lamp.surface.color = [12; 3];
    let x = vec3(0., lamp.height as f32 * 0.00085, 0.);
    let shot = Shot {
        cutaway: false,
        pose: CameraPose {
            eye: x + Vec3::Z,
            target: x,
            fov: 0.9,
        },
    };
    let cfg = Settings {
        width: 128,
        height: 72,
        samples: 1,
        device,
        ..Default::default()
    };
    render_frame(&p, 0, shot, cfg, 0, &Progress::default())
        .unwrap()
        .get_pixel(64, 36)
        .0
}

#[test]
fn black_shade_can_still_glow_blue_and_dim() {
    let full = fixture(RenderDevice::Cpu, 100, [0, 0, 255]);
    let dim = fixture(RenderDevice::Cpu, 25, [0, 0, 255]);
    let off = fixture(RenderDevice::Cpu, 0, [0, 0, 255]);
    assert!(
        full[2] > dim[2] && dim[2] > off[2] + 65,
        "{full:?} {dim:?} {off:?}"
    );
    assert!(full[0] < 40 && full[1] < 40, "{full:?}");
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "needs a Vulkan compute device, software is sufficient"]
fn warm_and_cool_diffusers_match_on_vulkan() {
    for color in [[255, 180, 30], [0, 30, 255]] {
        let cpu = fixture(RenderDevice::Cpu, 125, color);
        let gpu = fixture(RenderDevice::Gpu, 125, color);
        assert!(
            cpu.iter().zip(gpu).all(|(c, g)| c.abs_diff(g) < 2),
            "{cpu:?} {gpu:?}"
        );
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "needs a Vulkan compute device, software is sufficient"]
fn rail_uses_one_housing_for_each_bulb_shadow() {
    let mut p = Project::prototype();
    p.sun.hour = 0.;
    let center = p.levels[0].rooms[0].center();
    // Mix in lights from other rooms ahead of the only one visible.
    for i in 0..40 {
        p.add_item(0, "track", pt(70_000. + i as f64 * 1200., 5000.))
            .unwrap();
    }
    p.add_item(0, "track", center).unwrap();
    let item = p.levels[0].items.last_mut().unwrap();
    item.elevation = 1850.;
    item.bulbs = vec![
        Bulb {
            offset: [-0.31, 0., 0.4],
            diameter: Some(0.06),
            color: [255, 0, 0],
        },
        Bulb {
            offset: [0.31, 0., 0.4],
            diameter: Some(0.06),
            color: [0, 0, 255],
        },
    ];
    item.lamp = Some(LampSettings {
        power: 80,
        color: [255, 0, 0],
    });
    let target = xyz(center, 1500.);
    let shot = Shot {
        cutaway: false,
        pose: CameraPose {
            eye: target + Vec3::Z * 1.16,
            target,
            fov: 1.15,
        },
    };
    let capture = |device| {
        let cfg = Settings {
            width: 128,
            height: 72,
            samples: 1,
            device,
            ..Default::default()
        };
        render_frame(&p, 0, shot, cfg, 0, &Progress::default()).unwrap()
    };
    let a = capture(RenderDevice::Cpu);
    let b = capture(RenderDevice::Gpu);
    let error = a
        .as_raw()
        .iter()
        .zip(b.as_raw())
        .map(|(x, y)| f32::from(x.abs_diff(*y)))
        .sum::<f32>()
        / (3. * 128. * 72.);
    assert!(error < 0.7, "{error}");
    let reds = a
        .pixels()
        .filter(|c| c[0] > c[2].saturating_add(35))
        .count();
    let blues = a
        .pixels()
        .filter(|c| c[2] > c[0].saturating_add(35))
        .count();
    assert!(reds > 30 && blues > 30, "{reds} red, {blues} blue pixels");
}

#[test]
fn the_light_index_skips_distant_rooms_and_keeps_every_finite_source() {
    let sources: Vec<_> = (0..675)
        .map(|id| Light {
            id,
            radius: if id % 7 == 0 { 1.8 } else { 0.01 },
            position: vec3(
                ((id * 91) % 149) as f32,
                (id % 17) as f32 * 2.4,
                ((id * 113) % 71) as f32,
            ),
            settings: LampSettings {
                power: 90,
                color: [255; 3],
            },
        })
        .collect();
    let tree = LightTree::new(&sources);
    assert_eq!(tree.near(Vec3::splat(-200.)).count(), 0);
    for light in &sources {
        let p = light.position + Vec3::X * (light.radius + 4.999);
        let candidates: Vec<_> = tree.near(p).map(|l| l.id).collect();
        assert!(candidates.len() < 100);
        for source in &sources {
            if source.position.distance(p) < 5. + source.radius {
                assert!(candidates.contains(&source.id), "{source:?} at {p:?}");
            }
        }
    }
}
