//! Floor plates and ceilings share the same subtraction, including the case
//! where a shaft crosses a room edge, an existing courtyard or another shaft.
use super::*;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shaft {
    item: Id,
    outline: Vec<Point>,
    bounds: (Point, Point),
    bottom: f64,
    top: f64,
    floor: bool,
}

impl Item {
    pub(crate) fn read_shaft(
        &mut self,
        profile: Option<&str>,
        mirror: bool,
        warnings: &mut Vec<String>,
    ) {
        let Some(path) = profile.filter(|s| !s.trim().is_empty() && *s != "false") else {
            return;
        };
        match parse(path) {
            Ok(mut ring) => {
                if mirror {
                    for p in &mut ring {
                        p.x = 1. - p.x;
                    }
                }
                self.shaft = Some(ShaftProfile {
                    outline: ring,
                    enabled: true,
                    treads: None,
                });
            }
            Err(_) => warnings.push(format!(
                "{} · Unsupported stair opening. Review the floor above.",
                self.name
            )),
        }
    }
    pub fn shaft_outline(&self) -> Option<Vec<Point>> {
        self.shaft.as_ref().filter(|s| s.enabled)?;
        self.tread_outline()
    }
    pub(crate) fn tread_outline(&self) -> Option<Vec<Point>> {
        let ring = &self.shaft.as_ref()?.outline;
        if ring.is_empty() {
            return Some(self.points().to_vec());
        }
        let size = pt(self.width, self.depth);
        let turn = Point::from_angle(self.angle.to_radians());
        Some(
            ring.iter()
                .map(|p| self.pos + turn.rotate((*p - Point::splat(0.5)) * size))
                .collect(),
        )
    }
}

/// Clip to one side of a linear height field. A ceiling that rises
/// through the top of a shaft will only be cut up to that intersection.
fn clip(points: Vec<Point>, height: impl Fn(Point) -> f64, limit: f64, above: bool) -> Vec<Point> {
    let mut output = vec![];
    for (a, b) in edges(&points) {
        let (u, v) = (height(a) - limit, height(b) - limit);
        let (start, end) = ((u > 0.) == above, (v > 0.) == above);
        if start {
            output.push(a);
        }
        if start != end {
            output.push(a.lerp(b, u / (u - v)));
        }
    }
    output
}

fn oriented(ring: &[Point], outer: bool) -> Vec<[f64; 2]> {
    let mut points = ring.iter().map(|p| p.to_array()).collect::<Vec<_>>();
    if (signed_area(ring) > 0.) != outer {
        points.reverse();
    }
    points
}

