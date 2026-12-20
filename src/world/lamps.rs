//! The forward renderer has a fixed light buffer on some devices. If a
//! floor exceeds it, combine nearby bulbs and conserve their linear output.
//! This only affects the interactive PBR view. The ray tracer, fast walk
//! pass and browser traverse the full light tree.
use super::*;
use bevy::light::cluster::GlobalClusterSettings;
use std::collections::BTreeMap;

pub(super) fn spawn(
    commands: &mut Commands,
    settings: &GlobalClusterSettings,
    sources: &[scene::Light],
) {
    // Limit pathological imports to a bounded number of scene entities.
    // The four reserved GL shadow slots also use light buffer entries.
    let budget = if settings.supports_storage_buffers {
        4096
    } else {
        settings
            .max_uniform_buffer_clusterable_objects
            .saturating_sub(4)
            .max(1)
    };
    for (point, at) in clusters(sources, budget) {
        commands.spawn((Lamp, point, Transform::from_translation(at)));
    }
}

fn extent(sources: &[scene::Light]) -> (f32, usize, f32) {
    let (lo, hi) = sources.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), l| (lo.min(l.position), hi.max(l.position)),
    );
    let span = hi - lo;
    let axis = span.max_position();
    (span[axis], axis, (hi[axis] + lo[axis]) * 0.5)
}

fn clusters(sources: &[scene::Light], budget: usize) -> Vec<(PointLight, Vec3)> {
    if sources.len() <= budget {
        return sources.chunks(1).map(combine).collect();
    }
    let mut lamps = sources.to_vec();
    let mut blocks = BTreeMap::new();
    let add = |blocks: &mut BTreeMap<_, _>, lamps: &[scene::Light], start: usize, end: usize| {
        let (size, axis, mid) = extent(&lamps[start..end]);
        blocks.insert((size.to_bits(), start), (end, axis, mid));
    };
    add(&mut blocks, &lamps, 0, lamps.len());
    // Bisect the widest block first. A cluster of spotlights on a rail
    // stays separate from a lone lamp in a neighbouring room.
    while blocks.len() < budget {
        let (&(size, start), &(end, axis, mid)) = blocks.last_key_value().unwrap();
        if f32::from_bits(size) < 0.001 {
            break;
        }
        blocks.pop_last();
        let group = &mut lamps[start..end];
        group.sort_by(|a, b| a.position[axis].total_cmp(&b.position[axis]));
        let index = group
            .partition_point(|l| l.position[axis] < mid)
            .clamp(1, group.len() - 1);
        add(&mut blocks, &lamps, start, start + index);
        add(&mut blocks, &lamps, start + index, end);
    }
    blocks
        .into_iter()
        .map(|((_, first), (end, _, _))| combine(&lamps[first..end]))
        .collect()
}

fn combine(lights: &[scene::Light]) -> (PointLight, Vec3) {
    let mut colour = Vec3::ZERO;
    let mut at = Vec3::ZERO;
    let mut power = 0.;
    let mut radius = 0.005_f32;
    for lamp in lights {
        let [r, g, b] = lamp.settings.color;
        let linear = Color::srgb_u8(r, g, b).to_linear();
        let weight = lamp.settings.power as f32;
        colour += Vec3::new(linear.red, linear.green, linear.blue) * weight;
        at += lamp.position * weight;
        power += weight;
        radius = radius.max(lamp.radius);
    }
    let [r, g, b] = (colour / power.max(1.)).to_array();
    let at = at / power.max(1.);
    for lamp in lights {
        radius = radius.max(lamp.position.distance(at) + lamp.radius);
    }
    (
        PointLight {
            // GL omits the unused cube-shadow lookup. Contact shadows are
            // drawn separately, independent of the scene's point-light count.
            shadows_enabled: false,
            intensity: 500. * power,
            color: Color::linear_rgb(r, g, b),
            range: 4.,
            radius: radius.min(2.),
            ..default()
        },
        at,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_buffers_keep_the_last_room_and_all_three_channels() {
        let mut sources = Vec::new();
        for i in 0..1281 {
            let last = i == 1280;
            let position = if last {
                Vec3::Z
            } else {
                Vec3::X * (10. + i as f32 / 100.)
            };
            sources.push(scene::Light {
                id: i,
                radius: 0.025,
                settings: home_model::LampSettings {
                    color: if last {
                        [0, 255, 0]
                    } else if i % 2 == 0 {
                        [255, 0, 0]
                    } else {
                        [0, 0, 255]
                    },
                    power: 80,
                },
                position,
            });
        }
        let points = clusters(&sources, 200);
        assert_eq!(points.len(), 200);
        let mut total = Vec3::ZERO;
        for (point, at) in points {
            let c = point.color.to_linear();
            if c.green > 0. {
                assert_eq!(at, Vec3::Z);
                assert_eq!(point.intensity, 40_000.);
            }
            total += Vec3::new(c.red, c.green, c.blue) * point.intensity;
        }
        assert!(total.abs_diff_eq(Vec3::new(640., 1., 640.) * 40_000., 4.));
    }
}
