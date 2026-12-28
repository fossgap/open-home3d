//! Occupied plan regions used for picking, placement, visits and drawings.
//! Keep the bounding rectangle for dimension handles and image mapping.
use crate::*;
mod clearance;
mod contact;
mod terrain;
pub use terrain::HeightField;
const CLEAR: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pad {
    pub center: Point,
    pub axis: Point,
    pub half: Point,
    pub ellipse: bool,
}
impl Pad {
    pub fn rect(points: &[Point; 4]) -> Self {
        let u = (points[1] - points[0]) * 0.5;
        let v = (points[3] - points[0]) * 0.5;
        Self {
            center: (points[0] + points[2]) * 0.5,
            axis: u.normalize_or_zero(),
            half: pt(u.length(), v.length()),
            ellipse: false,
        }
    }
    pub fn corners(self) -> [Point; 4] {
        let (x, y) = (self.axis * self.half.x, self.axis.perp() * self.half.y);
        [-x - y, x - y, x + y, -x + y].map(|d| self.center + d)
    }
    fn local_vector(self, v: Point) -> Point {
        pt(v.dot(self.axis), v.dot(self.axis.perp()))
    }
    fn local(self, p: Point) -> Point {
        self.local_vector(p - self.center)
    }

    pub fn contains(self, p: Point) -> bool {
        let v = self.local(p);
        if self.ellipse {
            (v / self.half).length_squared() <= 1. + 1e-12
        } else {
            (v.abs() - self.half).max_element() <= 1e-8
        }
    }

    pub fn blocks(self, p: Point, radius: f64) -> bool {
        let v = self.local(p);
        if self.ellipse {
            contact::ellipse(v.x, v.y, self.half.x, self.half.y, radius)
        } else {
            (v.abs() - self.half).max(Point::ZERO).length_squared() < radius * radius
        }
    }

    fn meets_box(self, other: Self) -> bool {
        if !self.ellipse {
            let radius = |p: Self, dir: Point| {
                p.half.x * p.axis.dot(dir).abs() + p.half.y * p.axis.perp().dot(dir).abs()
            };
            let delta = self.center - other.center;
            return [self.axis, self.axis.perp(), other.axis, other.axis.perp()]
                .into_iter()
                .all(|axis| {
                    delta.dot(axis).abs() + CLEAR < radius(self, axis) + radius(other, axis)
                });
        }
        // Normalize to a unit disc. An edge entering it or the centre inside
        // the transformed quadrilateral is sufficient for an intersection.
        if other.contains(self.center) {
            return true;
        }
        let corners = other
            .corners()
            .map(|p| self.local(p) / (self.half - Point::splat(CLEAR)));
        edges(&corners).any(|(a, b)| segment_projection(Point::ZERO, a, b).1 < 1.)
    }

    fn meets_ellipse(self, other: Self) -> bool {
        if self.half.x == self.half.y {
            return other.blocks(self.center, self.half.x - CLEAR);
        }
        if other.half.x == other.half.y {
            return self.blocks(other.center, other.half.x - CLEAR);
        }
        // In the first ellipse's unit coordinates the second ellipse can be
        // rotated again. The two eigenvalues of its 2x2 covariance give the
        // squared radii, even when both pieces were independently resized.
        let u = self.local_vector(other.axis) * other.half.x / self.half;
        let v = self.local_vector(other.axis.perp()) * other.half.y / self.half;
        let center = self.local(other.center) / self.half;
        let q = u * u + v * v;
        let cross = u.x * u.y + v.x * v.y;
        let major = ((q.x + q.y + (q.x - q.y).hypot(2. * cross)) * 0.5).sqrt();
        let minor = u.perp_dot(v).abs() / major;
        let axis = if q.x >= q.y {
            pt(major * major - q.y, cross)
        } else {
            pt(cross, major * major - q.x)
        };
        let axis = axis.try_normalize().unwrap_or(Point::X);
        contact::ellipse(
            center.dot(axis),
            center.dot(axis.perp()),
            major,
            minor,
            1. - CLEAR / self.half.max_element(),
        )
    }

    pub fn intersects(self, other: Self) -> bool {
        let reach = self.half.element_sum() + other.half.element_sum();
        if self.center.distance_squared(other.center) > reach * reach {
            return false;
        }
        match (self.ellipse, other.ellipse) {
            (true, true) => self.meets_ellipse(other),
            (_, false) => self.meets_box(other),
            (false, true) => other.meets_box(self),
        }
    }
}

