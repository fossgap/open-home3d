//! Model-facing inputs are geometry and named material patches. Only a
//! sanitized patch from a chat attachment or a cited swatch supplies pixels.
use super::*;
use crate::chat::{
    Attachment,
    samples::{Measured, Samples},
};
use home_model::furniture::{Component, Design, Material, Metrics, Sample};
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    id: Id,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Measure {
    sample: Sample,
    rows: Option<u32>,
    across: Option<f64>,
    #[serde(default)]
    vertical: bool,
}

pub(super) fn measure(
    image: Option<&Attachment>,
    args: Value,
    samples: &mut Samples,
) -> Result<Value> {
    let query: Measure = serde_json::from_value(args).map_err(storage::err)?;
    let pixels = image
        .ok_or("Attach an image to sample a material.")?
        .pixels()?;
    let patch = match query.sample {
        Sample::Rectangle(bounds) => {
            let rows = query.rows.unwrap_or(1);
            let (swatch, detail) = crate::chat::samples::crop(
                &pixels,
                bounds,
                query.vertical,
                rows,
                query.across.unwrap_or(1.),
            )?;
            let mut patch = Measured::local(swatch)?;
            patch.detail = detail;
            patch.proof.courses = rows > 1;
            patch
        }
        Sample::Corners(_) if query.rows.is_some() || query.across.is_some() || query.vertical => {
            return Err("Use a rectangular sample for a field of planks, or four corners for a single surface.".into());
        }
        other => Measured::local(other.extract(&pixels)?)?,
    };
    let mut result = samples.add(patch)?;
    result["source"] = json!("active attachment");
    Ok(result)
}

