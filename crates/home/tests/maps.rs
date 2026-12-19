//! The same registered finish travels through the project archive, furniture
//! library, exports and each offline rendering backend.
use glam::{Vec3, vec3};
use home_model::{exchange::*, render::*, scene::*, *};
use image::{Rgba, RgbaImage};
use std::io::Cursor;

fn panel() -> Project {
    let mut p = Project::blank();
    p.sun.hour = 0.;
    let mut add = |w, h, colour: &dyn Fn(u32, u32) -> [u8; 3]| {
        let img = RgbaImage::from_fn(w, h, |x, y| {
            let [r, g, b] = colour(x, y);
            Rgba([r, g, b, 255])
        });
        p.asset(
            png(&img).unwrap(),
            format!("map-{w}.png"),
            "image/png",
            "Test",
            "Owned",
        )
        .unwrap()
    };
    let mut s = Surface::new([255; 3], Finish::Matte);
    s.texture = Some(add(13, 17, &|_, _| [20; 3]));
    s.set_map(
        MapChannel::Normal,
        Some(add(7, 3, &|x, _| {
            if x > 3 {
                [164, 108, 248]
            } else {
                [90, 128, 250]
            }
        })),
    );
    s.set_map(
        MapChannel::Orm,
        Some(add(23, 5, &|x, _| {
            if x > 11 {
                [130, 120, 125]
            } else {
                [255, 245, 0]
            }
        })),
    );
    s.set_map(
        MapChannel::Emissive,
        Some(add(32, 16, &|x, _| {
            if x > 15 { [255, 0, 0] } else { [0, 0, 255] }
        })),
    );
    s.optics = Some(Optics::new(1., 1.));
    s.repeat = Some([1600., 900.]);
    p.add_item(0, "block", Point::ZERO).unwrap();
    let item = &mut p.levels[0].items[0];
    item.surface = s;
    item.width = 1600.;
    item.height = 900.;
    item.depth = 60.;
    p.validate().unwrap();
    p
}

fn display(p: &Project, device: RenderDevice) -> RgbaImage {
    let target = vec3(0., 0.45, 0.);
    let shot = Shot {
        cutaway: false,
        pose: CameraPose {
            eye: target + Vec3::Z,
            target,
            fov: 0.83,
        },
    };
    render_frame(
        p,
        0,
        shot,
        Settings {
            width: 128,
            height: 72,
            samples: 4,
            device,
            ..Default::default()
        },
        0,
        &Progress::default(),
    )
    .unwrap()
}

#[test]
fn registered_maps_travel_with_every_copy_and_validate_before_display() {
    let mut p = panel();
    let item = p.levels[0].items[0].clone();
    assert_eq!(item.asset_keys().count(), 4);
    let clip = Clipboard::copy(&p, 0, &[item.id]).unwrap();
    let mut q = Project::blank();
    clip.paste(&mut q, 0, pt(700., 1200.)).unwrap();
    assert_eq!(q.assets.len(), 4);
    assert_eq!(q.remove_unused_assets(), 0);
    q.validate().unwrap();
    let k = p.remember(&item).unwrap();
    let catalog = p.catalogue().unwrap();
    let mut r = storage::decode(Cursor::new(storage::bytes(&catalog).unwrap())).unwrap();
    assert_eq!(r.assets.len(), 4);
    r.add_item(0, &k, Point::ZERO).unwrap();
    assert_eq!(r.levels[0].items[0].surface, item.surface);
    r.custom.clear();
    r.levels[0].items.clear();
    r.swatches.push(Swatch {
        name: "Lightbox".into(),
        category: "Screen".into(),
        surface: item.surface.clone(),
    });
    assert_eq!(r.catalogue().unwrap().assets.len(), 4);
    assert_eq!(r.remove_unused_assets(), 0);
    r.assets.remove(item.surface.map(MapChannel::Orm).unwrap());
    assert!(r.validate().is_err());
    r.swatches.clear();
    assert_eq!(r.remove_unused_assets(), 3);
}

