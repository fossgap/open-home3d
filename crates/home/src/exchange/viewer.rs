use crate::{
    scene::{Role, Scene},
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
struct Obstacles {
    boxes: Vec<[f32; 6]>,
    tops: Vec<[f32; 2]>,
}
fn obstacles(
    l: &mut Level,
    cuts: &ThroughCuts,
    index: usize,
    links: &[Stairway],
) -> Result<Obstacles> {
    let measured = |id| {
        links
            .iter()
            .any(|s| s.item == id && s.connects(index) && s.measured())
    };
    let items = std::mem::take(&mut l.items);
    let mut stairs = vec![];
    let mut tops = vec![];
    // A negative width marks the ellipse variant of the six-float
    // obstacle record in navigation.wasm. Use the same solids as Walk.
    let to_box = |p: crate::footprint::Pad| {
        barrier(
            p.center,
            p.axis.to_angle(),
            if p.ellipse {
                -p.half.x * 2.
            } else {
                p.half.x * 2.
            },
            p.half.y * 2.,
        )
    };
    let mut boxes = vec![];
    for i in items {
        if let Some(link) = links.iter().find(|f| f.item == i.id && f.lower == index) {
            if link.has_underpass() {
                // Keep low stringers and supports as ground obstacles.
                // A visitor on the treads crosses these from above.
                for part in link.low_parts() {
                    if boxes.len() >= 65536 {
                        return Err(
                            "This floor has too many obstacles for the offline viewer".into()
                        );
                    }
                    boxes.push(to_box(part));
                    tops.push([if link.measured() { -2. } else { -3. }, 0.]);
                }
            } else if link.measured()
                && let Some(shape) = i.tread_outline()
            {
                stairs.push(shape);
            }
            continue;
        }
        for (pad, base, top) in i.visitor_volumes() {
            if boxes.len() >= 65536 {
                return Err("This floor has too many obstacles for the offline viewer".into());
            }
            boxes.push(to_box(pad));
            tops.push([(base * 0.001) as f32, (top * 0.001) as f32]);
        }
    }
    for w in &l.walls {
        for pad in w.visitor_pads(cuts) {
            boxes.push(to_box(pad));
            tops.push([-1., (w.height.max(w.end_height) * 0.001) as f32]);
            if boxes.len() > 65536 {
                return Err("This floor has too many obstacles for the offline viewer".into());
            }
        }
    }
    boxes.extend(cuts.spanning(l.id).map(to_box));
    // Negative depth is a polygon edge, followed by an end-of-ring bit.
    // -2 marks an imported stair or its opening. Only a visitor on a
    // measured flight may cross these barriers. Other holes stay solid.
    let rings = cuts
        .voids(l)
        .iter()
        .flat_map(|region| {
            region
                .rings()
                .enumerate()
                .map(|(k, r)| (r, false, k == region.holes.len()))
        })
        .chain(cuts.shaft_rings(l).map(|(id, r)| (r, measured(id), true)))
        .chain(stairs.iter().map(|p| (p.as_slice(), true, true)));
    for (ring, linked, last) in rings {
        for (idx, (a, b)) in edges(ring).enumerate() {
            boxes.push(
                [
                    a.x * 0.001,
                    a.y * 0.001,
                    b.x * 0.001,
                    b.y * 0.001,
                    if last && idx + 1 == ring.len() {
                        1.
                    } else {
                        0.
                    },
                    if linked { -2. } else { -1. },
                ]
                .map(|v| v as f32),
            );
        }
    }
    if boxes.len() > 65536 {
        return Err("This floor has too many obstacles for the offline viewer".into());
    }
    Ok(Obstacles { boxes, tops })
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
    let (start, heading) = Stairway::entrance_in(&l, index, links, scene.through_cuts());
    let rooms: Vec<_> = l
        .rooms
        .iter()
        .filter(|r| !r.floor_hidden)
        .flat_map(|r| {
            scene
                .through_cuts()
                .plates(&l, r, false, &[])
                .into_iter()
                .map(move |part| {
                    json!([
                        r.name,
                        part.outer.iter().map(|q| *q * 0.001).collect::<Vec<_>>(),
                        part.holes
                            .iter()
                            .map(|ring| ring.iter().map(|q| *q * 0.001).collect::<Vec<_>>())
                            .collect::<Vec<_>>()
                    ])
                })
        })
        .collect();
    let contact = if let Some(map) = scene::ContactMap::build(&l) {
        json!({"origin":map.origin, "size":map.size, "image":STANDARD.encode(super::png(&map.image)?)})
    } else {
        serde_json::Value::Null
    };
    let Obstacles { boxes, tops } = obstacles(&mut l, scene.through_cuts(), index, links)?;
    Ok(json!({
        "contact":contact,"tops":tops,
        "index":index,"level":l.name,"area":scene.through_cuts().level_area(&l),"bounds":[a*0.001,b*0.001],
        "start":start*0.001,"heading":heading,"boxes":boxes,"rooms":rooms,
        "y": y, "top": top, "shots": l.shots,
        "lightTree":scene::LightTree::new(&scene.lights).browser(),
    }))
}

/// By default the tour shares only the selected level, including its viewpoints.
pub fn html(p: &Project, level: usize) -> Result<Vec<u8>> {
    tour(p, level, false)
}

/// The exported page contains visible geometry, navigation data and attribution.
/// Original files, blueprint, edit history and prices stay on the author's machine.
pub fn tour(p: &Project, level: usize, all_levels: bool) -> Result<Vec<u8>> {
    let visible = p.for_display();
    let p = visible.as_ref();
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
            "route":flight.route,"under":flight.has_underpass(),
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
        "skyCredit":p.landscape_credit(),
        "skyTint":scene::sky_tint(glam::Vec3::from_array(p.sun.direction())),
        "sun":p.sun.direction(),
    });
    let meta = serde_json::to_vec(&meta).map_err(storage::err)?;
    // Base64 is deliberate. No user-controlled text is interpolated into markup or JS.
    let sky = super::png(&scene::environment(p)?.prepared(&p.sun.horizon))?;
    let page = include_str!("../../../../viewer/index.html")
        .replace("@LOCALES@", include_str!("../../../../viewer/locales.js"))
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