/// Normalized dimensions of the return on a corner unit. The front opening
/// is intentionally empty. Coordinates have the same orientation as the mesh.
#[derive(Clone, Copy)]
struct Return {
    back: f64,
    left: f64,
    right: f64,
}
impl Item {
    fn corner(&self) -> Option<Return> {
        match self.kind.as_str() {
            "corner-sofa" => Some(Return {
                back: 0.56,
                left: 0.14,
                right: 0.42,
            }),
            "corner-desk" => Some(Return {
                back: 0.576,
                left: -0.5,
                right: -0.124,
            }),
            "corner-unit" => Some(Return {
                back: 0.64,
                left: -0.5,
                right: 0.14,
            }),
            _ => None,
        }
    }
    fn round(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "round"
                | "tulip"
                | "oval"
                | "bistro"
                | "side-table"
                | "pouf"
                | "circle-rug"
                | "stool"
                | "plant"
                | "pot"
                | "cactus"
                | "fig"
                | "snake-plant"
                | "hanging-plant"
                | "tree"
                | "lamp"
                | "light"
                | "pendant"
                | "globe"
                | "flush"
                | "vase"
                | "bouquet"
                | "pillar"
                | "firepit"
                | "parasol"
        )
    }

    pub(crate) fn pads(&self) -> impl Iterator<Item = Pad> {
        let axis = Point::from_angle(self.angle.to_radians());
        let size = pt(self.width, self.depth);
        let pad = |cx: f64, cy: f64, w: f64, d: f64, ellipse: bool| {
            let p = pt(cx, cy) * size;
            Some(Pad {
                center: self.pos + axis * p.x + axis.perp() * p.y,
                axis,
                half: pt(w, d) * size * 0.5,
                ellipse,
            })
        };
        let mut extra = vec![];
        let result = if let Some(r) = self.corner() {
            [
                pad(0., (r.back - 1.) * 0.5, 1., r.back, false),
                pad(
                    (r.left + r.right) * 0.5,
                    r.back * 0.5,
                    r.right - r.left,
                    1. - r.back,
                    false,
                ),
                None,
            ]
        } else if self.kind == "stairs" && self.stair_options().layout.spiral() {
            extra =
                crate::stairs::StairPath::new(self).rectangles(self.pos, self.angle.to_radians());
            [None; 3]
        } else if self.kind == "stairs" && self.stair_options().layout.quarter() {
            let mut out = [None; 3];
            let path = crate::stairs::StairPath::new(self);
            for (dst, rect) in out
                .iter_mut()
                .zip(path.rectangles(self.pos, self.angle.to_radians()))
            {
                *dst = Some(Pad::rect(&rect))
            }
            out
        } else {
            [pad(0., 0., 1., 1., self.round()), None, None]
        };
        result
            .into_iter()
            .flatten()
            .chain(extra.into_iter().map(|r| Pad::rect(&r)))
    }

    /// True outer design boundary, including the open side of L-shaped pieces.
    pub fn footprint(&self) -> Vec<Point> {
        let world =
            |p: Point| self.pos + rotate(p * pt(self.width, self.depth), self.angle.to_radians());
        if let Some(r) = self.corner() {
            let z = r.back - 0.5;
            let mut outline = vec![pt(-0.5, -0.5), pt(0.5, -0.5), pt(0.5, z)];
            if r.right < 0.5 {
                outline.push(pt(r.right, z));
            }
            outline.extend([pt(r.right, 0.5), pt(r.left, 0.5)]);
            if r.left > -0.5 {
                outline.extend([pt(r.left, z), pt(-0.5, z)]);
            }
            outline.into_iter().map(world).collect()
        } else if self.round() {
            (0..48)
                .map(|k| world(Point::from_angle(std::f64::consts::TAU * k as f64 / 48.) * 0.5))
                .collect()
        } else if self.kind == "stairs"
            && (self.stair_options().layout.quarter() || self.stair_options().layout.spiral())
        {
            crate::stairs::StairPath::new(self)
                .outline
                .into_iter()
                .map(|p| self.pos + rotate(p, self.angle.to_radians()))
                .collect()
        } else {
            self.points().to_vec()
        }
    }

    pub fn intersects_rect(&self, rect: &[Point; 4]) -> bool {
        let other = Pad::rect(rect);
        self.pads().any(|pad| pad.intersects(other))
    }
    pub fn overlaps_item(&self, other: &Self) -> bool {
        let reach = (self.width + self.depth + other.width + other.depth) * 0.5;
        if self.pos.distance_squared(other.pos) > reach * reach {
            return false;
        }
        self.pads().any(|a| other.pads().any(|b| a.intersects(b)))
    }
    pub(crate) fn blocks_at(&self, p: Point, radius: f64, feet: f64, overhead: f64) -> bool {
        let reach = (self.width + self.depth) * 0.5 + radius;
        let top_limit = feet + overhead;
        (self.mount.is_some() || self.pos.distance_squared(p) <= reach * reach)
            && self.elevation < top_limit
            && self.volumes_below(top_limit).any(|(pad, base, top)| {
                base < top_limit && top >= feet + 65. && pad.blocks(p, radius)
            })
    }
}