#[test]
fn all_channels_export_separately_and_the_emissive_map_is_visible() {
    let p = panel();
    let scene = Scene::all_levels(&p);
    let doc: serde_json::Value = serde_json::from_slice(&gltf(&p, &scene, false).unwrap()).unwrap();
    let m = &doc["materials"][0];
    let props = &m["pbrMetallicRoughness"];
    let mut ids = [
        &props["baseColorTexture"],
        &props["metallicRoughnessTexture"],
        &m["normalTexture"],
        &m["emissiveTexture"],
    ]
    .map(|m| m["index"].as_u64().unwrap());
    assert_eq!(m["occlusionTexture"]["index"], ids[1]);
    ids.sort();
    assert_eq!(ids, [0, 1, 2, 3]);
    assert!(doc["meshes"][0]["primitives"][0]["attributes"]["TANGENT"].is_number());
    let image = display(&p, RenderDevice::Cpu);
    let mut pixels = [image.get_pixel(32, 36).0, image.get_pixel(96, 36).0];
    pixels.sort_by_key(|v| v[0]);
    assert!(
        pixels[0][2] > 145 && pixels[0][0] < 65 && pixels[1][0] > 145 && pixels[1][2] < 65,
        "{pixels:?}"
    );
    let mut only = p.clone();
    only.levels[0].items[0].surface.texture = None;
    only.validate().unwrap();
    let light = display(&only, RenderDevice::Cpu);
    assert_ne!(light, image);
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "uses the system Vulkan compute adapter, including software Vulkan"]
fn independent_texture_sizes_match_on_cpu_and_vulkan() {
    let mut p = panel();
    for has_colour in [true, false] {
        if !has_colour {
            p.levels[0].items[0].surface.texture = None
        }
        let a = display(&p, RenderDevice::Cpu);
        let b = display(&p, RenderDevice::Gpu);
        let diff = a
            .as_raw()
            .iter()
            .zip(b.as_raw())
            .map(|(&x, &y)| x.abs_diff(y) as f32)
            .sum::<f32>()
            / a.as_raw().len() as f32;
        assert!(diff < 1., "{has_colour} difference {diff}");
    }
}

fn recover(data: &[u8], name: &str) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, data).unwrap();
    let mut p = Project::blank();
    let kind = import_mesh(&mut p, &path, [1600., 60., 900.]).unwrap();
    p.add_item(0, &kind, Point::ZERO).unwrap();
    p.sun.hour = 0.;
    let packed = storage::bytes(&p).unwrap();
    drop(dir);
    storage::decode(Cursor::new(packed)).unwrap()
}

#[test]
fn gltf_round_trip_keeps_native_layer_sizes_and_pixels_without_source_files() {
    let p = panel();
    let source = Scene::all_levels(&p);
    let original = &p.levels[0].items[0].surface;
    for binary in [false, true] {
        let bytes = gltf(&p, &source, binary).unwrap();
        let q = recover(&bytes, if binary { "panel.glb" } else { "panel.gltf" });
        let i = &q.levels[0].items[0];
        let saved = &i.surface;
        assert_eq!(i.model_style.as_ref().unwrap().map_tile, Some(1));
        assert_eq!(saved.texture, original.texture);
        assert_eq!(saved.maps, original.maps);
        assert_eq!(q.used_assets().len(), 5);
        let export = Scene::all_levels(&q);
        assert_eq!(export.parts[0].emission, Vec3::ONE);
        let src = display(&p, RenderDevice::Cpu);
        let out = display(&q, RenderDevice::Cpu);
        let diff = src
            .as_raw()
            .iter()
            .zip(out.as_raw())
            .map(|(&x, &y)| x.abs_diff(y) as f32)
            .sum::<f32>()
            / src.as_raw().len() as f32;
        assert!(diff < 1., "{binary} {diff}");
    }
}

