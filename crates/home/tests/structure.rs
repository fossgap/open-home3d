use glam::Vec3;
use home_model::{scene::*, *};
#[test]
fn three_floors_link_with_clear_landings_and_a_walkable_balcony() {
    let p = Project::townhouse();
    p.validate().unwrap();
    let flights = p.stairways();
    assert_eq!(flights.len(), 2);
    assert_eq!(p.levels[2].rooms.len(), 3);
    for (n, floor) in p.levels.iter().enumerate() {
        for shot in &floor.shots {
            assert!(
                can_walk(floor, on_plan(shot.pose.eye), 160.),
                "camera on level {n} {:?}",
                shot.pose.eye
            );
        }
        let warnings: Vec<_> = floor
            .items
            .iter()
            .flat_map(|i| {
                clearance(floor, n, i, &flights)
                    .into_iter()
                    .map(move |w| (i.name.clone(), w))
            })
            .collect();
        assert!(warnings.is_empty(), "level {n} {warnings:?}");
    }
    let (a, yaw) = Stairway::entrance(&p.levels[0], 0, &flights);
    assert!(yaw.abs() < 0.001 && a.y > 5500.);
    let (n, b, h) = p.walk_levels(&flights, 0, a, pt(0., 2850. - a.y));
    assert!((h - 1400.).abs() < 1e-5);
    let (n, c, h) = p.walk_levels(&flights, n, b, pt(3000., 0.));
    assert_eq!((n, h), (1, 2800.));
    assert!(c.x > 7100.);
    let l = &p.levels[1];
    let outside = walk(l, pt(6350., 6470.), pt(0., 2850.));
    assert!(outside.y > 8150. && outside.y < 8380., "{outside:?}");
    let side = walk(l, outside, pt(3000., 0.));
    assert!(side.x < 8280.);
    let (n, x, _) = p.walk_levels(&flights, 1, pt(2450., 5800.), pt(0., -3150.));
    let (n, x, h) = p.walk_levels(&flights, n, x, pt(-900., 0.));
    assert!((h - 4200.).abs() < 1e-5);
    let (n, _, h) = p.walk_levels(&flights, n, x, pt(0., 3150.));
    assert_eq!((n, h), (2, 5600.));
    let scene = Scene::all_levels(&p);
    assert!(scene.warnings.is_empty());
    assert!(
        scene
            .parts
            .iter()
            .flat_map(|m| &m.vertices)
            .all(|v| v.position.is_finite() && v.normal.is_finite())
    );
}
#[test]
fn roofs_are_closed_at_the_ridge_and_fit_their_eaves_with_every_profile() {
    use RoofShape::*;
    let p = Project::blank();
    let mut i = make("roof", 1, Point::ZERO).unwrap();
    i.elevation = 0.;
    let mut shapes = vec![];
    for shape in [Gable, Hip, Shed, Gambrel, Mansard, Flat] {
        i.construction = Some(Box::new(Construction::Roof(RoofOptions {
            shape,
            ridge: 0.36,
            ..Default::default()
        })));
        assert!(i.valid());
        let part = furniture_mesh(&i, &p).0;
        let (lo, hi) = part.bounds();
        assert!(
            (hi - Vec3::new(2.5, 1.6, 2.1)).length() < 1e-5,
            "{shape:?} {hi:?}"
        );
        assert!(
            (lo - Vec3::new(-2.5, 0., -2.1)).length() < 1e-5,
            "{shape:?} {lo:?}"
        );
        assert_eq!(part.role, Role::Ceiling);
        for x in -9..=9 {
            for z in -8..=8 {
                let ray = Vec3::new(x as f32 * 0.25, 3., z as f32 * 0.25);
                assert!(part.intersect(ray, -Vec3::Y).is_some(), "{shape:?} {ray:?}");
            }
        }
        assert!(!shapes.contains(&part.vertices));
        shapes.push(part.vertices);
    }
}
#[test]
fn parameters_survive_presets_and_reject_wrong_shapes_and_run_bounds() {
    let mut p = Project::townhouse();
    let stair = p.levels[0].items[0].clone();
    let key = p.remember(&stair).unwrap();
    let stored = p.custom.iter().find(|i| i.library_key() == key).unwrap();
    assert_eq!(stored.construction, stair.construction);
    let data = serde_json::to_string(&p).unwrap();
    let q: Project = serde_json::from_str(&data).unwrap();
    assert_eq!(q.stairways().len(), 2);
    q.validate().unwrap();
    let mut invalid = stair.clone();
    invalid.construction = Some(Box::new(Construction::Roof(RoofOptions::default())));
    assert!(!invalid.valid());
    invalid.construction = Some(Box::new(Construction::Stairs(StairOptions {
        risers: 200,
        ..Default::default()
    })));
    assert!(!invalid.valid());
    assert_ne!(
        furniture_mesh(&stair, &p).0.vertices,
        furniture_mesh(&make("stairs", 1, stair.pos).unwrap(), &p)
            .0
            .vertices
    );
}
