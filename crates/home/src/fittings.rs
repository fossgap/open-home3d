//! A catalogue model can extend far beyond the wall it cuts. Anchor its
//! original wall interval instead of snapping its bounding-box centre.
use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sash {
    /// Fractions of the unmirrored width and depth measured from the back left.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    /// Source angles in radians. Positive source Y on a plan points down.
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WallMount {
    pub kind: OpeningKind,
    pub thickness: f64,
    pub distance: f64,
    pub mirrored: bool,
    pub sashes: Vec<Sash>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile: Vec<Point>,
    /// True for a static mesh filling the middle of the doorway.
    pub closed: bool,
    /// Original percentage of travel for meshes with articulated leaves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<u8>,
}
impl WallMount {
    pub fn new(kind: OpeningKind) -> Self {
        Self {
            kind,
            thickness: 1.,
            distance: 0.,
            mirrored: false,
            sashes: vec![],
            profile: vec![],
            closed: false,
            rest: None,
        }
    }
    pub(crate) fn normalize_hinges(&mut self) {
        for s in &mut self.sashes {
            // Some libraries describe the arc from open to closed, especially
            // for outward-facing pairs. Zero travel follows the wall.
            if s.start.sin().abs() > s.end.sin().abs() + 0.01 {
                std::mem::swap(&mut s.start, &mut s.end);
            }
        }
    }
    pub fn valid(&self) -> bool {
        (0.001..=1.001).contains(&self.thickness)
            && (-1.0..=1.).contains(&self.distance)
            && self
                .rest
                .is_none_or(|value| value <= 100 && !self.sashes.is_empty())
            && crate::cutout::valid_profile(&self.profile)
            && self.sashes.len() <= 16
            && self.sashes.iter().all(|s| {
                (-2.0..=3.).contains(&s.x)
                    && (-2.0..=3.).contains(&s.y)
                    && (0.0001..=2.).contains(&s.width)
                    && s.start.abs() <= 32.
                    && s.end.abs() <= 32.
            })
    }
    /// Distance from wall centre to the middle of the source box.
    pub fn shift(&self, depth: f64) -> f64 {
        (0.5 - self.distance - 0.5 * self.thickness) * depth
    }
    /// Several rays through the central third avoid mistaking a handle
    /// or a mullion for a solid door. Dimensions here are normalised.
    pub(crate) fn is_closed(vertices: &[exchange::ModelVertex]) -> bool {
        let mut hits = 0;
        for x in [-0.12, 0., 0.12] {
            for y in [0.27, 0.68] {
                let p = glam::vec2(x, y);
                if vertices.chunks_exact(3).any(|tri| {
                    let [a, b, c] = [0, 1, 2].map(|n| tri[n].point.truncate());
                    let area = (b - a).perp_dot(c - a);
                    if area.abs() < 1e-10 {
                        return false;
                    }
                    let u = (p - a).perp_dot(c - a) / area;
                    let v = (b - a).perp_dot(p - a) / area;
                    u >= -1e-6 && v >= -1e-6 && u + v <= 1.000001
                }) {
                    hits += 1
                }
            }
        }
        hits >= 4
    }
}

impl Opening {
    pub fn from_piece(piece: &Item, offset: f64, reverse: bool) -> Result<Self> {
        let mount = piece
            .mount
            .as_ref()
            .ok_or("Choose a door or window from the library.")?;
        let mut opening = Self::new(piece.id, mount.kind, offset);
        opening.width = piece.width;
        opening.height = piece.height;
        opening.sill = piece.elevation;
        opening.flip = reverse;
        opening.joinery.price = piece.price;
        if piece.model.is_some() {
            opening.source = Some(Box::new(piece.neutral()));
            opening.joinery.original = true;
            opening.joinery.right = reverse;
            opening.joinery.open = mount.rest.unwrap_or(100);
        } else {
            opening.joinery.right = mount.kind == OpeningKind::Door && (mount.mirrored ^ reverse);
            if mount.kind == OpeningKind::Door && mount.sashes.len() == 2 {
                opening.joinery.style = DoorStyle::Double;
            }
        }
        Ok(opening)
    }
    pub fn mount(&self) -> Option<&WallMount> {
        self.source.as_ref()?.mount.as_deref()
    }
    pub fn original(&self) -> Option<&WallMount> {
        self.mount()
            .filter(|m| self.joinery.original && self.kind == m.kind)
    }
    pub fn fitted_piece(&self, wall: &Wall) -> Option<Item> {
        let m = self.original()?;
        let (l, r) = self.range();
        let a = wall.point(l);
        let b = wall.point(r);
        let normal = (b - a).normalize_or_zero().perp();
        let depth = wall.thickness / m.thickness;
        let mut item = (**self.source.as_ref()?).clone();
        item.id = self.id;
        item.pos = (a + b) * 0.5 + normal * m.shift(depth) * if self.flip { -1. } else { 1. };
        item.angle = (b - a).to_angle().to_degrees();
        item.width = a.distance(b);
        item.depth = depth;
        item.height = self.height;
        item.elevation = self.sill;
        item.price = self.joinery.price;
        if let Some(surface) = &self.finish {
            item.surface = surface.clone();
        }
        Some(item)
    }
}

impl Level {
    pub fn fittings(&self) -> impl Iterator<Item = &Item> {
        self.walls
            .iter()
            .flat_map(|w| &w.openings)
            .filter_map(|o| o.source.as_deref())
    }
    /// Placement in the editor uses the pointer as the cut centre. Imported
    /// projects supply the centre of the model itself, in world coordinates.
    pub fn fit_piece(&self, piece: &Item, world: bool) -> Result<(Id, Opening)> {
        let mount = piece
            .mount
            .as_ref()
            .ok_or("Choose a door or window from the library.")?;
        let direction = Point::from_angle(piece.angle.to_radians());
        if !valid(piece.pos) || !piece.valid() {
            return Err("Invalid frame dimensions.".into());
        }
        let anchor = if world {
            piece.pos - direction.perp() * mount.shift(piece.depth)
        } else {
            piece.pos
        };
        let mut candidates = Vec::new();
        for w in &self.walls {
            let (s, d) = w.project(anchor);
            let limit = if world {
                w.thickness + piece.depth.min(1000.) * 0.5
            } else {
                w.thickness / 2. + 350.
            };
            if d > limit {
                continue;
            }
            let tangent = (w.point(s + 1.) - w.point(s - 1.)).normalize_or_zero();
            let bad_angle = direction.perp_dot(tangent).abs();
            let score = if world { d + bad_angle * 500. } else { d };
            if score > limit {
                continue;
            }
            let reverse = if world {
                direction.dot(tangent) < 0.
            } else {
                direction.x < 0.
            };
            candidates.push((score, w, s, reverse));
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut failure = "Place the opening on a wall".to_owned();
        for (_, w, s, reverse) in candidates {
            if !world {
                self.editable(w.id)?
            }
            if w.length() < piece.width {
                failure = "This wall is shorter than the opening".to_owned();
                if !world {
                    break;
                }
                continue;
            }
            let at = s.clamp(piece.width * 0.5, w.length() - piece.width * 0.5);
            let opening = Opening::from_piece(piece, at, reverse)?;
            let mut wall = w.clone();
            wall.openings.push(opening.clone());
            match wall.validate() {
                Ok(()) => return Ok((w.id, opening)),
                Err(e) => failure = e,
            }
            if !world {
                break;
            }
        }
        Err(failure)
    }
}

impl Project {
    pub fn fitting(&self, key: &str) -> Option<&Item> {
        self.custom
            .iter()
            .find(|i| i.library_key() == key && i.mount.is_some())
    }
    pub(crate) fn place_fitting(
        &mut self,
        level: usize,
        key: &str,
        at: Point,
        angle: f64,
    ) -> Result<Id> {
        let mut item = self.fitting(key).ok_or("Unknown fitting.")?.clone();
        item.pos = at;
        item.angle = angle;
        let (wall, mut opening) = self.levels[level].fit_piece(&item, false)?;
        let id = self.id();
        opening.id = id;
        self.levels[level]
            .walls
            .iter_mut()
            .find(|w| w.id == wall)
            .unwrap()
            .openings
            .push(opening);
        Ok(id)
    }
}

impl WallMount {
    /// Estimate the rest angle in the supplied mesh. Weight the horizontal
    /// covariance by physical triangle area so a highly tessellated handle
    /// cannot drag the estimated leaf towards itself.
    pub(crate) fn initial_pose(
        &self,
        vertices: &[exchange::ModelVertex],
        width: f64,
        depth: f64,
        height: f64,
    ) -> Option<u8> {
        let mut moments = vec![[0_f64; 6]; self.sashes.len()];
        if moments.is_empty() {
            return None;
        }
        for tri in vertices.chunks_exact(3) {
            let Some(k) = tri[0].hinge.checked_sub(1) else {
                continue;
            };
            let Some(s) = moments.get_mut(k as usize) else {
                continue;
            };
            let [a, b, c] =
                [0, 1, 2].map(|i| tri[i].point.as_dvec3() * glam::dvec3(width, height, depth));
            let w = (b - a).cross(c - a).length();
            let x = a.x + b.x + c.x;
            let y = a.z + b.z + c.z;
            s[0] += w;
            s[1] += w * x / 3.;
            s[2] += w * y / 3.;
            s[3] += w * (x * x + a.x * a.x + b.x * b.x + c.x * c.x) / 12.;
            s[4] += w * (x * y + a.x * a.z + b.x * b.z + c.x * c.z) / 12.;
            s[5] += w * (y * y + a.z * a.z + b.z * b.z + c.z * c.z) / 12.;
        }
        let mut result = 0.;
        for (s, [w, x, y, xx, xy, yy]) in self.sashes.iter().zip(moments) {
            if w <= 0. || (s.start - s.end).abs() < 0.01 {
                return None;
            }
            let a = (xx - x * x / w) - (yy - y * y / w);
            let b = 2. * (xy - x * y / w);
            let angle = b.atan2(a) * 0.5 * if self.mirrored { -1. } else { 1. };
            let fraction = (-3..=3)
                .map(|turn| {
                    (angle + s.start + turn as f64 * std::f64::consts::PI) / (s.start - s.end)
                })
                .min_by(|a, b| (a - 0.5).abs().total_cmp(&(b - 0.5).abs()))?;
            if !(-0.15..=1.15).contains(&fraction) {
                return None;
            }
            result += fraction;
        }
        Some(
            (result * 100. / self.sashes.len() as f64)
                .round()
                .clamp(0., 100.) as u8,
        )
    }
}