pub(super) fn inspect(project: &Project, level: usize, args: Value) -> Result<Value> {
    let q: Read = serde_json::from_value(args).map_err(storage::err)?;
    let limit = q.limit.unwrap_or(16);
    if !(1..=32).contains(&limit) {
        return Err("Use limit 1–32.".into());
    }
    let item = project.levels[level]
        .item(q.id)
        .ok_or("Unknown furniture ID.")?;
    let design = Design::read(project, item)?;
    let metrics = design.metrics()?;
    let materials = design
        .materials
        .iter()
        .map(|m| {
            json!({
                "name":m.name,"finish":m.finish,"color":m.color,"glass":m.glass,
                "roughness":m.roughness,"metallic":m.metallic,"photo_texture":m.swatch.is_some()
            })
        })
        .collect::<Vec<_>>();
    // Never echo a stored asset, swatch or model extras object to a provider.
    let mut parts = Vec::new();
    let mut budget = 32 * 1024;
    for c in design.parts.iter().skip(q.offset).take(limit) {
        let mut part = serde_json::to_value(c).map_err(storage::err)?;
        let mut cost = part.to_string().len();
        if cost > 32 * 1024 {
            part = json!({"name":c.name,"material":c.material,"shape":c.shape,"at":c.at,
                "vertices_count":c.vertices.len(),"triangles_count":c.triangles.len(),
                "detail":"Large part. Patch by name to preserve its geometry."});
            cost = part.to_string().len();
        }
        if cost > budget {
            break;
        }
        budget -= cost;
        parts.push(part);
    }
    let next = q.offset.saturating_add(parts.len());
    Ok(
        json!({"id":item.id,"name":item.name,"center":item.pos,"angle":item.angle,"catalogue_kind":item.preset,
        "size_mm":[item.width,item.depth,item.height],"design_size_mm":metrics.size,
        "units":"local right,front,up in mm from rear-left-bottom, before overall resizing",
        "materials":materials,"parts":parts,"part_count":design.parts.len(),
        "next_offset":(next<design.parts.len()).then_some(next)}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: Option<Id>,
    name: Option<String>,
    room: Option<Id>,
    at: Option<Point>,
    angle: Option<f64>,
    direction: Option<assistant::Direction>,
    catalogue: Option<bool>,
    #[serde(default)]
    materials: Vec<Value>,
    #[serde(default)]
    parts: Vec<Value>,
    #[serde(default)]
    remove_parts: Vec<String>,
    #[serde(default)]
    remove_materials: Vec<String>,
}

// Revisions operate on the actual stored recipe. A partial update to one
// drawer must not reset its other dimensions, unrelated parts or materials.
fn patch<T: serde::Serialize + DeserializeOwned>(
    entries: &mut Vec<T>,
    updates: Vec<Value>,
    remove: Vec<String>,
    name: fn(&T) -> &str,
    kind: &str,
) -> Result<()> {
    let mut edited = BTreeSet::new();
    for key in remove {
        let Some(n) = entries.iter().position(|v| name(v) == key) else {
            return Err(format!(
                "Unknown {kind} to remove. Inspect the piece first."
            ));
        };
        entries.remove(n);
    }
    for mut change in updates {
        let key = change["name"]
            .as_str()
            .ok_or_else(|| format!("Give each {kind} a name."))?
            .to_owned();
        if !edited.insert(key.clone()) {
            return Err(format!("Update each {kind} name only once."));
        }
        let existing = entries.iter().position(|v| name(v) == key);
        if let Some(i) = existing {
            let mut original = serde_json::to_value(&entries[i]).map_err(storage::err)?;
            // A new shape replaces the old shape-specific settings.
            if change.get("shape").is_some() && change["shape"] != original["shape"] {
                for field in ["material", "at", "rotate", "count", "step"] {
                    if change.get(field).is_none() && original.get(field).is_some() {
                        change[field] = original[field].take();
                    }
                }
            } else {
                if change.get("color").is_some()
                    || change
                        .get("finish")
                        .is_some_and(|v| *v != original["finish"])
                {
                    original.as_object_mut().unwrap().remove("swatch");
                }
                original
                    .as_object_mut()
                    .unwrap()
                    .append(change.as_object_mut().ok_or("Expected a named object.")?);
                change = original;
            }
        }
        let value =
            serde_json::from_value(change).map_err(|e| format!("Invalid {kind} {key}. {e}"))?;
        if let Some(i) = existing {
            entries[i] = value;
        } else {
            entries.push(value);
        }
    }
    Ok(())
}

pub(super) struct Build {
    pub command: Command,
    pub id: Id,
    pub amend: Option<usize>,
    pub metrics: Metrics,
}

pub(super) fn prepare(
    base: &Project,
    level: usize,
    image: Option<&Attachment>,
    previous: &[Command],
    args: Value,
    pool: &Samples,
) -> Result<Build> {
    let mut q: Request = serde_json::from_value(args).map_err(storage::err)?;
    let floor = base.levels.get(level).ok_or("Unknown floor.")?;
    let target =
        q.id.map(|id| {
            floor.editable(id)?;
            floor
                .item(id)
                .ok_or_else(|| "Use a placed furniture ID.".to_owned())
        })
        .transpose()?;
    let mut design = if let Some(item) = target {
        let mut d = Design::read(base, item)?;
        d.name.clone_from(&item.name);
        d
    } else {
        Design {
            name: String::new(),
            materials: vec![],
            parts: vec![],
        }
    };
    let before = if target.is_some() {
        Some(design.metrics()?)
    } else {
        None
    };
    if let Some(name) = q.name.take() {
        design.name = name;
    }
    if design.name.trim().is_empty() {
        return Err("Specify a name for new furniture.".into());
    }
    if q.materials.len() > furniture::MAX_MATERIALS || q.parts.len() > furniture::MAX_PARTS {
        return Err("Too many materials or parts.".into());
    }
    let mut pixels = None;
    let mut samples = 0;
    for m in &mut q.materials {
        let map = m.as_object_mut().ok_or("Expected a named material.")?;
        if map.contains_key("swatch") {
            return Err("Use sample coordinates on a chat image. Raw data is not allowed.".into());
        }
        if let Some(id) = map.remove("sample_id") {
            if map.contains_key("sample") {
                return Err("Supply sample_id or sample, not both.".into());
            }
            let measured = pool.get(serde_json::from_value(id).map_err(storage::err)?)?;
            map.insert("color".into(), json!(measured.proof.rgb));
            map.insert("swatch".into(), json!(measured.swatch));
            samples += 1;
        }
        if let Some(sample) = map.remove("sample") {
            samples += 1;
            if samples > furniture::MAX_SWATCHES {
                return Err("Use up to eight material samples.".into());
            }
            let sample: Sample = serde_json::from_value(sample)
                .map_err(|_| "Give a normalized sample rectangle or four [x,y] corners.")?;
            if pixels.is_none() {
                pixels = Some(
                    image
                        .ok_or("Attach an image before sampling its texture.")?
                        .pixels()?,
                );
            }
            map.insert(
                "swatch".into(),
                json!(sample.extract(pixels.as_ref().unwrap())?),
            );
        }
    }
    patch(
        &mut design.materials,
        q.materials,
        q.remove_materials,
        |m: &Material| &m.name,
        "material",
    )?;
    patch(
        &mut design.parts,
        q.parts,
        q.remove_parts,
        |p: &Component| &p.name,
        "part",
    )?;
    let metrics = design.metrics()?;
    let (at, angle) = if let (Some(item), Some(old)) = (target, before) {
        if q.room.is_some() || q.direction.is_some() {
            return Err(
                "Omit room and direction when revising a piece. Keep its pose or give a new at."
                    .into(),
            );
        }
        // Keep the frame still when a moving component changes the bounds.
        let shift = (metrics.center() - old.center())
            * pt(item.width / old.size[0], item.depth / old.size[1]);
        let angle = q.angle.unwrap_or(item.angle);
        (
            q.at.unwrap_or(item.pos + rotate(shift, angle.to_radians())),
            angle,
        )
    } else if let Some(at) = q.at {
        if q.direction.is_some() {
            return Err("Use either a wall direction or a precise placement.".into());
        }
        if let Some(room) = q.room
            && !floor.room(room).is_some_and(|r| r.contains(at))
        {
            return Err("Placement centre lies outside the requested room.".into());
        }
        (at, q.angle.unwrap_or(0.))
    } else if q.room.is_some() || !floor.rooms.is_empty() {
        let room = q
            .room
            .or_else(|| (floor.rooms.len() == 1).then(|| floor.rooms[0].id))
            .ok_or("Choose a room ID from get_project or specify an exact plan centre at.")?;
        let (at, angle) = assistant::fit_furniture(base, level, room, metrics.size, q.direction)?;
        (at, q.angle.unwrap_or(angle))
    } else {
        // A standalone furniture study can start without drawing walls.
        let x = floor
            .items
            .iter()
            .flat_map(Item::points)
            .map(|p| p.x)
            .reduce(f64::max)
            .map_or(0., |right| right + 100. + metrics.size[0] * 0.5);
        (pt(x, 0.), q.angle.unwrap_or(0.))
    };
    let id = q.id.unwrap_or(base.next_id);
    let mut catalogue = q.catalogue.unwrap_or(q.id.is_none());
    let mut command_id = q.id;
    let mut amend = None;
    // Consecutive builds allocate one ID per new piece. Revise any of
    // these in place, avoiding stale snapshots of the same preset. Stop
    // at other edits, which might depend on a particular version or ID.
    if let Some(target) = q.id {
        let mut next = base.next_id;
        for (i, cmd) in previous.iter().enumerate().rev() {
            let Command::BuildFurniture {
                id: previous_id,
                catalogue: saved,
                ..
            } = cmd
            else {
                break;
            };
            let instance = match previous_id {
                Some(id) => *id,
                None => {
                    next = next.checked_sub(1).ok_or("Unknown furniture ID.")?;
                    next
                }
            };
            if instance == target {
                amend = Some(i);
                command_id = *previous_id;
                catalogue = q.catalogue.unwrap_or(*saved);
                break;
            }
        }
    }
    Ok(Build {
        command: Command::BuildFurniture {
            id: command_id,
            at,
            angle,
            catalogue,
            design: design.into(),
        },
        id,
        amend,
        metrics,
    })
}
