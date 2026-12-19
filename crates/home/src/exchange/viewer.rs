use crate::{
    scene::{Role, Scene, wall_cells},
    *,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;

fn barrier(pos: Point, angle: f64, width: f64, depth: f64) -> [f32; 6] {
    let (s, c) = angle.sin_cos();
    [
        pos.x / 1000.,
        pos.y / 1000.,
        c,
        s,
        width / 2000.,
        depth / 2000.,
    ]
    .map(|v| v as f32)
}
fn obstacles(l: &Level) -> Result<Vec<[f32; 6]>> {
    let mut boxes = vec![];
    if !l.layers[0].hidden {
        for w in &l.walls {
            for o in &w.openings {
                for [a, b] in o.barriers(w) {
                    boxes.push(barrier(
                        (a + b) * 0.5,
                        (b - a).to_angle(),
                        a.distance(b),
                        38.,
                    ));
                }
            }
            for cell in wall_cells(w) {
                if cell.bottom.min(cell.end_bottom) >= 1800. || cell.top[0].max(cell.top[1]) <= 35.
                {
                    continue;
                }
                let a = w.point(cell.left);
                let b = w.point(cell.right);
                boxes.push(barrier(
                    (a + b) * 0.5,
                    (b - a).to_angle(),
                    a.distance(b),
                    w.thickness,
                ));
            }
        }
    }
    if !l.layers[1].hidden {
        for i in &l.items {
            if i.kind == "balcony" && i.elevation <= 35. {
                let angle = i.angle.to_radians();
                for [a, b] in i.balcony_edges() {
                    boxes.push(barrier(
                        i.pos + rotate((a + b) * 0.5, angle),
                        angle + (b - a).to_angle(),
                        a.distance(b),
                        48.,
                    ));
                }
            } else if !i.walkable() {
                boxes.push(barrier(i.pos, i.angle.to_radians(), i.width, i.depth))
            }
        }
    }
    if boxes.len() > 65536 {
        return Err("This floor has too many obstacles for the offline viewer".into());
    }
    Ok(boxes)
}
fn floor_data(
    p: &Project,
    index: usize,
    scene: &Scene,
    links: &[Stairway],
    y: f64,
) -> Result<serde_json::Value> {
    // Omit notes and hidden layers from the framing and arrival point too.
    let mut l = p.levels[index].clone();
    l.notes.clear();
    if l.layers[0].hidden {
        l.walls.clear();
        l.rooms.clear();
    }
    if l.layers[1].hidden {
        l.items.clear();
    }
    let top = scene
        .parts
        .iter()
        .map(|part| part.bounds().1.y as f64 - y)
        .fold(2.7, f64::max);
    let (a, b) = l.bounds();
    let (start, heading) = Stairway::entrance(&l, index, links);
    let rooms: Vec<_> = l
        .rooms
        .iter()
        .map(|r| {
            json!([
                r.name,
                r.points.iter().map(|q| *q * 0.001).collect::<Vec<_>>()
            ])
        })
        .collect();
    let contact = if let Some(map) = scene::ContactMap::build(&l) {
        json!({"origin":map.origin, "size":map.size, "image":STANDARD.encode(super::png(&map.image)?)})
    } else {
        serde_json::Value::Null
    };
    Ok(json!({
        "contact":contact,
        "index":index,"level":l.name,"area":l.area(),"bounds":[a*0.001,b*0.001],
        "start":start*0.001,"heading":heading,"boxes":obstacles(&l)?,"rooms":rooms,
        "y": y, "top": top, "shots": l.shots,
        "lights":scene.lights.iter().take(8).map(|l|l.position).collect::<Vec<_>>(),
        "lightColors":scene.lights.iter().take(8).map(|l|l.radiance()).collect::<Vec<_>>(),
    }))
}

/// By default the tour shares only the selected level, including its viewpoints.
pub fn html(p: &Project, level: usize) -> Result<Vec<u8>> {
    tour(p, level, false)
}

/// The exported page contains visible geometry, navigation data and attribution.
/// Original files, blueprint, edit history and prices stay on the author's machine.
pub fn tour(p: &Project, level: usize, all_levels: bool) -> Result<Vec<u8>> {
    if level >= p.levels.len() {
        return Err("Unknown floor".into());
    }
    let links = if all_levels { p.stairways() } else { vec![] };
    let mut flights = vec![];
    let mut landings = std::collections::HashMap::new();
    for flight in &links {
        let i = p.levels[flight.lower]
            .item(flight.item)
            .ok_or("Missing stairs")?;
        landings.insert(i.id, flight.upper);
        let metres = |q: Point| (q * 0.001).as_vec2().to_array();
        let outline: Vec<_> = flight.outline.iter().copied().map(metres).collect();
        let treads: Vec<_> = flight.treads().map(|line| line.map(metres)).collect();
        flights.push(json!({
            "outline":outline,"treads":treads,
            "lower":flight.lower,"upper":flight.upper,"profile":flight.viewer_profile(),
            "box":barrier(i.pos,i.angle.to_radians(),i.width,i.depth)
        }));
    }
    let mut floors = vec![];
    let mut roles = vec![];
    let mut scene = Scene::default();
    for (index, l) in p.levels.iter().enumerate() {
        let (s, y) = if all_levels {
            (Scene::storey(p, index, &links, 0.), l.elevation / 1000.)
        } else if index == level {
            (Scene::build(p, index), 0.)
        } else {
            continue;
        };
        if s.parts.is_empty() {
            continue;
        }
        floors.push(floor_data(p, index, &s, &links, y)?);
        roles.extend(s.parts.iter().map(|part| match part.role {
            Role::Ceiling => json!([index, "ceiling"]),
            role => json!([index, role.exterior(), landings.get(&part.id)]),
        }));
        scene.parts.extend(s.parts);
    }
    let glb = super::gltf(p, &scene, true)?;
    let meta = json!({
        "name":p.name,"initial":level,"floors":floors,"roles":roles,"flights":flights,
        "skyTint":scene::sky_tint(glam::Vec3::from_array(p.sun.direction())),
        "sun":p.sun.direction(),
    });
    let meta = serde_json::to_vec(&meta).map_err(storage::err)?;
    // Base64 is deliberate. No user-controlled text is interpolated into markup or JS.
    let sky = super::png(scene::scenery())?;
    let page = include_str!("../../../../viewer/index.html")
        .replace(
            "@IMMERSIVE@",
            include_str!("../../../../viewer/immersive.js"),
        )
        .replace("@SOFTWARE@", include_str!("../../../../viewer/software.js"))
        .replace(
            "@RASTER@",
            &STANDARD.encode(include_bytes!("../../../../viewer/raster.wasm")),
        )
        .replace("@DATA@", &STANDARD.encode(meta))
        .replace("@SKY@", &STANDARD.encode(sky))
        .replace(
            "@MODULE@",
            &STANDARD.encode(include_bytes!("../../../../viewer/navigation.wasm")),
        )
        .replace("@MODEL@", &STANDARD.encode(glb));
    Ok(page.into_bytes())
}
