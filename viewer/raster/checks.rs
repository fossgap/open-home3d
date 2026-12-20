use super::*;
fn view() -> Camera {
    Camera {
        eye: [0.; 3],
        right: [1., 0., 0.],
        up: [0., 1., 0.],
        forward: [0., 0., -1.],
        angle: 1.,
        inside: true,
        moving: false,
    }
}
fn vertex(p: V) -> Vertex {
    Vertex {
        p,
        normal: [0., 0., 1.],
        color: [180, 160, 130, 255],
        uv: [p[0], p[1]],
    }
}
#[test]
fn clips_crossing_triangle_and_preserves_perspective_interpolation() {
    let camera = view();
    let v = [
        vertex([-1., -0.7, -2.]),
        vertex([1., -0.4, -1.]),
        vertex([0., 0.4, 0.2]),
    ];
    let mut buffer = Buffer::default();
    buffer.reset(100, 100);
    buffer.draw(camera, &v, 0, false);
    let mut coverage = 0;
    for (i, p) in buffer.hit.iter().enumerate() {
        if p.z == 0. {
            continue;
        }
        let at = add(
            add(scaled(v[0].p, 1. - p.u - p.v), scaled(v[1].p, p.u)),
            scaled(v[2].p, p.v),
        );
        assert!((at[2] + 1. / p.z).abs() < 2e-5);
        assert!((at[0] * p.z - ((i % 100) as f32 - 49.5) / 50.).abs() < 2e-5);
        assert!((at[1] * p.z - (49.5 - (i / 100) as f32) / 50.).abs() < 2e-5);
        coverage += 1;
    }
    assert!(coverage > 2000);
    buffer.reset(100, 100);
    buffer.draw(
        camera,
        &[
            vertex([0., 1., 0.]),
            vertex([1., 0., 0.]),
            vertex([-1., 0., 1.]),
        ],
        0,
        false,
    );
    assert!(buffer.hit.iter().all(|h| h.z == 0.));
}
#[test]
fn glass_composites_in_front_only_and_lamps_light_the_visible_face() {
    let mut scene = Scene {
        camera: view(),
        sun: [0., -1., 0.],
        span: 4.,
        materials: vec![Material::default()],
        ..Scene::default()
    };
    for (n, z) in [-2., -3., -1.].into_iter().enumerate() {
        scene.vertices.extend([
            vertex([-1., -1., z]),
            vertex([1., -1., z]),
            vertex([0., 1., z]),
        ]);
        scene.parts.push(Part {
            start: n * 3,
            end: n * 3 + 3,
            material: 0,
            glass: n != 0,
        });
    }
    scene.prepare();
    let mut render = |parts: &[u32], light: bool| {
        scene.visible = parts.to_vec();
        if light {
            // The first block should be skipped. Its bright blue child
            // would overwhelm the red bulb if bounds or end were misread.
            scene.lights = vec![
                [5., 5., 5., -2., 9., 9., 9., 0.],
                [0., 0., -1., 0., 0., 0., 8., 0.],
                [0., 0., -1., 0., 1., 0.1, 0.01, 0.],
            ];
        }
        scene.render(96, 96);
        scene.screen.color[48 * 96 + 48].to_le_bytes()
    };
    let bare = render(&[0], false);
    assert_eq!(render(&[0, 1], false), bare);
    assert!(render(&[0, 2], false)[1] > bare[1]);
    let lit = render(&[0], true);
    assert!(lit[0] > bare[0] + 60 && lit[2] < lit[0]);
}
#[test]
fn sunlight_depth_map_tests_the_surface_facing_the_sun() {
    let mut map = Shadow::default();
    map.begin([0.; 3], [0., 1., 0.], 4.);
    map.cast(&[
        vertex([-1., 1., -1.]),
        vertex([1., 1., -1.]),
        vertex([0., 1., 1.]),
    ]);
    assert_eq!(map.visibility([0., 0., 0.]), 0.);
    assert_eq!(map.visibility([0., 1., 0.]), 1.);
    assert_eq!(map.visibility([1., 0., 1.]), 1.);
}
