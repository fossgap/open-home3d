use glam::Vec3;
use home_model::{scene::*, *};
use std::f64::consts::PI;

fn home(side: StairLayout, angle: f64, railing: Railing, open: bool) -> Project {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(5500., 6000.)).unwrap();
    p.add_level("Landing", 2800., Some(0)).unwrap();
    p.add_item(0, "stairs", pt(2400., 3000.)).unwrap();
    let item = &mut p.levels[0].items[0];
    item.width = 2200.;
    item.depth = 2600.;
    item.angle = angle;
    item.construction = Some(Box::new(Construction::Stairs(StairOptions {
        layout: side,
        risers: 17,
        flight_width: 880.,
        open_risers: open,
        railing,
    })));
    p.validate().unwrap();
    p
}

fn world(i: &Item, local: Point) -> Point {
    i.pos + rotate(local, i.angle.to_radians())
}
fn at(i: &Item, t: f64, r: f64) -> Point {
    let phase = 1.5 * PI * t;
    let sign = if i.stair_options().layout == StairLayout::SpiralRight {
        1.
    } else {
        -1.
    };
    world(i, pt(-sign * 1100. * phase.cos(), -1300. * phase.sin()) * r)
}

#[test]
fn round_trip_on_mirrored_and_rotated_helices() {
    for layout in [StairLayout::SpiralRight, StairLayout::SpiralLeft] {
        for angle in [0., 33., -111.] {
            let p = home(layout, angle, Railing::Horizontal, false);
            let i = &p.levels[0].items[0];
            let links = p.stairways();
            assert_eq!(links.len(), 1);
            let access = p.stair_access();
            assert!(access[0].blocked.is_none(), "{access:?}");
            let s = &links[0];
            let sign = if layout == StairLayout::SpiralRight {
                1.
            } else {
                -1.
            };
            let bottom = world(i, pt(-sign * 660., 480.));
            let top = world(i, pt(-sign * 480., 780.));
            let cuts = ThroughCuts::default();
            let mut last = bottom;
            let mut level = 0;
            let stations: Vec<_> = (0..=135)
                .map(|k| {
                    let t = k as f64 / 135.;
                    (at(i, t, 0.6), t * 2800.)
                })
                .chain([(top, 2800.)])
                .collect();
            for &(goal, height) in stations
                .iter()
                .chain(stations.iter().rev().skip(1))
                .chain([&(bottom, 0.)])
            {
                let (n, pos, h) = p.walk_levels_in(&links, level, last, goal - last, &cuts);
                assert!(
                    pos.distance(goal) < 0.001,
                    "{angle} {layout:?} {level} {last} -> {goal} stopped at {pos}"
                );
                assert!(
                    (h - height).abs() < 0.001,
                    "{angle} {layout:?} {height} {h}"
                );
                assert_eq!(n, usize::from(height >= 1400.));
                last = pos;
                level = n;
            }
            assert_eq!(s.treads().count(), 16);
            assert!(s.arrow(1).len() > 15);
            assert!(s.arrow(0)[0][0].distance(s.arrow(1)[31][1]) < 1e-6);
            for k in 1..96 {
                let t = k as f64 / 96.;
                let middle = at(i, t, 0.6);
                assert!((s.height(&p, middle) - 2800. * t).abs() < 0.001);
                assert!(i.contains(middle));
                assert!(!s.contains(at(i, t, 0.19)));
                assert!(!s.contains(at(i, t, 1.01)));
            }
        }
    }
}

#[test]
fn inner_and_outer_rails_block_sideways_entry_and_exit() {
    let p = home(StairLayout::SpiralRight, 0., Railing::Spindles, true);
    let links = p.stairways();
    let i = &p.levels[0].items[0];
    let start = at(i, 1. / 3., 0.6);
    let (_, outer, _) = p.walk_levels(&links, 0, start, pt(0., -1800.));
    let (_, inner, _) = p.walk_levels(&links, 0, start, pt(0., 1800.));
    // The conservative rail margin uses the smaller radius, including
    // on the long axis. The walker stops at most one 45 mm step shy.
    let margin = 150. * 1300. / 1100.;
    let rim = 1300. - margin;
    assert!((rim - 45.0..=rim).contains(&(i.pos.y - outer.y)));
    let well = 260. + margin;
    assert!((well..well + 45.).contains(&(i.pos.y - inner.y)));
    let outside = world(i, pt(0., -1600.));
    let (_, blocked, _) = p.walk_levels(&links, 0, outside, pt(0., 900.));
    assert!(!links[0].contains(blocked));
    let wrong = world(i, pt(-660., 350.));
    let (_, blocked, _) = p.walk_levels(&links, 1, wrong, pt(0., -600.));
    assert!(!links[0].contains(blocked));
    let piece = make("stool", 91000, wrong).unwrap();
    assert!(!piece.overlaps_item(i));
    assert_eq!(
        links[0].obstruction(0, &piece),
        Some("Blocks the stair landing")
    );
    assert!(!i.contains(i.pos));
}

#[test]
fn tread_heights_match_the_swept_opening_and_the_well_stays_solid() {
    for side in [StairLayout::SpiralRight, StairLayout::SpiralLeft] {
        for open in [true, false] {
            let p = home(side, 23., Railing::None, open);
            let links = p.stairways();
            let s = &links[0];
            let i = &p.levels[0].items[0];
            let expected = 0.75 * PI * 1.1 * 1.3 * (1. - 0.2 * 0.2);
            assert!((s.opening_area() / expected - 1.).abs() < 0.002);
            let scene = Scene::all_levels(&p);
            let stair = scene.parts.iter().find(|t| t.id == i.id).unwrap();
            let upper = scene
                .parts
                .iter()
                .find(|t| t.id == s.top_room && t.role == Role::Solid)
                .unwrap();
            let lower = scene
                .parts
                .iter()
                .find(|t| t.id == s.bottom_room && t.role == Role::Ceiling)
                .unwrap();
            assert!(upper.intersect(xyz(i.pos, 4500.), -Vec3::Y).is_some());
            for k in 0..17 {
                let pos = xyz(at(i, (k as f64 + 0.5) / 17., 0.6), 4500.);
                let h = 4.5 - stair.intersect(pos, -Vec3::Y).unwrap();
                assert!((h - (k + 1) as f32 * 2.8 / 17.).abs() < 0.0001, "{k} {h}");
                assert!(upper.intersect(pos, -Vec3::Y).is_none());
                assert!(lower.intersect(pos, -Vec3::Y).is_none());
            }
        }
    }
}
