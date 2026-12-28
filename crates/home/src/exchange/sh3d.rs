//! Prefer Home.xml and fall back to a bounded, inert reader for older Home records.
use crate::{storage::*, *};
use roxmltree::Node;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::Path;
mod building;
mod catalogue;
mod interiors;
mod lamps;
pub use catalogue::import_collection;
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
fn fixture_kind(name: &str, elevation: f64) -> OpeningKind {
    let name = name.to_lowercase();
    if name.contains("door frame") || name.contains("doorway") || name.contains("passage") {
        OpeningKind::Passage
    } else if elevation > 350.
        || [
            "window", "fenêtre", "fenster", "ventana", "finestra", "janela", "raam",
        ]
        .iter()
        .any(|needle| name.contains(needle))
    {
        OpeningKind::Window
    } else {
        OpeningKind::Door
    }
}

fn project_mount(n: Node, item: &Item) -> Result<WallMount> {
    let mut m = WallMount::new(fixture_kind(&item.name, item.elevation));
    m.thickness = attr(n, "wallThickness", 1.)?;
    m.distance = attr(n, "wallDistance", 0.)?;
    m.mirrored = n.attribute("modelMirrored") == Some("true");
    for sash in n.children().filter(|s| s.has_tag_name("sash")).take(17) {
        m.sashes.push(Sash {
            x: attr(sash, "xAxis", 0.)?,
            y: attr(sash, "yAxis", 0.)?,
            width: attr(sash, "width", 1.)?,
            start: attr(sash, "startAngle", 0.)?,
            end: attr(sash, "endAngle", 0.)?,
        });
    }
    m.normalize_hinges();
    m.valid()
        .then_some(m)
        .ok_or("Unsupported wall depth or hinge measurements.".into())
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
        let slab = attr(n, "floorThickness", 10.)? * 10.;
        let ceiling = n
            .attribute("height")
            .map(|_| attr(n, "height", 0.).map(|h| h * 10.))
            .transpose()?;
        let storey = Storey { slab, ceiling };
        if storey.valid() {
            p.levels[index].storey = storey;
        } else {
            warnings.push(format!(
                "{name} · Used standard slab and ceiling dimensions."
            ));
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
    building::walls(root, level, &mut p, &mut contents, &mut warnings)?;
    building::rooms(root, level, &mut p, &mut contents, &mut warnings)?;
    let mut groups = HashMap::new();
    let mut unmatched = vec![];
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
                connection: None,
                code: None,
                style: Default::default(),
                id,
                hidden: n.attribute("visible") == Some("false"),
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
        if !matches!(
            t,
            "pieceOfFurniture" | "shelfUnit" | "doorOrWindow" | "light"
        ) {
            continue;
        }
        let name = n.attribute("name").unwrap_or("Furniture");
        let at = pos(n, "")?;
        let width = attr(n, "widthInPlan", attr(n, "width", 50.)?)? * 10.;
        let height = attr(n, "heightInPlan", attr(n, "height", 50.)?)? * 10.;
        let depth = attr(n, "depthInPlan", attr(n, "depth", 50.)?)? * 10.;
        let elevation = attr(n, "elevation", 0.)? * 10.;
        let angle = attr(n, "angle", 0.)?.to_degrees();
        let fitted = t == "doorOrWindow" || n.attribute("doorOrWindow") == Some("true");
        let mut i = make(if t == "light" { "light" } else { kind(name) }, p.id(), at).unwrap();
        i.name = name.into();
        i.angle = angle;
        i.width = width;
        i.height = height;
        i.depth = depth;
        i.elevation = elevation.max(0.);
        i.price = attr(n, "price", 0.)?.max(0.);
        i.locked = n.attribute("movable") == Some("false");
        i.hidden = n.attribute("visible") == Some("false")
            || n.ancestors().any(|ancestor| {
                ancestor.has_tag_name("furnitureGroup")
                    && ancestor.attribute("visible") == Some("false")
            });
        i.read_shaft(
            n.attribute("staircaseCutOutShape"),
            n.attribute("modelMirrored") == Some("true"),
            &mut warnings,
        );
        if fitted {
            let mut mount = project_mount(n, &i).unwrap_or_else(|e| {
                warnings.push(format!("{name} · {e}"));
                WallMount::new(fixture_kind(name, i.elevation))
            });
            mount.read_profile(name, n.attribute("cutOutShape"), &mut warnings);
            i.mount = Some(Box::new(mount));
        }
        if let Some(c) = color(n, "color") {
            i.surface.color = c
        }
        if t == "light" {
            lamps::read(n, &mut i, &mut warnings)?;
        }
        if let Some(group) = n.ancestors().find(|p| p.has_tag_name("furnitureGroup")) {
            i.group = Some(*groups.entry(group.id()).or_insert_with(|| p.id()))
        }
        contents.dress(n, &mut p, &mut i)?;
        if fitted {
            match p.levels[index].fit_piece(&i, true) {
                Ok((id, mut opening)) => {
                    if i.model.is_none()
                        && (n.attribute("color").is_some() || i.surface.texture.is_some())
                    {
                        opening.finish = Some(i.surface);
                    }
                    p.levels[index]
                        .walls
                        .iter_mut()
                        .find(|w| w.id == id)
                        .unwrap()
                        .openings
                        .push(opening);
                    continue;
                }
                Err(reason) if n.attribute("boundToWall") != Some("false") => {
                    unmatched.push((i.id, name, reason))
                }
                Err(_) => (),
            }
        }
        p.levels[index].items.push(i)
    }
    // Identical stair models can repeat in a well which was drawn into
    // the upper room boundary by hand. Keep that boundary authoritative.
    let known: HashMap<_, _> = p
        .levels
        .iter()
        .flat_map(|l| &l.items)
        .filter_map(|i| {
            let profile = i.shaft.as_ref()?;
            profile.treads.as_ref()?;
            Some((i.model_key()?, profile.clone()))
        })
        .collect();
    if !known.is_empty() {
        for item in p.levels.iter_mut().flat_map(|l| &mut l.items) {
            if item.shaft.is_none()
                && let Some(profile) = item.model_key().and_then(|key| known.get(&key))
            {
                item.shaft = Some(ShaftProfile {
                    enabled: false,
                    ..profile.clone()
                });
            }
        }
    }
    // An opening across a joint or storeys is kept at its original
    // coordinates. Only warn for intended attachments with no resulting cut.
    if !unmatched.is_empty() {
        let mut attached = HashSet::new();
        for l in &p.levels {
            let cuts = p.through_cuts(l);
            for w in &l.walls {
                attached.extend(cuts.plan_openings(w.id).map(|o| o.id));
            }
        }
        for (id, name, reason) in unmatched {
            if !attached.contains(&id) {
                warnings.push(format!(
                    "{name} did not fit a wall and was kept as furniture. {reason}"
                ));
            }
        }
    }
    warnings.extend(contents.warnings);
    p.validate()?;
    Ok(Migration {
        project: p,
        warnings,
    })
}
