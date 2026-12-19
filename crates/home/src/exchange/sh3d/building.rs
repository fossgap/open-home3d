//! Recover wall topology while retaining the source measurements.
use super::*;

pub(super) fn walls<'a, 'input>(
    root: Node<'a, 'input>,
    level: impl Fn(Node<'a, 'input>) -> usize,
    p: &mut Project,
    contents: &mut interiors::Contents<'_>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let default_h = attr(root, "wallHeight", 250.)?;
    let mut joins = vec![Vec::new(); p.levels.len()];
    for node in root.children().filter(|n| n.has_tag_name("wall")) {
        let index = level(node);
        if p.levels[index].walls.len() + joins[index].len() >= 4096 {
            return Err("Too many walls".into());
        }
        let mut w = Wall::new(p.id(), pos(node, "Start")?, pos(node, "End")?);
        w.height = attr(node, "height", default_h)? * 10.;
        w.end_height = attr(node, "heightAtEnd", w.height / 10.)? * 10.;
        w.thickness = attr(node, "thickness", 12.)? * 10.;
        w.arc = attr(node, "arcExtent", 0.)?.to_degrees();
        // Very short connectors occur between walls drawn with the mouse.
        // Merge their endpoints. A zero-length segment has no defined axis.
        if w.length() < 10. && valid(w.a) && valid(w.b) {
            joins[index].push((w.a, w.b));
            continue;
        }
        w.validate()?;
        contents.wall(node, p, &mut w);
        p.levels[index].walls.push(w);
    }
    for (index, connectors) in joins.into_iter().enumerate() {
        let l = &mut p.levels[index];
        if !connectors.is_empty() {
            warnings.push(format!(
                "{} · Joined {} wall segments shorter than 10 mm.",
                l.name,
                connectors.len()
            ));
        }
        for (a, b) in connectors {
            for w in &mut l.walls {
                for q in [&mut w.a, &mut w.b] {
                    if q.distance(a) <= JOIN || q.distance(b) <= JOIN {
                        *q = (a + b) * 0.5;
                    }
                }
            }
        }
        let walls = l.walls.clone();
        for w in &mut l.walls {
            let original = w.b - w.a;
            for point in [&mut w.a, &mut w.b] {
                // A partition may end inside the neighbouring wall without its
                // centreline touching. Do not collapse short returns or swap
                // neighbouring endpoints which both fall inside a thick wall.
                if let Some((other, s, _)) = walls
                    .iter()
                    .filter(|q| q.id != w.id)
                    .map(|q| {
                        let (s, d) = q.project(*point);
                        (q, s, d)
                    })
                    .filter(|(q, _, d)| *d < q.thickness * 0.5 && *d < original.length() * 0.4)
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                {
                    *point = other.point(s);
                }
            }
            if w.length() < 10. {
                let source = walls.iter().find(|q| q.id == w.id).unwrap();
                w.a = source.a;
                w.b = source.b;
            }
        }
        p.detect_rooms(index)?;
    }
    Ok(())
}

pub(super) fn rooms<'a, 'input>(
    root: Node<'a, 'input>,
    level: impl Fn(Node<'a, 'input>) -> usize,
    p: &mut Project,
    contents: &mut interiors::Contents<'_>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let mut matched = HashSet::new();
    let mut total = 0;
    for node in root.children().filter(|n| n.has_tag_name("room")) {
        let index = level(node);
        let points = node
            .children()
            .filter(|c| c.has_tag_name("point"))
            .map(|c| pos(c, ""))
            .collect::<Result<Vec<_>>>()?;
        total += points.len();
        if total > 64000 * p.levels.len() {
            return Err("Too many imported floor vertices".into());
        }
        let name = node.attribute("name").unwrap_or("Room");
        let regions = geometry::floor_regions(points)?;
        if regions.is_empty() {
            warnings.push(format!("Skipped a degenerate room outline · {name}"));
            continue;
        }
        let floor = contents
            .texture(node, "floorTexture", p)
            .or_else(|| color(node, "floorColor").map(|c| Surface::new(c, Finish::Matte)));
        let mut ceiling = if node.attribute("ceilingVisible") == Some("false") {
            None
        } else {
            Some(
                contents
                    .texture(node, "ceilingTexture", p)
                    .unwrap_or_else(|| {
                        Surface::new(
                            color(node, "ceilingColor").unwrap_or([244, 242, 235]),
                            Finish::Matte,
                        )
                    }),
            )
        };
        if let Some(s) = &mut ceiling {
            s.optics = interiors::polish(node, "ceilingShininess");
        }
        for region in regions {
            let mut r = Room::new(0, name.into(), region.outer);
            r.voids = region.holes;
            if !r.valid_shape() {
                return Err(format!("Invalid inner outline in {name}"));
            }
            // Match by position and area. An outdoor terrace can wrap the whole
            // building. Matching only by centroid would paint a room inside it.
            let center = r.center();
            let area = r.area();
            let found = p.levels[index]
                .rooms
                .iter()
                .enumerate()
                .filter(|(_, other)| !matched.contains(&other.id))
                .filter_map(|(i, other)| {
                    let err = (area - other.area()).abs() / area;
                    let delta = center.distance(other.center()) / (area.sqrt() * 1000.).max(1.);
                    (err < 0.45
                        && delta < 0.35
                        && (delta < 0.08 || r.contains(other.center()) || other.contains(center)))
                    .then_some((i, err + delta))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = found {
                let other = &p.levels[index].rooms[i];
                r.id = other.id;
                r.boundary = other.boundary.clone();
            } else {
                r.id = p.id();
            }
            matched.insert(r.id);
            r.floor_hidden = node.attribute("floorVisible") == Some("false");
            if let Some(ref s) = floor {
                r.surface = s.clone();
            }
            r.surface.optics = interiors::polish(node, "floorShininess");
            r.ceiling = ceiling.clone();
            if let Some((i, _)) = found {
                p.levels[index].rooms[i] = r;
            } else {
                p.levels[index].rooms.push(r);
            }
        }
    }
    // Preserve unlabelled enclosures, but do not fill a courtyard or add a
    // second slab over an explicitly drawn floor.
    for l in &mut p.levels {
        let redundant = l
            .rooms
            .iter()
            .filter(|r| !matched.contains(&r.id))
            .filter(|r| {
                let at = r.center();
                l.rooms
                    .iter()
                    .any(|source| matched.contains(&source.id) && inside(at, &source.points))
            })
            .map(|r| r.id)
            .collect::<HashSet<_>>();
        l.rooms.retain(|r| !redundant.contains(&r.id));
    }
    Ok(())
}