impl Item {
    /// Every point of an object must have support. For a concave desktop,
    /// checking only the centre or corners can bridge its inner notch.
    pub(crate) fn within_worktop(&self, object: &Item) -> bool {
        let edges = object.footprint();
        if self.kind == "picnic" {
            return edges.iter().all(|&q| {
                let p = self.local(q).abs();
                p.x <= self.width * 0.5 + 0.001 && p.y <= self.depth * 0.253 + 0.001
            });
        }
        if !edges.iter().all(|&p| self.contains(p)) {
            return false;
        }
        if let Some(r) = self.corner() {
            for (a, b) in [(-0.5, r.left), (r.right, 0.5)] {
                if b - a > 0. {
                    let center = pt((a + b) * 0.5 * self.width, r.back * 0.5 * self.depth);
                    let size = pt((b - a) * self.width, (1. - r.back) * self.depth);
                    let angle = self.angle.to_radians();
                    if object.intersects_rect(&rectangle(
                        self.pos + rotate(center, angle),
                        size,
                        angle,
                    )) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Check actual occupied regions against the room boundary. A wall
    /// returning through a concave room can cross between four clear corners.
    pub(crate) fn fits_room(&self, room: &Room) -> bool {
        (!room.floor_hidden || self.overhead())
            && self.pads().all(|pad| {
                if !room.contains(pad.center) {
                    return false;
                }
                if pad.ellipse {
                    room.edges().all(|(a, b)| {
                        let normalized = |p| pad.local(p) / pad.half;
                        segment_projection(Point::ZERO, normalized(a), normalized(b)).1 >= 1.
                    })
                } else {
                    pad.corners().into_iter().all(|p| room.contains(p))
                        && !room.edges().any(|(a, b)| {
                            let edge = Pad {
                                center: (a + b) * 0.5,
                                axis: (b - a).normalize_or_zero(),
                                half: pt(a.distance(b) * 0.5, 0.),
                                ellipse: false,
                            };
                            pad.intersects(edge)
                        })
                }
            })
    }

    pub(crate) fn touches_wall(&self, w: &Wall, cuts: &ThroughCuts) -> bool {
        if self.recessed_in(w)
            || self.elevation >= w.height.max(w.end_height) - CLEAR
            || w.project(self.pos).1 > self.width.hypot(self.depth) * 0.5 + w.thickness
        {
            return false;
        }
        let cells = cuts.cells(w);
        self.solids().any(|(pad, low, top)| {
            w.solid_pads(low, top, cells.iter().copied())
                .any(|p| pad.intersects(p))
        })
    }

    pub(crate) fn frame_pads(&self, sill: f64, clearance: f64) -> Vec<Pad> {
        let Some(mount) = self.mount.as_ref() else {
            return vec![];
        };
        let direction = Point::from_angle(self.angle.to_radians());
        let delta = direction * (self.width * 0.5);
        let mut wall = Wall::new(0, self.pos - delta, self.pos + delta);
        wall.thickness = self.depth * mount.thickness;
        let Ok(mut o) = Opening::from_piece(self, self.width * 0.5, false) else {
            return vec![];
        };
        o.sill = sill;
        if o.original().is_some() {
            o.alignment = Some(FrameAlignment {
                along: 0.,
                normal: 0.,
                yaw: 0.,
            });
        }
        o.barriers_below(&wall, clearance)
            .into_iter()
            .map(|[a, b]| Pad::beam(a, b, 38.))
            .collect()
    }
    pub(crate) fn visitor_pads(&self) -> impl Iterator<Item = Pad> + '_ {
        self.visitor_volumes()
            .filter(|&(_, base, _)| base < 1850.)
            .map(|(pad, _, _)| pad)
    }
    pub(crate) fn visitor_volumes(&self) -> impl Iterator<Item = (Pad, f64, f64)> + '_ {
        self.volumes_below(1850.)
    }
    fn volumes_below(&self, clearance: f64) -> impl Iterator<Item = (Pad, f64, f64)> + '_ {
        let panels = self.mount.is_some().then(|| {
            self.frame_pads(
                self.elevation,
                clearance - OVERHEAD_CLEARANCE + DOOR_CLEARANCE,
            )
        });
        let low_balcony = self.kind == "balcony" && self.elevation <= 35.;
        let walkable = self.walkable_at(clearance);
        let field = if !walkable || (self.kind == "roof" && self.elevation < clearance) {
            self.relief_field()
        } else {
            None
        };
        let pieces =
            (panels.is_none() && !low_balcony && !walkable && field.is_none()).then(|| self.pads());
        let rails = low_balcony.then(|| {
            let angle = self.angle.to_radians();
            self.balcony_edges().map(move |[a, b]| {
                Pad::beam(
                    self.pos + rotate(a, angle),
                    self.pos + rotate(b, angle),
                    48.,
                )
            })
        });
        pieces
            .into_iter()
            .flatten()
            .chain(rails.into_iter().flatten())
            .chain(panels.into_iter().flatten())
            .map(|p| (p, self.elevation, self.elevation + self.height))
            .chain(
                field
                    .into_iter()
                    .flat_map(|m| m.pads(self))
                    .filter(|(_, _, top)| *top >= 65.),
            )
    }
}

impl Pad {
    pub(crate) fn beam(a: Point, b: Point, width: f64) -> Self {
        Self {
            center: (a + b) * 0.5,
            axis: (b - a).try_normalize().unwrap_or(Point::X),
            half: pt(a.distance(b) * 0.5, width * 0.5),
            ellipse: false,
        }
    }
}

impl Wall {
    fn solid_pads<'a>(
        &'a self,
        bottom: f64,
        top: f64,
        cells: impl IntoIterator<Item = scene::Cell> + 'a,
    ) -> impl Iterator<Item = Pad> + 'a {
        cells.into_iter().filter_map(move |mut cell| {
            let (a, b, _) = scene::wall_span(self, &mut cell);
            // Clip each solid strip at the object's bottom and top. This also
            // covers sloping walls and non-rectangular sills or lintels.
            let (mut lo, mut hi) = (0_f64, 1_f64);
            for (a, b) in [
                (cell.top[0] - bottom, cell.top[1] - bottom),
                (top - cell.bottom, top - cell.end_bottom),
            ] {
                if a.max(b) <= CLEAR {
                    return None;
                }
                if a.min(b) <= CLEAR {
                    let t = (CLEAR - a) / (b - a);
                    if a < b {
                        lo = lo.max(t)
                    } else {
                        hi = hi.min(t)
                    }
                }
            }
            (lo < hi).then(|| Pad::beam(a.lerp(b, lo), a.lerp(b, hi), self.thickness))
        })
    }

    pub(crate) fn may_reach(&self, p: Point, radius: f64) -> bool {
        let d = self.project(p).1;
        d < radius + self.thickness
            || self
                .openings
                .iter()
                .any(|o| o.original().is_some() || d < self.thickness + o.width + radius + 60.)
    }

    pub(crate) fn visitor_pads<'a>(
        &'a self,
        cuts: &ThroughCuts,
    ) -> impl Iterator<Item = Pad> + use<'a> {
        self.pads_below(cuts, 1800.)
    }
    pub(crate) fn pads_below<'a>(
        &'a self,
        cuts: &ThroughCuts,
        clearance: f64,
    ) -> impl Iterator<Item = Pad> + use<'a> {
        let panels = self
            .openings
            .iter()
            .flat_map(move |o| o.barriers_below(self, clearance))
            .map(|[a, b]| Pad::beam(a, b, 38.));
        panels.chain(self.solid_pads(35., clearance, cuts.cells(self)))
    }
}

impl Level {
    pub(crate) fn voids(&self) -> impl Iterator<Item = &[Point]> {
        self.rooms
            .iter()
            .filter(|r| !r.floor_hidden && !self.layers[0].hidden)
            .flat_map(|r| r.voids.iter().map(Vec::as_slice))
    }
}

impl ThroughCuts {
    pub(crate) fn over_void(&self, l: &Level, p: Point, radius: f64) -> bool {
        self.voids(l).iter().any(|region| {
            let mut probe = contact::Void::default();
            for (a, b) in region.rings().flat_map(edges) {
                probe.edge(p.to_array(), a.to_array(), b.to_array(), radius);
            }
            probe.blocks()
        })
    }
}
impl Level {
    pub(crate) fn visitor_pads<'a>(
        &'a self,
        cuts: &'a ThroughCuts,
    ) -> impl Iterator<Item = Pad> + 'a {
        let walls = self
            .walls
            .iter()
            .filter(|_| !self.layers[0].hidden)
            .flat_map(move |w| w.visitor_pads(cuts));
        let items = self
            .items
            .iter()
            .filter(|_| !self.layers[1].hidden)
            .flat_map(Item::visitor_pads);
        walls.chain(items).chain(cuts.spanning(self.id))
    }
}