#[test]
fn a_second_uv_set_reverses_the_emissive_layer_without_reversing_the_paint() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::{Value, json};
    let p = panel();
    let mut scene = Scene::all_levels(&p);
    let front = &mut scene.parts[0].vertices;
    // A front panel fills the UV square. Keep only the two front triangles.
    front.drain(..front.len() - 6);
    let reversed: Vec<u8> = front
        .iter()
        .flat_map(|v| [1. - v.uv.x, v.uv.y])
        .flat_map(f32::to_le_bytes)
        .collect();
    let mut doc: Value = serde_json::from_slice(&gltf(&p, &scene, false).unwrap()).unwrap();
    let views = doc["bufferViews"].as_array().unwrap().len();
    let attrs = doc["accessors"].as_array().unwrap().len();
    doc["buffers"].as_array_mut().unwrap().push(json!({
        "uri":format!("data:application/octet-stream;base64,{}",STANDARD.encode(&reversed)),
        "byteLength":reversed.len()
    }));
    doc["bufferViews"]
        .as_array_mut()
        .unwrap()
        .push(json!({"buffer":1,"byteLength":reversed.len()}));
    doc["accessors"]
        .as_array_mut()
        .unwrap()
        .push(json!({"bufferView":views,"componentType":5126,"type":"VEC2","count":6}));
    doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_1"] = json!(attrs);
    doc["materials"][0]["emissiveTexture"]["texCoord"] = json!(1);
    doc["materials"][0]["occlusionTexture"]["strength"] = json!(0.5);
    doc["materials"][0]["normalTexture"]["scale"] = json!(0.);
    let q = recover(&serde_json::to_vec(&doc).unwrap(), "two-uv.gltf");
    let i = &q.levels[0].items[0];
    assert!(i.model_style.as_ref().unwrap().map_tile.unwrap() > 1);
    let mesh = Scene::all_levels(&q);
    let points = &mesh.parts[0].vertices;
    let uv = points.iter().map(|v| v.uv).reduce(glam::Vec2::min).unwrap();
    let span = points.iter().map(|v| v.uv).reduce(glam::Vec2::max).unwrap() - uv;
    let at = |layer, x| {
        let img = map_image(&q, &i.surface, layer).unwrap();
        let pt = uv + span * glam::vec2(x, 0.5);
        img.get_pixel(
            (pt.x * img.width() as f32) as u32,
            (pt.y * img.height() as f32) as u32,
        )
        .0
    };
    assert_eq!(at(MapChannel::Emissive, 0.25), [255, 0, 0, 255]);
    assert_eq!(at(MapChannel::Emissive, 0.75), [0, 0, 255, 255]);
    assert_eq!(at(MapChannel::Orm, 0.25), [255, 245, 0, 255]);
    assert_eq!(at(MapChannel::Orm, 0.75), [193, 120, 125, 255]);
    assert_eq!(at(MapChannel::Normal, 0.25), [128, 128, 255, 255]);
}