impl ThroughCuts {
    pub(super) fn add_shafts(&mut self, l: &Level, source: &Level, count: &mut usize) {
        for i in source.items.iter().filter(|i| i.shaft.is_some()) {
            let bottom = source.elevation + i.elevation - l.elevation;
            let top = bottom + i.height;
            if top < -l.storey.slab {
                continue;
            }
            let Some(outline) = i.shaft_outline() else {
                continue;
            };
            *count += outline.len();
            if *count > 8192 {
                self.limited = true;
                return;
            }
            let bounds = bounds(outline.iter().copied()).unwrap_or_default();
            self.shafts.entry(l.id).or_default().push(Shaft {
                item: i.id,
                outline,
                bounds,
                bottom,
                top,
                floor: bottom < 0.,
            });
        }
    }
    fn shafts(&self, l: &Level) -> &[Shaft] {
        self.shafts.get(&l.id).map_or(&[], Vec::as_slice)
    }
    pub fn room_area(&self, l: &Level, r: &Room) -> f64 {
        if self.has_shafts(l) {
            self.plates(l, r, false, &[]).iter().map(Region::area).sum()
        } else {
            r.area()
        }
    }
    pub fn level_area(&self, l: &Level) -> f64 {
        if self.has_shafts(l) {
            l.rooms
                .iter()
                .filter(|r| !r.floor_hidden && !r.outdoor)
                .fold(0., |total, r| total + self.room_area(l, r))
        } else {
            l.area()
        }
    }
    pub fn has_shafts(&self, l: &Level) -> bool {
        self.shafts(l).iter().any(|s| s.floor)
    }
    pub(crate) fn shaft_openings(&self, l: &Level) -> impl Iterator<Item = &[Point]> {
        self.shaft_rings(l).map(|(_, ring)| ring)
    }
    pub(crate) fn shaft_rings(&self, l: &Level) -> impl Iterator<Item = (Id, &[Point])> {
        let visible = !l.layers[0].hidden;
        self.shafts(l)
            .iter()
            .filter(move |s| visible && s.floor)
            .map(|s| (s.item, s.outline.as_slice()))
    }
    pub fn clearance(
        &self,
        l: &Level,
        level: usize,
        item: &Item,
        links: &[Stairway],
    ) -> Vec<String> {
        let mut issues = crate::clearance(l, level, item, links);
        if item.elevation < 65.
            && self.shaft_openings(l).any(|ring| {
                inside(item.pos, ring)
                    || edges(ring).any(|(a, b)| {
                        item.intersects_rect(&rectangle(
                            (a + b) * 0.5,
                            pt(a.distance(b), JOIN),
                            (b - a).to_angle(),
                        ))
                    })
            })
        {
            issues.insert(0, "Crosses a floor cutout".into());
        }
        issues
    }
    pub fn over_shaft(&self, l: &Level, p: Point, radius: f64) -> bool {
        self.over_shaft_except(l, p, radius, |_| false)
    }
    pub(crate) fn over_shaft_except(
        &self,
        l: &Level,
        p: Point,
        radius: f64,
        skip: impl Fn(Id) -> bool,
    ) -> bool {
        self.shaft_rings(l)
            .filter(|(id, _)| !skip(*id))
            .any(|(_, ring)| {
                inside(p, ring) || edges(ring).any(|(a, b)| segment_projection(p, a, b).1 < radius)
            })
    }
    /// Return zero or more disjoint surfaces, each with its own inner loops.
    /// The editable room boundary and authored holes never change.
    pub fn plates(&self, l: &Level, r: &Room, ceiling: bool, links: &[Stairway]) -> Vec<Region> {
        let mut holes = r.voids.clone();
        holes.extend(
            links
                .iter()
                .filter(|s| !s.measured())
                .filter(|s| {
                    if ceiling {
                        s.bottom_room == r.id
                    } else {
                        s.top_room == r.id
                    }
                })
                .map(|s| s.outline.clone()),
        );
        let mut cuts = vec![];
        if !self.shafts(l).is_empty() {
            let (lo, hi) = bounds(r.points.iter().copied()).unwrap_or_default();
            let height = r.ceiling_line(l);
            for s in self.shafts(l) {
                if s.bounds.0.cmpge(hi).any() || s.bounds.1.cmple(lo).any() {
                    continue;
                }
                let ring = if ceiling {
                    let points = clip(s.outline.clone(), &height, s.bottom, true);
                    clip(points, &height, s.top, false)
                } else if s.floor {
                    s.outline.clone()
                } else {
                    continue;
                };
                if ring.len() >= 3 && signed_area(&ring).abs() > 1e-6 {
                    cuts.push(oriented(&ring, true));
                }
            }
        }
        if cuts.is_empty() {
            return vec![Region {
                outer: r.points.clone(),
                holes,
            }];
        }
        let mut room = vec![oriented(&r.points, true)];
        room.extend(holes.iter().map(|h| oriented(h, false)));
        // Union coincident cuts with non-zero winding. Even/odd would
        // incorrectly restore the floor where two tall pieces overlap.
        difference(&room, &cuts)
    }
}

impl Level {
    /// A terrace may be drawn as a large ring enclosing a house. A room
    /// inside that ring provides a real floor, including in walk mode.
    pub(crate) fn uncovered_voids(&self) -> Vec<Region> {
        let openings: Vec<_> = self.voids().map(|ring| oriented(ring, true)).collect();
        if openings.is_empty() {
            return vec![];
        }
        let mut slabs = vec![];
        for r in self.rooms.iter().filter(|r| !r.floor_hidden) {
            slabs.push(oriented(&r.points, true));
            slabs.extend(r.voids.iter().map(|ring| oriented(ring, false)));
        }
        difference(&openings, &slabs)
    }
}

fn difference(room: &Vec<Vec<[f64; 2]>>, cuts: &Vec<Vec<[f64; 2]>>) -> Vec<Region> {
    room.overlay_as::<i64>(cuts, OverlayRule::Difference, FillRule::NonZero)
        .into_iter()
        .filter_map(|shape| {
            let mut rings = shape
                .into_iter()
                .map(|ring| ring.into_iter().map(Point::from_array).collect::<Vec<_>>());
            let outer = rings.next()?;
            Some(Region {
                outer,
                holes: rings.collect(),
            })
        })
        .collect()
}
