use super::*;

/// A row of spots shares a single inspector switch. The source colours
/// remain intact until the owner sets a different tint for the fixture.
pub(super) fn append(lights: &mut Vec<Light>, i: &Item, parts: &[Part]) {
    let Some(settings) = i.lighting().filter(|s| s.power > 0) else {
        return;
    };
    if let Some(first) = i.bulbs.first() {
        for source in &i.bulbs {
            let [x, y, z] = source.offset.map(f64::from);
            let point = i.pos + rotate(pt(x * i.width, y * i.depth), i.angle.to_radians());
            let position = xyz(point, i.elevation + z * i.height);
            let color = if settings.color == first.color {
                source.color
            } else {
                settings.color
            };
            let radius = source
                .diameter
                .map_or(0.0325, |d| d * i.width as f32 * 0.0005);
            lights.push(Light {
                id: i.id,
                position,
                radius,
                settings: LampSettings { color, ..settings },
            });
        }
        return;
    }
    // A material source may be inset in an imported housing. Use its
    // fitted bounding box, after all transformations, as the source.
    let mut position = collection::bulb(i);
    let mut radius = (i.width.min(i.depth).min(i.height) * 0.00022).clamp(0.005, 0.3) as f32;
    if i.model.is_some()
        && let Some((lo, hi)) = parts
            .iter()
            .filter(|p| p.diffuser())
            .map(Part::bounds)
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    {
        position = (lo + hi) * 0.5;
        radius = ((hi - lo).max_element() * 0.5).clamp(0.002, 2.);
    }
    lights.push(Light {
        id: i.id,
        position,
        radius,
        settings,
    });
}
