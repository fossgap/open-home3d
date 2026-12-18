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
            for cell in wall_cells(w) {
                if cell.bottom >= 1800. || cell.top[0].max(cell.top[1]) <= 35. {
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
            if !i.walkable() {
                boxes.push(barrier(i.pos, i.angle.to_radians(), i.width, i.depth))
            }
        }
    }
    if boxes.len() > 65536 {
        return Err("This floor has too many obstacles for the offline viewer".into());
    }
    Ok(boxes)
}
/// The exported page contains visible geometry and attribution only. The project,
/// source photos, blueprint, edit history and prices stay on the author's machine.
pub fn html(p: &Project, level: usize) -> Result<Vec<u8>> {
    let l = p.levels.get(level).ok_or("Unknown floor")?;
    let scene = Scene::build(p, level);
    let glb = super::gltf(p, &scene, true)?;
    let roles: Vec<_> = scene
        .parts
        .iter()
        .map(|part| match part.role {
            Role::Exterior(dir) => json!(dir),
            Role::Ceiling => json!("ceiling"),
            Role::Glass => scene
                .parts
                .iter()
                .find_map(|other| match other.role {
                    Role::Exterior(n) if part.id == other.id => Some(json!(n)),
                    _ => None,
                })
                .unwrap_or_default(),
            Role::Solid => serde_json::Value::Null,
        })
        .collect();
    let (a, b) = l.bounds();
    let start = walk_start(l);
    // Look towards an internal doorway when possible.
    let target = l
        .walls
        .iter()
        .filter(|w| {
            l.rooms
                .iter()
                .filter(|r| r.boundary.contains(&w.id))
                .count()
                > 1
        })
        .flat_map(|w| {
            w.openings
                .iter()
                .filter(|o| o.kind != OpeningKind::Window)
                .map(|o| w.point(o.offset))
        })
        .min_by(|a, b| a.distance(start).total_cmp(&b.distance(start)))
        .unwrap_or(start - Point::Y);
    let heading = (target.x - start.x).atan2(start.y - target.y);
    let rooms: Vec<_> = l
        .rooms
        .iter()
        .filter(|_| !l.layers[0].hidden)
        .map(|r| {
            json!([
                r.name,
                r.points.iter().map(|q| *q * 0.001).collect::<Vec<_>>()
            ])
        })
        .collect();
    let meta = json!({
        "name":p.name,"level":l.name,"area":if l.layers[0].hidden{0.}else{l.area()},"bounds":[a*0.001,b*0.001],
        "start":start*0.001,"heading":heading,"boxes":obstacles(l)?,"roles":roles,"rooms":rooms,
        "sun":p.sun.direction(),"lights":scene.lights.iter().take(8).map(|l|l.position).collect::<Vec<_>>(),
        "lightColors":scene.lights.iter().take(8).map(|l|l.radiance()).collect::<Vec<_>>(),
    });
    let meta = serde_json::to_vec(&meta).map_err(storage::err)?;
    // Base64 is deliberate. No user-controlled text is interpolated into markup or JS.
    let page = include_str!("../../../../viewer/index.html")
        .replace("@DATA@", &STANDARD.encode(meta))
        .replace(
            "@MODULE@",
            &STANDARD.encode(include_bytes!("../../../../viewer/navigation.wasm")),
        )
        .replace("@MODEL@", &STANDARD.encode(glb));
    Ok(page.into_bytes())
}
