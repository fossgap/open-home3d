//! Prefer Home.xml and fall back to a bounded, inert reader for older Home records.
use crate::{storage::*, *};
use roxmltree::Node;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::Path;
mod interiors;
mod java;

pub struct Migration {
    pub project: Project,
    pub warnings: Vec<String>,
}
fn attr(n: Node, key: &str, default: f64) -> Result<f64> {
    let Some(s) = n.attribute(key) else {
        return Ok(default);
    };
    let num = s.parse::<f64>().map_err(err)?;
    if !num.is_finite() || num.abs() > 1e8 {
        return Err(format!("Invalid {key} value"));
    }
    Ok(num)
}
fn pos(n: Node, suffix: &str) -> Result<Point> {
    Ok(pt(
        attr(n, &format!("x{suffix}"), 0.)?,
        attr(n, &format!("y{suffix}"), 0.)?,
    ) * 10.)
}
fn color(n: Node, key: &str) -> Option<Paint> {
    let v = u32::from_str_radix(n.attribute(key)?.trim_start_matches('#'), 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}
fn kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    [
        ("sofa", "sofa"),
        ("couch", "sofa"),
        ("bedside", "nightstand"),
        ("bed", "bed"),
        ("chair", "dining"),
        ("bath", "bath"),
        ("toilet", "toilet"),
        ("cabinet", "counter"),
        ("basin", "basin"),
        ("lamp", "lamp"),
        ("table", "table"),
        ("carpet", "rug"),
        ("plant", "plant"),
        ("wardrobe", "wardrobe"),
        ("desk", "desk"),
        ("stove", "stove"),
        ("fridge", "fridge"),
        ("sink", "sink"),
        ("stairs", "stairs"),
    ]
    .into_iter()
    .find(|(k, _)| lower.contains(k))
    .map(|(_, value)| value)
    .unwrap_or("block")
}
pub fn import_sh3d(path: &Path) -> Result<Migration> {
    let bytes = read_bytes(path, PROJECT_LIMIT)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(err)?;
    if zip.len() > 16384 {
        return Err("Too many entries in the Sweet Home 3D project.".into());
    }
    let xml = if zip.index_for_name("Home.xml").is_some() {
        member(&mut zip, "Home.xml", JSON_LIMIT)?
    } else {
        let home = member(&mut zip, "Home", JSON_LIMIT)
            .map_err(|e| format!("Expected Home.xml or a readable Home record. {e}"))?;
        java::translate(&home)?
    };
    let text = std::str::from_utf8(&xml).map_err(err)?;
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 200_000,
            ..Default::default()
        },
    )
    .map_err(err)?;
    let root = doc.root_element();
    if !root.has_tag_name("home") {
        return Err("Expected a Sweet Home 3D home".into());
    }
    let mut p = Project::blank();
    p.name = root
        .attribute("name")
        .unwrap_or("Imported home")
        .trim_end_matches(".sh3d")
        .to_owned();
    let mut warnings = vec![];
    let mut contents = interiors::Contents::new(zip, xml.len());
    let mut level_ids = HashMap::new();
    for (index, n) in root
        .children()
        .filter(|n| n.has_tag_name("level"))
        .enumerate()
    {
        let name = n.attribute("name").unwrap_or("Floor");
        let y = attr(n, "elevation", 0.)? * 10.;
        if index == 0 {
            p.levels[0] = Level::new(1, name, y)
        } else {
            p.add_level(name, y, None)?;
        }
        if let Some(id) = n.attribute("id") {
            level_ids.insert(id, index);
        }
    }
    let level = |n: Node| {
        n.ancestors()
            .find_map(|a| {
                a.attribute("level")
                    .and_then(|id| level_ids.get(id).copied())
            })
            .unwrap_or(0)
    };
    let default_h = attr(root, "wallHeight", 250.)?;
    for n in root.children().filter(|n| n.has_tag_name("wall")) {
        let mut w = Wall::new(p.id(), pos(n, "Start")?, pos(n, "End")?);
        w.height = attr(n, "height", default_h)? * 10.;
        w.end_height = attr(n, "heightAtEnd", w.height / 10.)? * 10.;
        w.thickness = attr(n, "thickness", 12.)? * 10.;
        w.arc = attr(n, "arcExtent", 0.)?.to_degrees();
        contents.wall(n, &mut p, &mut w);
        w.validate()?;
        p.levels[level(n)].walls.push(w);
    }
    // A partition may end inside the neighbouring wall without its centreline touching.
    for index in 0..p.levels.len() {
        if p.levels[index].walls.len() > 4096 {
            return Err("Too many walls".into());
        }
        let walls = p.levels[index].walls.clone();
        for w in &mut p.levels[index].walls {
            for point in [&mut w.a, &mut w.b] {
                if let Some((other, s, _)) = walls
                    .iter()
                    .filter(|q| q.id != w.id)
                    .map(|q| {
                        let (s, d) = q.project(*point);
                        (q, s, d)
                    })
                    .filter(|(q, _, d)| *d < q.thickness * 0.5)
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                {
                    *point = other.point(s)
                }
            }
        }
        p.detect_rooms(index)?;
    }
    let mut matched = HashSet::new();
    for n in root.children().filter(|n| n.has_tag_name("room")) {
        let index = level(n);
        let mut points = n
            .children()
            .filter(|c| c.has_tag_name("point"))
            .map(|c| pos(c, ""))
            .collect::<Result<Vec<_>>>()?;
        points.dedup_by(|a, b| a.distance(*b) < JOIN);
        if points.len() < 3 || signed_area(&points).abs() < 100. {
            warnings.push("Skipped a degenerate room outline".into());
            continue;
        }
        let center = polygon_center(&points);
        let found = p.levels[index].rooms.iter().position(|r| {
            !matched.contains(&r.id) && (inside(center, &r.points) || inside(r.center(), &points))
        });
        let name = n.attribute("name").unwrap_or("Room");
        let j = if let Some(i) = found {
            i
        } else {
            let r = Room::new(p.id(), name.into(), points);
            p.levels[index].rooms.push(r);
            p.levels[index].rooms.len() - 1
        };
        let floor_texture = contents.texture(n, "floorTexture", &mut p);
        let ceiling_texture = contents.texture(n, "ceilingTexture", &mut p);
        let room = &mut p.levels[index].rooms[j];
        matched.insert(room.id);
        room.name = name.into();
        if let Some(surface) = floor_texture {
            room.surface = surface;
        } else if let Some(c) = color(n, "floorColor") {
            room.surface = Surface::new(c, Finish::Matte);
        }
        if n.attribute("ceilingVisible") == Some("false") {
            room.ceiling = None;
        } else if let Some(surface) = ceiling_texture {
            room.ceiling = Some(surface);
        } else if let Some(c) = color(n, "ceilingColor") {
            room.ceiling = Some(Surface::new(c, Finish::Matte));
        }
    }
    let mut groups = HashMap::new();
    // The stored model, optional diffuse atlas and whether the model has its own colours.
    type ModelImport = (String, Option<String>, bool);
    let mut models: HashMap<&str, Option<ModelImport>> = HashMap::new();

    for n in root.descendants().filter(Node::is_element) {
        let t = n.tag_name().name();
        let index = level(n);
        match t {
            "backgroundImage" => contents.blueprint(n, &mut p, index)?,
            "compass" => interiors::compass(n, &mut p)?,
            "observerCamera" | "camera"
                if matches!(
                    n.attribute("attribute"),
                    Some("cameraPath" | "storedCamera")
                ) =>
            {
                interiors::viewpoint(n, &mut p)?
            }
            _ => (),
        }
        if t == "dimensionLine" || t == "label" {
            let id = p.id();
            let dim = t == "dimensionLine";
            p.levels[index].notes.push(Note {
                id,
                pos: pos(n, if dim { "Start" } else { "" })?,
                end: if dim { Some(pos(n, "End")?) } else { None },
                text: n
                    .children()
                    .find(|c| c.has_tag_name("text"))
                    .and_then(|c| c.text())
                    .or_else(|| n.text())
                    .unwrap_or("")
                    .trim()
                    .to_owned(),
            });
        }
        if !matches!(t, "pieceOfFurniture" | "doorOrWindow" | "light") {
            continue;
        }
        let name = n.attribute("name").unwrap_or("Furniture");
        let at = pos(n, "")?;
        let width = attr(n, "width", 50.)? * 10.;
        let height = attr(n, "height", 50.)? * 10.;
        let depth = attr(n, "depth", 50.)? * 10.;
        let elevation = attr(n, "elevation", 0.)? * 10.;
        let angle = attr(n, "angle", 0.)?.to_degrees();
        if t == "doorOrWindow" || n.attribute("doorOrWindow") == Some("true") {
            let opening = if elevation > 350. || name.to_lowercase().contains("window") {
                OpeningKind::Window
            } else {
                OpeningKind::Door
            };
            let mut o = Opening::new(p.id(), opening, 0.);
            o.sill = elevation.max(0.);
            o.height = height;
            o.width = width;
            o.flip = n.attribute("modelMirrored") == Some("true");
            let l = &mut p.levels[index];
            let mut choices: Vec<_> = l
                .walls
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let (s, d) = w.project(at);
                    let bad_angle = ((w.b - w.a).to_angle() - angle.to_radians()).sin().abs();
                    (i, s, d + bad_angle * 500.)
                })
                .collect();
            choices.sort_by(|a, b| a.2.total_cmp(&b.2));
            let mut found = false;
            for (idx, s, d) in choices {
                let w = &mut l.walls[idx];
                if d > w.thickness + depth / 2. || width > w.length() {
                    continue;
                }
                o.offset = s.clamp(width / 2., w.length() - width / 2.);
                w.openings.push(o.clone());
                if w.validate().is_ok() {
                    found = true;
                    break;
                }
                w.openings.pop();
            }
            if found {
                continue;
            }
            warnings.push(format!(
                "{name} did not fit a wall and was kept as furniture"
            ));
        }
        let mut i = make(if t == "light" { "light" } else { kind(name) }, p.id(), at).unwrap();
        i.name = name.into();
        i.angle = angle;
        i.width = width;
        i.height = height;
        i.depth = depth;
        i.elevation = elevation.max(0.);
        i.price = attr(n, "price", 0.)?.max(0.);
        i.locked = n.attribute("movable") == Some("false");
        if let Some(c) = color(n, "color") {
            i.surface.color = c
        }
        if t == "light" {
            let power = (attr(n, "power", 0.5)?.clamp(0., 1.) * 200.).round() as u16;
            let source = n
                .children()
                .find(|c| c.has_tag_name("lightSource"))
                .and_then(|c| color(c, "color"));
            i.lamp = Some(LampSettings {
                power,
                color: source.unwrap_or(LampSettings::default().color),
            });
        }
        if let Some(group) = n.ancestors().find(|p| p.has_tag_name("furnitureGroup")) {
            i.group = Some(*groups.entry(group.id()).or_insert_with(|| p.id()))
        }
        if let Some(model) = n
            .attribute("model")
            .filter(|_| name != "White light source")
        {
            if !models.contains_key(model) {
                let mut key = None;
                if let Ok(data) = contents.take(model, ASSET_LIMIT) {
                    let (mime, bytes) = super::mesh::legacy::bundle(model, data, |file, limit| {
                        contents.take(file, limit)
                    })?;
                    let result = super::mesh::read_model(mime, &bytes);
                    let hash = p.asset(
                        bytes,
                        model.into(),
                        mime,
                        "Imported model",
                        "Check source licence",
                    )?;
                    if let Ok(geometry) = result {
                        let map = geometry
                            .texture
                            .map(|image| {
                                p.asset(
                                    super::png(&image)?,
                                    format!("{model} · colour map"),
                                    "image/png",
                                    "Imported colour map",
                                    "Check source licence",
                                )
                            })
                            .transpose()?;
                        let colored =
                            map.is_some() || geometry.vertices.iter().any(|v| v.color != [255; 3]);
                        key = Some((hash, map, colored));
                    } else {
                        warnings.push(format!("The 3D model for {name} is unsupported. Its saved dimensions were used."));
                    }
                } else {
                    warnings.push(format!(
                        "The 3D model for {name} was missing. Its saved dimensions were used."
                    ))
                }
                models.insert(model, key);
            }
            if let Some((hash, map, colored)) = models[model].clone() {
                i.model = Some(hash);
                if colored && n.attribute("color").is_none() {
                    i.surface.color = [255; 3];
                }
                i.surface.finish = Finish::Matte;
                i.surface.texture = map;
            }
        }
        p.levels[index].items.push(i)
    }
    warnings.extend(contents.warnings);
    p.validate()?;
    Ok(Migration {
        project: p,
        warnings,
    })
}
