use super::*;
use glam::{Mat3, vec3};

pub(super) fn read(n: Node, item: &mut Item, warnings: &mut Vec<String>) -> Result<()> {
    // Source coordinates are normalized after catalogue orientation, before
    // individual tilt, mirroring and the instance rotation in the plan.
    let axes = interiors::orientation(
        None,
        n.attribute("modelMirrored") == Some("true"),
        attr(n, "pitch", 0.)? as f32,
        attr(n, "roll", 0.)? as f32,
    )?;
    let rotation = Mat3::from_cols_array(&axes);
    let dimensions = vec3(item.width as f32, item.height as f32, item.depth as f32);
    let original = vec3(
        attr(n, "width", item.width / 10.)? as f32,
        attr(n, "height", item.height / 10.)? as f32,
        attr(n, "depth", item.depth / 10.)? as f32,
    ) * 10.;
    let power = (attr(n, "power", 0.5)?.clamp(0., 1.) * 200.).round() as u16;
    let sources = n.children().filter(|c| c.has_tag_name("lightSource"));
    let mut tint = None;
    for s in sources {
        if item.bulbs.len() == 64 {
            warnings.push(format!("{} · Kept the first 64 bulbs.", item.name));
            break;
        }
        let source = vec3(
            attr(s, "x", 0.5)? as f32 - 0.5,
            attr(s, "z", 0.5)? as f32 - 0.5,
            0.5 - attr(s, "y", 0.5)? as f32,
        );
        let point = (rotation * (original * source)) / dimensions;
        let diameter = if s.attribute("diameter").is_some() {
            Some(attr(s, "diameter", 0.)? as f32 * original.x / dimensions.x)
        } else {
            None
        };
        let bulb = Bulb {
            offset: [point.x, point.z, point.y + 0.5],
            diameter,
            color: color(s, "color").unwrap_or(LampSettings::default().color),
        };
        if bulb.valid() {
            tint.get_or_insert(bulb.color);
            item.bulbs.push(bulb);
        } else {
            warnings.push(format!("{} · Skipped an invalid light source.", item.name));
        }
    }
    if tint.is_none()
        && let Some(name) = n
            .children()
            .find(|c| c.has_tag_name("lightSourceMaterial"))
            .and_then(|c| c.attribute("name"))
    {
        tint = n
            .children()
            .find(|c| c.has_tag_name("material") && c.attribute("name") == Some(name))
            .and_then(|m| color(m, "color"));
    }
    item.lamp = Some(LampSettings {
        power,
        color: tint.unwrap_or(LampSettings::default().color),
    });
    Ok(())
}
