//! Explicit allow-list for model-visible data. In particular, never serialize
//! Project, Item or Opening wholesale (photos, assets and import metadata).
use home_model::*;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Query {
    level: Option<Id>,
    ids: Option<Vec<Id>>,
    room: Option<Id>,
    category: Option<String>,
    query: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}
impl Query {
    fn matches(&self, label: &str) -> bool {
        self.query
            .as_ref()
            .is_none_or(|q| label.to_lowercase().contains(&q.trim().to_lowercase()))
    }
    fn accepts(&self, category: &str, id: Id, label: &str) -> bool {
        self.ids.as_ref().is_none_or(|ids| ids.contains(&id))
            && self.category.as_ref().is_none_or(|s| s == category)
            && self.matches(label)
    }
    fn page(&self, results: impl Iterator<Item = Value>) -> Result<Value> {
        let offset = self.offset.unwrap_or(0);
        let limit = self.limit.unwrap_or(16);
        if !(1..=32).contains(&limit)
            || self.ids.as_ref().is_some_and(|ids| ids.len() > 32)
            || self.query.as_ref().is_some_and(|s| s.len() > 256)
        {
            return Err("Use a short search and a limit of 1 to 32.".into());
        }
        let mut entries: Vec<_> = results.skip(offset).take(limit + 1).collect();
        let more = entries.len() > limit;
        entries.truncate(limit);
        Ok(json!({"entries":entries,"next_offset":more.then(||offset+limit)}))
    }
}
pub(super) fn surface(s: &Surface) -> Value {
    let mut result =
        json!({"color":s.representative_color(),"finish":s.finish,"textured":s.texture.is_some()});
    if let Some(p) = &s.product {
        result["product"] = json!(brief(&p.name));
        result["provisional"] = json!(p.provisional);
        result["has_source"] = json!(p.source.is_some());
        result["sampled"] = json!(p.sample.is_some());
        if let Some(sample) = &p.sample {
            result["sample_rgb"] = json!(sample.rgb);
            result["sample_label"] = json!(sample.label);
        }
        if let Some(mm) = p.thickness_mm {
            result["thickness_mm"] = json!(mm);
        }
    }
    if let Some(size) = s.piece_size() {
        result["piece_mm"] = json!(size);
        if s.is_plank_floor() {
            result["pattern"] = json!("staggered planks, length × width");
        }
        if s.finish == Finish::Tile && s.map(MapChannel::Normal).is_some() {
            result["relief"] = json!(true);
        }
    }
    if let Some(map) = s.mapping {
        result["angle"] = json!(map.angle);
    }
    result
}
fn brief(name: &str) -> String {
    name.chars().take(128).collect()
}

// Assembly kinds include the embedded model's asset hash. A provider
// placing a copy needs the catalogue key, if the piece has one.
pub(super) fn item_kind(i: &Item) -> &str {
    if furniture::Design::is_assembly(i) {
        i.preset.as_deref().unwrap_or("assembled")
    } else {
        &i.kind
    }
}

fn inspect(l: &Level, q: &Query) -> Result<Value> {
    let furniture = l.items.iter().filter_map(|i| {
        // Skip polygon tests for items outside an ID or category query.
        if !q.accepts("furniture", i.id, &format!("{} {}", item_kind(i), i.name)) {
            return None;
        }
        let room = l
            .rooms
            .iter()
            .find(|r| r.contains(i.room_point()))
            .map(|r| r.id);
        if q.room.is_some() && q.room != room {
            return None;
        }
        Some(json!({
            "type": "furniture", "id": i.id, "kind": item_kind(i), "name": brief(&i.name),
            "center": i.pos, "room": room, "width": i.width, "depth": i.depth,
            "height": i.height, "elevation": i.elevation, "angle": i.angle,
            "surface": surface(&i.surface), "price_eur": i.price, "locked": i.locked,
            "group": i.group, "construction": i.construction, "lamp": i.lamp,
            "assembled": furniture::Design::is_assembly(i)
        }))
    });
    let rooms = l.rooms.iter()
        .filter(|r| q.room.is_none_or(|id| id == r.id) && q.accepts("room", r.id, &r.name))
        .map(|r| json!({
            "type": "room", "id": r.id, "name": brief(&r.name),
            "center": r.center(), "area_m2": r.area(),"outdoor":r.outdoor,"floor_visible":!r.floor_hidden,
            "points": r.points.iter().take(96).collect::<Vec<_>>(), "point_count": r.points.len(),
            "walls": r.boundary.iter().take(96).collect::<Vec<_>>(), "void_count": r.voids.len(),
            "floor": surface(&r.surface), "ceiling": r.ceiling.as_ref().map(surface),
            "wall_finishes": r.wall_finishes.iter().take(48)
                .map(|(id, s)| json!({"wall": id, "finish": surface(s)})).collect::<Vec<_>>(),
            "layouts": r.layouts.iter().map(|layout| brief(&layout.name)).collect::<Vec<_>>()
        }));
    let adjacent = |w: &Wall| {
        q.room.is_none_or(|id| {
            l.room(id).is_some_and(|r| {
                r.boundary.contains(&w.id) || w.fitted_front && r.contains((w.a + w.b) * 0.5)
            })
        })
    };
    let walls = l.walls.iter()
        .filter(|w| q.accepts("wall", w.id, "wall") && adjacent(w))
        .map(|w| json!({
            "type": "wall", "id": w.id, "a": w.a, "b": w.b, "length": w.length(),
            "thickness": w.thickness, "height": w.height, "end_height": w.end_height,
            "fitted_front": w.fitted_front, "open_divider": w.divider(),
            "arc": w.arc, "locked": w.locked, "left": surface(w.left.as_ref().unwrap_or(&w.surface)),
            "right": surface(w.right.as_ref().unwrap_or(&w.surface)),
            "openings": w.openings.iter().take(48).map(|o| o.id).collect::<Vec<_>>()
        }));
    let openings = l
        .walls
        .iter()
        .flat_map(|w| w.openings.iter().map(move |o| (w, o)))
        .filter(|(w, o)| q.accepts("opening", o.id, &format!("{:?}", o.kind)) && adjacent(w))
        .map(|(w, o)| {
            json!({
                "type": "opening", "wall": w.id, "id": o.id, "kind": o.kind,
                "width": o.width, "height": o.height, "offset": o.offset,
                "sill": o.sill, "flip": o.flip, "settings": o.joinery,
                "fitted_front": w.fitted_front, "open_divider": w.divider()
            })
        });
    let notes = l
        .notes
        .iter()
        .filter(|n| {
            q.accepts("note", n.id, &n.text)
                && q.room
                    .is_none_or(|id| l.room(id).is_some_and(|r| r.contains(n.pos)))
        })
        .map(|n| {
            json!({
                "type":"note","id":n.id,"text":brief(&n.text),"at":n.pos,"end":n.end,"style":n.style,"connection":n.connection,"code":n.code,"points":n.path(l)
            })
        });
    q.page(
        furniture
            .chain(rooms)
            .chain(walls)
            .chain(openings)
            .chain(notes),
    )
}