fn solid(p: &mut Project, rgb: [u8; 3]) -> String {
    let [r, g, b] = rgb;
    let img = RgbaImage::from_pixel(19, 11, Rgba([r, g, b, 255]));
    p.asset(
        png(&img).unwrap(),
        "layer.png".into(),
        "image/png",
        "Test",
        "Owned",
    )
    .unwrap()
}
#[test]
fn separate_maps_stay_aligned_across_materials_sharing_a_colour_texture() {
    let mut p = panel();
    let panel = p.levels[0].items[0].clone();
    p.add_item(0, "block", pt(2000., 0.)).unwrap();
    let samples = [
        [[48, 128, 227], [210, 54, 10], [249, 10, 5]],
        [[195, 128, 236], [91, 82, 112], [17, 28, 234]],
    ];
    let channels = [MapChannel::Normal, MapChannel::Orm, MapChannel::Emissive];
    for (n, values) in samples.iter().enumerate() {
        let mut s = panel.surface.clone();
        for (c, &value) in channels.into_iter().zip(values) {
            s.set_map(c, Some(solid(&mut p, value)));
        }
        let item = &mut p.levels[0].items[n];
        item.surface = s;
        item.width = 1600.;
        item.height = 900.;
        item.depth = 60.;
    }
    let bytes = gltf(&p, &Scene::all_levels(&p), true).unwrap();
    let q = recover(&bytes, "paired.glb");
    let i = &q.levels[0].items[0];
    assert!(i.model_style.as_ref().unwrap().map_tile.unwrap() > 1);
    let mesh = Scene::all_levels(&q);
    let mut seen = [0usize; 2];
    let images = channels.map(|c| map_image(&q, &i.surface, c).unwrap());
    for part in &mesh.parts {
        for tri in part.vertices.chunks_exact(3) {
            let centre = (tri[0].position + tri[1].position + tri[2].position) / 3.;
            let n = usize::from(centre.x > 0.);
            let uv = (tri[0].uv + tri[1].uv + tri[2].uv) / 3.;
            for (image, expect) in images.iter().zip(samples[n]) {
                let point =
                    (uv * glam::vec2(image.width() as f32, image.height() as f32)).as_uvec2();
                assert_eq!(
                    &image.get_pixel(point.x, point.y).0[..3],
                    &expect,
                    "{n} at {uv:?}"
                );
            }
            seen[n] += 1;
        }
    }
    assert!(seen.iter().all(|count| *count >= 12), "{seen:?}");
}

#[test]
fn replacing_a_detail_map_works_on_plain_imported_furniture() {
    let mut p = panel();
    p.levels[0].items[0].surface.maps = None;
    let exported = gltf(&p, &Scene::all_levels(&p), true).unwrap();
    let mut q = recover(&exported, "basic.glb");
    let key = solid(&mut q, [20, 220, 10]);
    q.levels[0].items[0]
        .surface
        .set_map(MapChannel::Emissive, Some(key));
    let image = display(&q, RenderDevice::Cpu);
    let [r, g, b, _] = image.get_pixel(48, 36).0;
    assert!(g > 130 && r < 60 && b < 60, "{r},{g},{b}");
}

#[test]
fn individual_baseboards_preserve_maps_through_a_file_round_trip() {
    let mut p = panel();
    let surface = p.levels[0].items.remove(0).surface;
    p = p
        .preview(0, &[Command::wall(pt(0., 0.), pt(4000., 0.))])
        .unwrap();
    let wall = p.levels[0].walls[0].id;
    let right = p.levels[0]
        .surface_part(wall, SurfacePart::RightTrim)
        .unwrap()
        .clone();
    p.levels[0]
        .set_surface_part(wall, SurfacePart::LeftTrim, surface.clone())
        .unwrap();
    assert_eq!(p.remove_unused_assets(), 0);
    let q = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    assert_eq!(
        q.levels[0].surface_part(wall, SurfacePart::LeftTrim),
        Some(&surface)
    );
    assert_eq!(
        q.levels[0].surface_part(wall, SurfacePart::RightTrim),
        Some(&right)
    );
    assert_ne!(
        q.levels[0].surface_part(wall, SurfacePart::Left),
        Some(&surface)
    );
}

#[test]
fn an_authored_zero_factor_remains_dark_with_a_bright_emission_image() {
    let p = panel();
    let mut doc: serde_json::Value =
        serde_json::from_slice(&gltf(&p, &Scene::all_levels(&p), false).unwrap()).unwrap();
    doc["materials"][0]["emissiveFactor"] = serde_json::json!([0., 0., 0.]);
    let q = recover(&serde_json::to_vec(&doc).unwrap(), "unlit.gltf");
    let mesh = Scene::all_levels(&q);
    assert!(!mesh.parts.is_empty());
    assert!(mesh.parts.iter().all(|p| p.emission == Vec3::ZERO));
    let image = display(&q, RenderDevice::Cpu);
    assert!(image.get_pixel(32, 36).0[..3].iter().all(|v| *v < 80));
}
