use crate::{Joinery, Point, Result, catalog, geometry::*, pt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
mod appearance;
mod baseboard;
mod horizon;
mod lettering;
mod services;
mod tiles;
mod visibility;
pub use appearance::{MapChannel, Optics, SurfaceMaps, TextureMapping};
pub use baseboard::{Baseboard, Baseboards};
pub use horizon::{Horizon, Landscape};
pub use lettering::{LabelAlign, LabelFont, LabelStyle};
pub use services::{Connection, Service, ServiceMark, dashes};
use std::sync::Arc;

pub const FORMAT: u32 = 2;
pub const THICKNESS: f64 = 120.0;
pub const HEIGHT: f64 = 2650.0;
pub type Id = u64;
pub type Paint = [u8; 3];
pub const PLASTER: Paint = [233, 230, 220];
pub const OAK: Paint = [209, 177, 137];

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    #[default]
    Matte,
    Oak,
    Tile,
    Linen,
    Metal,
    Gloss,
    Stone,
    Walnut,
    Bamboo,
    Herringbone,
    Parquet,
    Brick,
    Terrazzo,
    Marble,
    Slate,
    Concrete,
    Carpet,
    Velvet,
    Leather,
    Cork,
    Rattan,
    Steel,
    Brass,
    Copper,
    Plaster,
    Mosaic,
    Subway,
    Shingle,
    Wallpaper,
}
impl Finish {
    pub const ALL: [Self; 29] = [
        Self::Matte,
        Self::Oak,
        Self::Tile,
        Self::Linen,
        Self::Metal,
        Self::Gloss,
        Self::Stone,
        Self::Walnut,
        Self::Bamboo,
        Self::Herringbone,
        Self::Parquet,
        Self::Brick,
        Self::Terrazzo,
        Self::Marble,
        Self::Slate,
        Self::Concrete,
        Self::Carpet,
        Self::Velvet,
        Self::Leather,
        Self::Cork,
        Self::Rattan,
        Self::Steel,
        Self::Brass,
        Self::Copper,
        Self::Plaster,
        Self::Mosaic,
        Self::Subway,
        Self::Shingle,
        Self::Wallpaper,
    ];
    pub fn metallic(self) -> f32 {
        match self {
            Self::Metal => 0.45,
            Self::Steel => 0.78,
            Self::Brass | Self::Copper => 0.83,
            _ => 0.,
        }
    }
    pub fn roughness(self) -> f32 {
        use Finish::*;
        match self {
            Metal => 0.23,
            Gloss => 0.15,
            Tile => 0.32,
            Steel => 0.31,
            Brass | Copper => 0.24,
            Marble => 0.19,
            Terrazzo | Subway | Mosaic => 0.29,
            Slate | Leather => 0.46,
            Oak => 0.43,
            Walnut | Herringbone | Parquet | Bamboo => 0.4,
            Linen | Velvet | Carpet | Cork => 0.92,
            Brick | Concrete | Plaster | Shingle => 0.84,
            _ => 0.68,
        }
    }
    pub fn reflection(self) -> f32 {
        use Finish::*;
        match self {
            Metal => 0.36,
            Gloss => 0.22,
            Tile => 0.13,
            Steel => 0.42,
            Brass | Copper => 0.39,
            Marble => 0.18,
            Terrazzo | Subway | Mosaic => 0.12,
            Slate | Leather => 0.05,
            Oak => 0.052,
            Walnut | Herringbone | Parquet | Bamboo => 0.045,
            _ => 0.,
        }
    }
    pub fn timber(self) -> bool {
        matches!(
            self,
            Self::Oak | Self::Walnut | Self::Bamboo | Self::Herringbone | Self::Parquet
        )
    }
    pub fn textured(self) -> bool {
        !matches!(self, Self::Matte | Self::Metal | Self::Gloss)
    }
    /// Number of pieces across the width and depth of one repeat.
    pub fn tiles(self) -> Option<[u32; 2]> {
        match self {
            Self::Tile | Self::Terrazzo | Self::Marble => Some([2, 2]),
            Self::Mosaic => Some([16, 16]),
            Self::Subway => Some([4, 8]),
            Self::Slate => Some([2, 4]),
            Self::Brick => Some([4, 12]),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Matte => "Matte",
            Self::Oak => "Oak",
            Self::Tile => "Tile",
            Self::Linen => "Linen",
            Self::Metal => "Metal",
            Self::Gloss => "Gloss",
            Self::Stone => "Stone",
            Self::Walnut => "Walnut",
            Self::Bamboo => "Bamboo",
            Self::Herringbone => "Herringbone",
            Self::Parquet => "Parquet",
            Self::Brick => "Brick",
            Self::Terrazzo => "Terrazzo",
            Self::Marble => "Marble",
            Self::Slate => "Slate",
            Self::Concrete => "Concrete",
            Self::Carpet => "Carpet",
            Self::Velvet => "Velvet",
            Self::Leather => "Leather",
            Self::Cork => "Cork",
            Self::Rattan => "Rattan",
            Self::Steel => "Steel",
            Self::Brass => "Brass",
            Self::Copper => "Copper",
            Self::Plaster => "Plaster",
            Self::Mosaic => "Mosaic",
            Self::Subway => "Subway",
            Self::Shingle => "Shingle",
            Self::Wallpaper => "Wallpaper",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Swatch {
    pub name: String,
    #[serde(default)]
    pub category: String,
    pub surface: Surface,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub color: Paint,
    pub finish: Finish,
    /// An optional purchasing reference. Never a source of network requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<Box<crate::ProductRef>>,
    /// Measured staggered boards, distinct from a generic wood texture.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub planks: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    /// Additional registered textures sharing the same UV coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maps: Option<Box<SurfaceMaps>>,
    /// Physical width and height in mm of one texture tile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mapping: Option<TextureMapping>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optics: Option<Optics>,
}
impl Surface {
    pub fn new(color: Paint, finish: Finish) -> Self {
        Self {
            color,
            finish,
            product: None,
            planks: false,
            texture: None,
            maps: None,
            repeat: None,
            mapping: None,
            optics: None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub media: String,
    pub source: String,
    pub license: String,
    pub credit: String,
    #[serde(skip)]
    pub bytes: Arc<Vec<u8>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Door,
    Window,
    Passage,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub id: Id,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    pub kind: OpeningKind,
    pub offset: f64,
    pub width: f64,
    pub sill: f64,
    pub height: f64,
    pub flip: bool,
    #[serde(default, skip_serializing_if = "Joinery::standard")]
    pub joinery: Joinery,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<Surface>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Box<Item>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<crate::FrameAlignment>,
}
impl Opening {
    pub fn new(id: Id, kind: OpeningKind, offset: f64) -> Self {
        let (width, sill, height) = match kind {
            OpeningKind::Window => (1500., 850., 1400.),
            OpeningKind::Door => (900., 0., 2100.),
            OpeningKind::Passage => (1200., 0., 2300.),
        };
        Self {
            id,
            hidden: false,
            kind,
            offset,
            width,
            sill,
            height,
            flip: false,
            joinery: Joinery::default(),
            finish: None,
            source: None,
            alignment: None,
        }
    }
    pub fn range(&self) -> (f64, f64) {
        (self.offset - self.width / 2., self.offset + self.width / 2.)
    }
}
/// As seen from the start of the wall looking toward its end on the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallSide {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub id: Id,
    /// Fitted joinery stands on an existing floor. It has a real frame
    /// and leaves but does not partition the room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fitted_front: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    pub a: Point,
    pub b: Point,
    pub thickness: f64,
    pub height: f64,
    pub end_height: f64,
    /// Fraction of a half-thickness added to each end. Derived when
    /// detecting room joints. None keeps the ordinary square end caps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_overlap: Option<[f64; 2]>,
    /// Signed circular sweep in degrees, zero for a straight segment.
    pub arc: f64,
    pub surface: Surface,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Surface>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<Surface>,
    #[serde(default, skip_serializing_if = "Baseboards::standard")]
    pub baseboards: Box<Baseboards>,
    pub openings: Vec<Opening>,
    pub locked: bool,
}
impl Wall {
    pub fn new(id: Id, a: Point, b: Point) -> Self {
        Self {
            id,
            fitted_front: false,
            hidden: false,
            a,
            b,
            thickness: THICKNESS,
            height: HEIGHT,
            end_height: HEIGHT,
            end_overlap: None,
            arc: 0.,
            surface: Surface::new(PLASTER, Finish::Matte),
            left: None,
            right: None,
            baseboards: Box::default(),
            openings: vec![],
            locked: false,
        }
    }
    pub fn caps(&self) -> [f64; 2] {
        self.end_overlap.unwrap_or([1.; 2])
    }
    /// A zero-volume boundary separates areas of an open-plan floor.
    pub fn divider(&self) -> bool {
        self.thickness <= 5.
            && self.openings.iter().any(|o| {
                o.kind == OpeningKind::Passage
                    && o.width >= self.length() - 0.001
                    && o.height >= self.height.max(self.end_height) - 0.001
                    && o.sill == 0.
            })
    }
    pub fn face(&self, side: WallSide) -> &Surface {
        self.override_for(side).unwrap_or(&self.surface)
    }
    pub fn override_for(&self, side: WallSide) -> Option<&Surface> {
        match side {
            WallSide::Left => self.left.as_ref(),
            WallSide::Right => self.right.as_ref(),
        }
    }
    pub fn set_face(&mut self, side: WallSide, surface: Option<Surface>) {
        match side {
            WallSide::Left => self.left = surface,
            WallSide::Right => self.right = surface,
        }
    }
    pub fn surfaces(&self) -> impl Iterator<Item = &Surface> {
        std::iter::once(&self.surface)
            .chain(&self.left)
            .chain(&self.right)
            .chain(self.baseboards.surfaces())
            .chain(self.openings.iter().filter_map(|o| o.finish.as_ref()))
    }
    pub fn room_side(&self, r: &Room) -> WallSide {
        // A concave room's centroid can be outside the room. Sample the wall
        // face itself using the closest edge midpoint of the inset outline.
        let mut closest = (f64::INFINITY, r.center(), self.length() / 2.);
        for (a, b) in edges(&r.points) {
            let at = (a + b) * 0.5;
            let (s, d) = self.project(at);
            let error = (d - self.thickness / 2.).abs();
            if error < closest.0 {
                closest = (error, at, s);
            }
            if error < 0.01 {
                break;
            }
        }
        let (_, point, s) = closest;
        let tangent = self.point(s + 0.5) - self.point(s - 0.5);
        if tangent.perp_dot(point - self.point(s)) > 0. {
            WallSide::Right
        } else {
            WallSide::Left
        }
    }
    pub fn length(&self) -> f64 {
        let sweep = self.arc.to_radians().abs();
        self.a.distance(self.b)
            * if sweep < 1e-7 {
                1.
            } else {
                sweep / (2. * (sweep / 2.).sin())
            }
    }
    pub fn point(&self, offset: f64) -> Point {
        let t = offset / self.length().max(1e-9);
        if self.arc.abs() < 1e-5 {
            return self.a.lerp(self.b, t);
        }
        let rad = self.arc.to_radians();
        let center = (self.a + self.b) * 0.5 + (self.b - self.a).perp() / (2. * (rad / 2.).tan());
        center + rotate(self.a - center, t * rad)
    }
    pub fn height_at(&self, s: f64) -> f64 {
        self.height + (self.end_height - self.height) * (s / self.length().max(1e-9)).clamp(0., 1.)
    }
    pub fn steps(&self) -> usize {
        (self.arc.abs() / 6.).ceil().clamp(1., 60.) as usize
    }
    pub fn spans(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let n = self.steps();
        let step = self.length() / n as f64;
        (0..n).map(move |i| {
            (
                self.point(i as f64 * step),
                self.point((i + 1) as f64 * step),
            )
        })
    }
    /// Intervals on a straight wall occupied by the thickness of another
    /// partition. A crossing or a T-joint cannot serve as a free jamb.
    pub(crate) fn junctions(&self, walls: &[Wall]) -> Vec<(f64, f64)> {
        let mut occupied = Vec::new();
        let n = self.length();
        let axis = (self.b - self.a).normalize();
        for other in walls.iter().filter(|w| w.id != self.id && !w.divider()) {
            let dir = (other.b - other.a).normalize();
            let cross = axis.perp_dot(dir);
            if cross.abs() < 0.1 {
                continue;
            }
            let s = (other.a - self.a).perp_dot(dir) / cross;
            let t = (other.a - self.a).perp_dot(axis) / cross;
            if !(-JOIN..=n + JOIN).contains(&s) || !(-JOIN..=other.length() + JOIN).contains(&t) {
                continue;
            }
            let half = other.thickness * 0.5 / cross.abs();
            occupied.push(((s - half).max(0.), (s + half).min(n)));
        }
        occupied
    }
    pub fn project(&self, p: Point) -> (f64, f64) {
        let n = self.steps() as f64;
        self.spans()
            .enumerate()
            .map(|(i, (a, b))| {
                let (t, d) = segment_projection(p, a, b);
                ((i as f64 + t) / n * self.length(), d)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0., f64::INFINITY))
    }
    pub fn validate(&self) -> Result<()> {
        if !valid(self.a)
            || !valid(self.b)
            || !(10.0..=1_000_000.).contains(&self.length())
            || !(5.0..=5000.).contains(&self.thickness)
            || self
                .end_overlap
                .is_some_and(|ends| ends.iter().any(|v| !(0.0..=1.0).contains(v)))
            || !self.baseboards.valid()
            || self.arc.abs() > 350.
            || !self.arc.is_finite()
            || self.height.max(self.end_height) < 10.
            || [self.height, self.end_height]
                .iter()
                .any(|h| !(0.0..=50000.).contains(h))
        {
            return Err(format!(
                "Wall {} needs a valid length, height and thickness",
                self.id
            ));
        }
        if self.openings.len() > 512 {
            return Err("Use up to 512 openings per wall".into());
        }
        for (i, o) in self.openings.iter().enumerate() {
            let (l, r) = o.range();
            if !o.joinery.valid(o.kind)
                || (o.joinery.fixed_lower > 0.
                    && !(50.0..=o.height - 50.).contains(&o.joinery.fixed_lower))
                || (o.joinery.original && o.original().is_none())
                || o.alignment
                    .is_some_and(|a| o.source.is_none() || !a.valid())
                || o.source.as_ref().is_some_and(|s| {
                    s.mount.is_none()
                        || s.id != 0
                        || s.model.is_none()
                        || s.group.is_some()
                        || o.mount()
                            .is_some_and(|m| self.thickness / m.thickness > 100_000.)
                })
            {
                return Err(format!(
                    "Invalid frame, panel or price for opening {}",
                    o.id
                ));
            }
            if !o.offset.is_finite()
                || !(10.0..=self.length()).contains(&o.width)
                || l < -0.001
                || r > self.length() + 0.001
                || !(0.0..=50000.).contains(&o.sill)
                || !(10.0..=50000.).contains(&o.height)
                || o.sill + o.height > self.height_at(l).min(self.height_at(r)) + 0.001
            {
                return Err(format!(
                    "{:?} {} would no longer fit wall {}",
                    o.kind, o.id, self.id
                ));
            }
            if self.openings[..i].iter().any(|b| {
                let (lo, hi) = b.range();
                // A fanlight can share a jamb with the door below it.
                // Sub-micron differences occur on imported frame edges.
                l < hi - 0.001
                    && r > lo + 0.001
                    && o.sill < b.sill + b.height - 0.001
                    && b.sill < o.sill + o.height - 0.001
            }) {
                return Err(format!("Two openings overlap on wall {}", self.id));
            }
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub id: Id,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    pub name: String,
    pub points: Vec<Point>,
    /// Inner contours in the same world frame as the outside edge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voids: Vec<Vec<Point>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub floor_hidden: bool,
    /// Terraces and balconies are real walkable floors, counted separately
    /// from the inside floor area. They still contribute material quantities.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outdoor: bool,
    /// Empty for manually drawn floor polygons.
    pub boundary: Vec<Id>,
    /// Room-side paint on just the portion of a wall that bounds this room.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wall_finishes: BTreeMap<Id, Surface>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<crate::RoomLayout>,
    pub surface: Surface,
    #[serde(default)]
    pub ceiling: Option<Surface>,
    #[serde(default)]
    pub slope: f64,
}
impl Room {
    pub fn area(&self) -> f64 {
        (signed_area(&self.points).abs()
            - self
                .voids
                .iter()
                .map(|ring| signed_area(ring).abs())
                .sum::<f64>())
            / 1e6
    }
    pub fn center(&self) -> Point {
        polygon_center(&self.points)
    }
    pub fn new(id: Id, name: String, points: Vec<Point>) -> Self {
        Self {
            id,
            hidden: false,
            name,
            points,
            voids: vec![],
            floor_hidden: false,
            outdoor: false,
            boundary: vec![],
            wall_finishes: BTreeMap::new(),
            layouts: vec![],
            surface: Surface::new(OAK, Finish::Oak),
            ceiling: None,
            slope: 0.,
        }
    }
}
mod depth;
pub use depth::*;
mod photographs;
pub use photographs::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LampSettings {
    pub color: Paint,
    /// Percentage of the built-in lamp's normal output. Zero switches it off.
    pub power: u16,
}
impl Default for LampSettings {
    fn default() -> Self {
        Self {
            color: [255, 184, 110],
            power: 100,
        }
    }
}
/// A point source fitted to a fixture. X and Y are measured in units of
/// width and depth from the plan centre, Z in heights above its base.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bulb {
    pub offset: [f32; 3],
    pub color: Paint,
    /// Fraction of fixture width. Absent for older fixed 65 mm bulbs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f32>,
}
impl Bulb {
    pub fn valid(&self) -> bool {
        self.offset.iter().all(|n| n.abs() <= 8.)
            && self.diameter.is_none_or(|n| (0.0..=8.0).contains(&n))
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TreadSeries {
    pub enabled: bool,
    /// Walkable width relative to the shorter plan dimension.
    pub width: f64,
    /// Local X and Y from the item's centre and rise from the base, as
    /// fractions of its width, depth and height.
    pub samples: Vec<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShaftProfile {
    pub enabled: bool,
    pub outline: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub treads: Option<Box<TreadSeries>>,
}
impl Default for ShaftProfile {
    fn default() -> Self {
        Self {
            enabled: true,
            outline: vec![],
            treads: None,
        }
    }
}
/// Per-instance edits travel with the placement. Assets can stay shared even
/// when two copies have different orientations or named material overrides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelStyle {
    /// Column-major matrix in the source model's Y-up frame, before fitting.
    pub axes: [f32; 9],
    /// Registered glTF colour and physical maps. One means direct UVs,
    /// larger values are the padded atlas cell size in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_tile: Option<u16>,
    #[serde(default)]
    pub repaint: bool,
    #[serde(default)]
    pub materials: BTreeMap<String, Surface>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub diffusers: BTreeSet<String>,
    /// Three rows of an affine matrix applied in OBJ source coordinates.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub poses: BTreeMap<String, [f32; 12]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub optics: BTreeMap<String, Optics>,
}
impl Default for ModelStyle {
    fn default() -> Self {
        Self {
            axes: glam::Mat3::IDENTITY.to_cols_array(),
            map_tile: None,
            repaint: false,
            materials: BTreeMap::new(),
            hidden: BTreeSet::new(),
            diffusers: BTreeSet::new(),
            poses: BTreeMap::new(),
            optics: BTreeMap::new(),
        }
    }
}
impl ModelStyle {
    pub fn valid(&self) -> bool {
        let m = glam::Mat3::from_cols_array(&self.axes);
        m.is_finite()
            && m.determinant().abs() > 0.0001
            && self.axes.iter().all(|n| n.abs() <= 10.)
            && self
                .map_tile
                .is_none_or(|t| t == 1 || (8..=2048).contains(&t))
            && self.materials.len() <= 128
            && self.poses.len() <= 128
            && self
                .poses
                .values()
                .all(|m| m.iter().all(|v| v.abs() <= 1e7))
            && self.hidden.len() <= 128
            && self.diffusers.len() <= 128
            && self.optics.len() <= 128
            && self
                .materials
                .keys()
                .chain(&self.hidden)
                .chain(&self.diffusers)
                .chain(self.poses.keys())
                .chain(self.optics.keys())
                .all(|k| !k.is_empty() && k.len() <= 512)
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: Id,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    pub kind: String,
    pub name: String,
    pub pos: Point,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub elevation: f64,
    /// Clockwise degrees on the plan.
    pub angle: f64,
    pub surface: Surface,
    pub price: f64,
    pub locked: bool,
    pub group: Option<Id>,
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_style: Option<Box<ModelStyle>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mount: Option<Box<crate::WallMount>>,
    #[serde(default = "default_sections")]
    pub sections: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub construction: Option<Box<crate::Construction>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_mask: Option<PhotoMask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_views: Option<Box<PhotoViews>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lamp: Option<LampSettings>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bulbs: Vec<Bulb>,
    /// Normalized slab opening on an imported stair, lift or freestanding
    /// fitting. An empty outline is the complete, rotated footprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shaft: Option<ShaftProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_field: Option<std::sync::Arc<crate::HeightField>>,
}
fn default_sections() -> u8 {
    3
}
impl Item {
    pub fn asset_keys(&self) -> impl Iterator<Item = &String> {
        self.model
            .iter()
            .chain(self.surface.asset_keys())
            .chain(self.photo_views.iter().flat_map(|v| v.sources()))
            .chain(
                self.model_style
                    .iter()
                    .flat_map(|m| m.materials.values())
                    .flat_map(Surface::asset_keys),
            )
    }
    pub(crate) fn model_key(&self) -> Option<String> {
        if let Some(views) = &self.photo_views {
            return Some(format!("photos:{views:?}:{:?}", self.photo_mask));
        }
        let model = self.model.as_ref()?;
        Some(if let Some(style) = &self.model_style {
            format!("{model}:{style:?}")
        } else {
            model.clone()
        })
    }
    pub fn lighting(&self) -> Option<LampSettings> {
        matches!(
            self.kind.as_str(),
            "lamp"
                | "light"
                | "pendant"
                | "globe"
                | "chandelier"
                | "track"
                | "flush"
                | "sconce"
                | "task-lamp"
                | "tripod"
                | "arc-lamp"
                | "lantern"
        )
        .then(|| self.lamp.unwrap_or_default())
    }
    pub fn points(&self) -> [Point; 4] {
        rectangle(
            self.pos,
            pt(self.width, self.depth),
            self.angle.to_radians(),
        )
    }
    pub fn local(&self, p: Point) -> Point {
        rotate(p - self.pos, -self.angle.to_radians())
    }
    pub fn contains(&self, p: Point) -> bool {
        if self.kind == "stairs"
            && (self.stair_options().layout.quarter() || self.stair_options().layout.spiral())
        {
            return crate::stairs::StairPath::new(self)
                .profile
                .progress((self.local(p) * 0.001).to_array())
                >= 0.;
        }
        self.pads().any(|pad| pad.contains(p))
    }
    pub fn walkable(&self) -> bool {
        self.walkable_at(1850.)
    }
    pub(crate) fn walkable_at(&self, clearance: f64) -> bool {
        self.height + self.elevation < 65.
            || self.elevation >= clearance
            || (self.kind == "stairs" && self.shaft.is_none())
            || matches!(self.kind.as_str(), "roof" | "outlet" | "switch")
    }
    pub fn valid(&self) -> bool {
        valid(self.pos)
            && [self.width, self.depth, self.height]
                .iter()
                .all(|v| (0.1..=100_000.).contains(v))
            && self.angle.is_finite()
            && self.angle.abs() <= 1e6
            && (0.0..=50_000.).contains(&self.elevation)
            && (0.0..=1e10).contains(&self.price)
            && (1..=20).contains(&self.sections)
            && self
                .cabinet()
                .is_none_or(|c| c.bays.len() == self.sections as usize)
            && self.construction.as_ref().is_none_or(|s| s.valid(self))
            && self.mount.as_ref().is_none_or(|m| m.valid())
            && self.name.len() <= 1024
            && !self.kind.is_empty()
            && self.kind.len() <= 1024
            && self.library_key().len() <= 1024
            && self
                .model_style
                .as_ref()
                .is_none_or(|s| self.model.is_some() && s.valid())
            && self
                .photo_views
                .as_ref()
                .is_none_or(|v| self.photo_mask.is_some() && self.model.is_none() && v.valid())
            && self.photo_mask.as_ref().is_none_or(|m| {
                m.valid() && self.kind.starts_with("photo-") && self.surface.texture.is_some()
            })
            && self.shaft.as_ref().is_none_or(|s| {
                crate::cutout::valid_profile(&s.outline)
                    && s.treads
                        .as_ref()
                        .is_none_or(|t| self.model.is_some() && t.valid())
            })
            && self
                .height_field
                .as_ref()
                .is_none_or(|f| self.model.is_some() && f.valid())
            && (self.bulbs.is_empty()
                || (self.lighting().is_some()
                    && self.bulbs.len() <= 64
                    && self.bulbs.iter().all(Bulb::valid)))
            && self
                .lamp
                .is_none_or(|l| l.power <= 300 && self.lighting().is_some())
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<Connection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    pub pos: Point,
    pub text: String,
    #[serde(default, skip_serializing_if = "LabelStyle::is_default")]
    pub style: LabelStyle,
    pub end: Option<Point>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfSheet {
    pub page: u32,
    pub pages: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageCorrection {
    /// Uncorrected raster, independent of the original PDF or SVG, if any.
    pub source: String,
    /// Normalised corners starting at top left and moving clockwise.
    pub corners: [Point; 4],
    /// Original scale for a lossless reset.
    pub width: f64,
    pub aspect: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blueprint {
    pub asset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf: Option<PdfSheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<Box<PageCorrection>>,
    pub origin: Point,
    pub width: f64,
    pub opacity: f32,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    pub hidden: bool,
    pub locked: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub id: Id,
    pub name: String,
    pub elevation: f64,
    #[serde(default, skip_serializing_if = "Storey::is_default")]
    pub storey: Storey,
    pub walls: Vec<Wall>,
    pub rooms: Vec<Room>,
    pub items: Vec<Item>,
    pub notes: Vec<Note>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub services_hidden: bool,
    pub blueprint: Option<Blueprint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<crate::scene::Shot>,
    /// Architecture, furniture, notes and the tracing image.
    #[serde(default)]
    pub layers: [Layer; 4],
}
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Storey {
    pub slab: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<f64>,
}
impl Default for Storey {
    fn default() -> Self {
        Self {
            slab: 100.,
            ceiling: None,
        }
    }
}
impl Storey {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn valid(self) -> bool {
        (0.0..=5000.).contains(&self.slab)
            && self.ceiling.is_none_or(|v| (1.0..=100_000.).contains(&v))
    }
}
impl Level {
    pub fn new(id: Id, name: &str, elevation: f64) -> Self {
        Self {
            id,
            name: name.into(),
            elevation,
            storey: Storey::default(),
            walls: vec![],
            rooms: vec![],
            items: vec![],
            notes: vec![],
            services_hidden: false,
            blueprint: None,
            shots: vec![],
            layers: Default::default(),
        }
    }
    pub fn area(&self) -> f64 {
        self.rooms
            .iter()
            .filter(|room| !room.floor_hidden && !room.outdoor)
            .fold(0., |total, room| total + room.area())
    }
    pub fn outdoor_area(&self) -> f64 {
        self.rooms
            .iter()
            .filter(|r| r.outdoor && !r.floor_hidden)
            .fold(0., |total, room| total + room.area())
    }
    pub fn wall(&self, id: Id) -> Option<&Wall> {
        self.walls.iter().find(|w| w.id == id)
    }
    pub fn item(&self, id: Id) -> Option<&Item> {
        self.items.iter().find(|w| w.id == id)
    }
    pub fn room(&self, id: Id) -> Option<&Room> {
        self.rooms.iter().find(|w| w.id == id)
    }
    pub fn opening(&self, id: Id) -> Option<(&Wall, &Opening)> {
        self.walls
            .iter()
            .find_map(|w| w.openings.iter().find(|o| o.id == id).map(|o| (w, o)))
    }
    pub fn nearest_wall(&self, p: Point) -> Option<(&Wall, f64, f64)> {
        self.walls
            .iter()
            .map(|w| {
                let (t, d) = w.project(p);
                (w, t, d)
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
    }
    pub fn bounds(&self) -> (Point, Point) {
        bounds(
            self.walls
                .iter()
                .flat_map(|w| w.spans().flat_map(|(a, b)| [a, b]))
                .chain(self.items.iter().flat_map(Item::points))
                .chain(self.rooms.iter().flat_map(|r| r.points.iter().copied()))
                .chain(self.notes.iter().flat_map(Note::vertices)),
        )
        .unwrap_or((Point::ZERO, pt(7500., 5500.)))
    }
    pub fn layer(&self, id: Id) -> Option<usize> {
        if self.item(id).is_some() {
            Some(1)
        } else if self.notes.iter().any(|n| n.id == id) {
            Some(2)
        } else if self.room(id).is_some() || self.wall(id).is_some() || self.opening(id).is_some() {
            Some(0)
        } else {
            None
        }
    }
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        std::iter::once(self.id)
            .chain(
                self.walls
                    .iter()
                    .flat_map(|w| std::iter::once(w.id).chain(w.openings.iter().map(|o| o.id))),
            )
            .chain(self.rooms.iter().map(|r| r.id))
            .chain(self.items.iter().map(|i| i.id))
            .chain(self.notes.iter().map(|n| n.id))
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sun {
    pub latitude: f64,
    pub longitude: f64,
    pub day: u16,
    pub hour: f64,
    pub north: f64,
    #[serde(default, skip_serializing_if = "Horizon::legacy")]
    pub horizon: Horizon,
    #[serde(default = "legacy_year")]
    pub year: u16,
}
fn legacy_year() -> u16 {
    2024
}
impl Default for Sun {
    fn default() -> Self {
        Self {
            latitude: 48.86,
            longitude: 2.35,
            day: 168,
            hour: 14.5,
            north: 0.,
            year: 2026,
            horizon: Horizon {
                source: Landscape::Meadow,
                ..Default::default()
            },
        }
    }
}
impl Sun {
    pub fn days(&self) -> u16 {
        if self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400))
        {
            366
        } else {
            365
        }
    }
    pub fn month_days(&self, month: u16) -> u16 {
        match month {
            2 => 28 + self.days() - 365,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
    pub fn date(&self) -> (u16, u16) {
        let mut day = self.day;
        for month in 1..=12 {
            let n = self.month_days(month);
            if day <= n {
                return (month, day);
            }
            day -= n;
        }
        (12, 31)
    }
    pub fn set_date(&mut self, year: u16, month: u16, day: u16) {
        self.year = year.clamp(1, 9999);
        let m = month.clamp(1, 12);
        self.day =
            (1..m).map(|k| self.month_days(k)).sum::<u16>() + day.clamp(1, self.month_days(m));
    }
    /// Direction from a point on the ground towards the sun, with +Z south. Time is UTC.
    /// Based on NOAA's General Solar Position Calculations, without refraction.
    /// https://gml.noaa.gov/grad/solcalc/solareqns.PDF
    pub fn direction(&self) -> [f32; 3] {
        let lat = self.latitude.to_radians();
        let g = std::f64::consts::TAU * (self.day as f64 - 1. + (self.hour - 12.) / 24.)
            / self.days() as f64;
        let (s, c) = g.sin_cos();
        let (s2, c2) = (2. * g).sin_cos();
        let (s3, c3) = (3. * g).sin_cos();
        let minutes =
            229.18 * (0.000075 + 0.001868 * c - 0.032077 * s - 0.014615 * c2 - 0.040849 * s2);
        let dec = 0.006918 - 0.399912 * c + 0.070257 * s - 0.006758 * c2 + 0.000907 * s2
            - 0.002697 * c3
            + 0.00148 * s3;
        let h = ((self.hour - 12.) * 15. + self.longitude + minutes / 4.).to_radians();
        let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos();
        let horiz = rotate(
            pt(
                -dec.cos() * h.sin(),
                lat.sin() * dec.cos() * h.cos() - lat.cos() * dec.sin(),
            ),
            self.north.to_radians(),
        );
        [horiz.x as f32, up as f32, horiz.y as f32]
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub name: String,
    pub imperial: bool,
    pub levels: Vec<Level>,
    pub sun: Sun,
    pub assets: BTreeMap<String, Asset>,
    #[serde(default)]
    pub custom: Vec<Item>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub swatches: Vec<Swatch>,
    #[serde(default)]
    pub floor_cost: f64,
    #[serde(default)]
    pub paint_cost: f64,
    #[serde(default, skip_serializing_if = "crate::estimate::Pricing::empty")]
    pub pricing: crate::estimate::Pricing,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cost_scenarios: Vec<crate::estimate::Scenario>,
    pub next_id: Id,
}
impl Default for Project {
    fn default() -> Self {
        Self::blank()
    }
}
impl Project {
    pub fn blank() -> Self {
        Self {
            version: FORMAT,
            name: "Untitled home".into(),
            imperial: false,
            levels: vec![Level::new(1, "Ground floor", 0.)],
            sun: Sun::default(),
            assets: BTreeMap::new(),
            next_id: 2,
            custom: vec![],
            swatches: vec![],
            floor_cost: 0.,
            paint_cost: 0.,
            pricing: Default::default(),
            cost_scenarios: Vec::new(),
        }
    }
    pub fn id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    pub fn level_index(&self, id: Id) -> Result<usize> {
        self.levels
            .iter()
            .position(|l| l.id == id)
            .ok_or_else(|| "Level does not exist".into())
    }
    pub fn add_wall(&mut self, level: usize, a: Point, b: Point) -> Id {
        let id = self.id();
        self.levels[level].walls.push(Wall::new(id, a, b));
        id
    }
    pub fn add_item(&mut self, level: usize, kind: &str, pos: Point) -> Result<Id> {
        if self.fitting(kind).is_some() {
            return self.place_fitting(level, kind, pos, 0.);
        }
        let id = self.id();
        let mut item = catalog::make(kind, id, pos)
            .or_else(|| {
                self.custom
                    .iter()
                    .find(|i| i.library_key() == kind)
                    .cloned()
            })
            .ok_or_else(|| format!("Unknown catalogue entry {kind}"))?;
        item.id = id;
        item.pos = pos;
        self.levels[level].items.push(item);
        Ok(id)
    }
    pub fn validate(&self) -> Result<()> {
        if self.version != FORMAT {
            return Err(format!("Unsupported project format {}", self.version));
        }
        if self.levels.is_empty()
            || self.levels.len() > 128
            || self.name.len() > 1024
            || self.next_id > 9_007_199_254_000_000
            || self.custom.len() > 5000
        {
            return Err("Invalid project header".into());
        }
        let s = &self.sun;
        if !(1..=9999).contains(&s.year)
            || !(1..=s.days()).contains(&s.day)
            || !(-90.0..=90.).contains(&s.latitude)
            || !(-180.0..=180.).contains(&s.longitude)
            || !(0.0..=24.).contains(&s.hour)
            || !s.north.is_finite()
            || !s.horizon.valid(self)
            || !(0.0..=1e9).contains(&self.floor_cost)
            || !(0.0..=1e9).contains(&self.paint_cost)
            || !self.pricing.valid()
        {
            return Err("Invalid lighting or price settings".into());
        }
        self.validate_scenarios()?;
        let mut ids = HashSet::new();
        if self.assets.len() > 4096
            || self.assets.values().map(|a| a.bytes.len()).sum::<usize>()
                > crate::storage::PROJECT_LIMIT
        {
            return Err("The project asset budget is 4,096 files and 256 MiB".into());
        }
        let asset_ok =
            |id: &Option<String>| id.as_ref().is_none_or(|key| self.assets.contains_key(key));
        let surface_ok = |s: &Surface| {
            s.asset_keys().all(|key| self.assets.contains_key(key))
                && s.product.as_deref().is_none_or(crate::ProductRef::valid)
                && (!s.planks || s.is_plank_floor())
                && s.mapping.is_none_or(TextureMapping::valid)
                && s.repeat
                    .is_none_or(|size| size.iter().all(|v| (1.0..=100_000.).contains(v)))
        };
        if self.swatches.len() > 4096
            || self.swatches.iter().any(|entry| {
                entry.name.trim().is_empty()
                    || entry.name.len() > 1024
                    || entry.category.len() > 1024
                    || !surface_ok(&entry.surface)
            })
        {
            return Err("Invalid material library.".into());
        }
        for l in &self.levels {
            if l.walls.len() > 4096
                || l.items.len() > 20000
                || l.rooms.len() > 4096
                || l.notes.len() > 20000
                || l.elevation.abs() > 1e6
                || !l.elevation.is_finite()
                || !l.storey.valid()
                || l.name.len() > 1024
            {
                return Err("Level exceeds supported limits".into());
            }
            if l.walls
                .iter()
                .map(|w| {
                    w.steps()
                        + w.openings
                            .iter()
                            .map(|o| 2 + o.original().map_or(0, |m| m.profile.len()))
                            .sum::<usize>()
                })
                .sum::<usize>()
                > 16000
                || l.rooms.iter().map(Room::vertex_count).sum::<usize>() > 64000
            {
                return Err("Level geometry is too complex".into());
            }
            if l.shots.len() > 256 || l.shots.iter().any(|shot| !shot.pose.valid()) {
                return Err("Use up to 256 valid viewpoints per level".into());
            }
            for id in l.ids() {
                if id == 0 || id >= self.next_id || !ids.insert(id) {
                    return Err(format!("Duplicate or out-of-range ID {id}"));
                }
            }
            let groups: HashSet<_> = l.items.iter().filter_map(|i| i.group).collect();
            for group in groups {
                if group == 0 || group >= self.next_id || !ids.insert(group) {
                    return Err(format!("Invalid group ID {group}"));
                }
            }
            for w in &l.walls {
                w.validate()?;
                if !w.surfaces().all(surface_ok) {
                    return Err("Missing wall texture".into());
                }
            }
            for r in &l.rooms {
                if !r.layouts_valid(self.next_id, &surface_ok) {
                    return Err(format!("Invalid or incomplete saved layouts in {}", r.name));
                }
                if r.name.len() > 1024
                    || !r.valid_shape()
                    || !r.slope.is_finite()
                    || r.slope.abs() > 50_000.
                    || !surface_ok(&r.surface)
                    || r.ceiling.as_ref().is_some_and(|c| !surface_ok(c))
                    || r.boundary.iter().any(|&id| l.wall(id).is_none())
                    || r.wall_finishes
                        .iter()
                        .any(|(id, s)| !r.boundary.contains(id) || !surface_ok(s))
                {
                    return Err(format!("Invalid room or missing surface in {}", r.name));
                }
            }
            for n in &l.notes {
                if !valid(n.pos)
                    || n.end.is_some_and(|p| !valid(p))
                    || n.text.len() > 4096
                    || !n.style.valid()
                    || !n.connection_valid()
                    || n.code.as_ref().is_some_and(|s| {
                        n.end.is_some()
                            || s.is_empty()
                            || s.chars().count() > 6
                            || s.chars().any(char::is_control)
                    })
                {
                    return Err("Invalid annotation".into());
                }
            }
            if let Some(b) = &l.blueprint
                && (!self.assets.contains_key(&b.asset)
                    || !asset_ok(&b.original)
                    || b.pdf.is_some_and(|s| {
                        s.page == 0
                            || s.page > s.pages
                            || b.original
                                .as_ref()
                                .and_then(|k| self.assets.get(k))
                                .is_none_or(|a| a.media != "application/pdf")
                    })
                    || b.correction
                        .as_ref()
                        .is_some_and(|c| !c.valid() || !self.assets.contains_key(&c.source))
                    || !valid(b.origin)
                    || !(10.0..=1e6).contains(&b.width)
                    || !(0.0..=1.).contains(&b.opacity))
            {
                return Err("Invalid blueprint scale or missing image".into());
            }
        }
        let mut keys = HashSet::new();
        for entry in &self.custom {
            if entry.library_key().is_empty()
                || !keys.insert(entry.library_key())
                || entry.id != 0
                || entry.group.is_some()
            {
                return Err("Invalid or duplicate catalogue key.".into());
            }
        }
        for i in self
            .levels
            .iter()
            .flat_map(|l| {
                l.items.iter().chain(l.fittings()).chain(
                    l.rooms
                        .iter()
                        .flat_map(|r| &r.layouts)
                        .flat_map(|a| a.items.iter()),
                )
            })
            .chain(&self.custom)
        {
            if !i.valid()
                || !i.asset_keys().all(|k| self.assets.contains_key(k))
                || !surface_ok(&i.surface)
                || i.model_style
                    .as_ref()
                    .is_some_and(|s| !s.materials.values().all(&surface_ok))
            {
                return Err(format!(
                    "Invalid dimensions or missing asset for {}",
                    i.name
                ));
            }
        }
        Ok(())
    }
}
pub fn valid(p: Point) -> bool {
    p.is_finite() && p.abs().max_element() <= 1e6
}
pub fn length_text(mm: f64, imperial: bool) -> String {
    if imperial {
        let inches = (mm.abs() / 25.4 * 10.).round() / 10.;
        format!(
            "{}{}′ {:.1}″",
            if mm < 0. { "−" } else { "" },
            (inches / 12.).floor() as i64,
            inches % 12.
        )
    } else {
        format!("{:.2} m", mm / 1000.)
    }
}
pub fn area_text(area: f64, imperial: bool) -> String {
    if imperial {
        format!("{:.1} ft²", area * 10.7639104)
    } else {
        format!("{area:.2} m²")
    }
}
