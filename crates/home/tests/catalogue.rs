use home_model::{scene::*, *};
use std::collections::HashSet;

#[test]
fn catalogue_items_have_real_geometry_and_retain_dimensions_at_a_distance() {
    let p = Project::blank();
    let mut keys = HashSet::new();
    let mut names = HashSet::new();
    let mut geometry = HashSet::new();
    let mut dims = vec![];
    for (n, product) in CATALOG.iter().enumerate() {
        let mut i = make(product.key, 1, Point::ZERO).unwrap();
        assert!(
            i.valid() && keys.insert(product.key) && names.insert(product.name),
            "{}",
            product.key
        );
        i.width *= 1.24;
        i.depth *= 0.86;
        i.height *= 1.14;
        let (m, warning) = furniture_mesh(&i, &p);
        assert!(warning.is_none());
        let d = distant_furniture(&i, &p).unwrap();
        let size = glam::vec3(i.width as f32, i.height as f32, i.depth as f32) * 0.001;
        let floor = glam::Vec3::Y * i.elevation as f32 * 0.001;
        if n >= 42 {
            let shape: Vec<_> = m
                .vertices
                .iter()
                .map(|v| ((v.position - floor) / size * 1000.).round().as_ivec3())
                .collect();
            assert!(
                geometry.insert(shape),
                "Duplicate shape for {}",
                product.name
            );
            for mesh in [&m, &d] {
                let (lo, hi) = mesh.bounds();
                if (hi - lo - size).abs().max_element() > 0.0001
                    || (lo.y - floor.y).abs() > 0.0001
                    || mesh.triangle_count() <= 12
                {
                    dims.push((product.name, hi - lo, size, mesh.triangle_count()));
                }
                assert!(
                    mesh.vertices.iter().all(|v| v.normal.is_normalized()
                        && v.uv.is_finite()
                        && v.position.is_finite()),
                    "{}",
                    i.name
                );
            }
        }
        assert!(m.triangle_count() < 25000, "{}", i.name);
    }
    assert!(dims.is_empty(), "{dims:?}");
}
#[test]
fn catalogue_lights_follow_item_rotation_and_switch_off() {
    let mut p = Project::blank();
    for product in CATALOG.iter().filter(|e| e.category == "Lighting") {
        let id = p.add_item(0, product.key, pt(1270., 3230.)).unwrap();
        let lamp = p.levels[0].items.last_mut().unwrap();
        lamp.angle = 90.;
        assert!(lamp.lighting().is_some(), "{}", product.key);
        assert_eq!(lamp.id, id);
    }
    let scene = Scene::build(&p, 0);
    assert_eq!(scene.lights.len(), p.levels[0].items.len());
    for i in &mut p.levels[0].items {
        let at = scene.lights.iter().find(|l| l.id == i.id).unwrap().position;
        assert!(
            at.y * 1000. > i.elevation as f32 && at.y * 1000. < (i.elevation + i.height) as f32
        );
        if i.kind == "arc-lamp" {
            assert!(at.x < 1., "{at:?}");
        }
        i.lamp = Some(LampSettings {
            power: 0,
            ..Default::default()
        });
    }
    assert!(Scene::build(&p, 0).lights.is_empty());
}

#[test]
fn gallery_thumbnails_cover_the_collection() {
    let p = Project::blank();
    let path = std::env::var_os("OH3D_GALLERY");
    let (w, h) = if path.is_some() { (148, 112) } else { (55, 40) };
    let mut page = path.as_ref().map(|_| {
        image::RgbaImage::from_pixel(
            w * 10,
            h * CATALOG.len().div_ceil(10) as u32,
            image::Rgba([244, 244, 241, 255]),
        )
    });
    for (j, product) in CATALOG.iter().enumerate() {
        let item = make(product.key, 1, Point::ZERO).unwrap();
        let mesh = furniture_mesh(&item, &p).0;
        let img = render::thumbnail(&mesh, w, h, false);
        assert!(img.pixels().any(|px| px.0[3] != 0), "{}", item.name);
        if let Some(page) = &mut page {
            image::imageops::overlay(
                page,
                &img,
                j as i64 % 10 * w as i64,
                j as i64 / 10 * h as i64,
            );
        }
    }
    if let Some(page) = page {
        page.save(path.unwrap()).unwrap();
    }
}