pub(super) fn call(
    p: &Project,
    active: usize,
    selection: &[Id],
    name: &str,
    args: Value,
    staged: usize,
) -> Result<Value> {
    let q: Query = serde_json::from_value(args).map_err(storage::err)?;
    let idx = q
        .level
        .map(|id| p.level_index(id))
        .transpose()?
        .unwrap_or(active);
    let l = &p.levels[idx];
    match name {
        "get_project" => {
            let offset = q.offset.unwrap_or(0);
            let page = 32;
            let selected = selection.iter().skip(offset).take(page).collect::<Vec<_>>();
            let count = l.rooms.len().max(l.items.len()).max(selection.len());
            let rooms = l
                .rooms
                .iter()
                .skip(offset)
                .take(page)
                .map(|r| json!({"id":r.id,"name":brief(&r.name),"area_m2":r.area(),"outdoor":r.outdoor,"floor_visible":!r.floor_hidden}))
                .collect::<Vec<_>>();
            let items = l
                .items
                .iter()
                .skip(offset)
                .take(page)
                .map(|i| json!({"id":i.id,"name":brief(&i.name),"kind":item_kind(i),"assembled":furniture::Design::is_assembly(i)}))
                .collect::<Vec<_>>();
            Ok(json!({
                "name":brief(&p.name),"north":p.sun.north,"active_level":p.levels[active].id,"selected":selected,
                "selection_count":selection.len(),"pending_edits":staged,
                "levels":p.levels.iter().map(|floor|json!({"id":floor.id,"name":brief(&floor.name),"elevation":floor.elevation,"area_m2":floor.area(),"outdoor_m2":floor.outdoor_area()})).collect::<Vec<_>>(),
                "level":l.id,"layers":l.layers,"room_count":l.rooms.len(),"rooms":rooms,
                "furniture_count":l.items.len(),"items":items,"wall_count":l.walls.len(),
                "next_offset":(count > offset.saturating_add(page)).then(||offset+page),
                "units":"mm, +x east, +y south, clockwise degrees, areas m², EUR"
            }))
        }
        "inspect_objects" => inspect(l, &q),
        "list_catalog" => {
            let standard=CATALOG.iter().filter(|i|q.matches(&format!("{} {} {}",i.key,i.name,i.category)))
                .map(|i|json!({"kind":i.key,"name":i.name,"category":i.category,"size":i.size,"price_eur":i.cost}));
            let custom=p.custom.iter().filter(|i|q.matches(&format!("{} {}",i.library_key(),i.name)))
                .map(|i|json!({"kind":i.library_key(),"name":brief(&i.name),"category":"Custom","size":[i.width,i.depth,i.height],"price_eur":i.price}));
            let mut answer = q.page(standard.chain(custom))?;
            answer["size_units"] = json!("width,depth,height in mm");
            Ok(answer)
        }
        "get_estimate" => {
            let e = p.budget_estimate();
            let materials=q.page(e.materials.values().map(|m|json!({
                "name":brief(&m.name),"work":m.work.label(),"area_m2":m.area,"length_m":m.length,"quantity":m.quantity,
                "pieces":m.pieces,"litres":m.litres,"approximate":m.approximate,"material":m.cost,"labour":m.labour
            })))?;
            Ok(
                json!({"currency":p.pricing.budget.exchange.code,"expenses":e.expenses,"spent":e.spent,"outstanding":e.outstanding(),
                "budget_target":e.balance().map(|_|e.target),"budget_remaining":e.balance(),
                "furniture":e.furniture,"materials":e.material,"labour":e.labour,"tax":e.tax,"total":e.total(),
                "floors_m2":e.floors,"walls_m2":e.walls,"ceilings_m2":e.ceilings,"materials_breakdown":materials}),
            )
        }
        "describe_edit" => Err("Specify the command name.".into()),
        _ => Err("Unknown editor tool.".into()),
    }
}
