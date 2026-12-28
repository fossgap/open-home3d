//! Plan, printed symbol, sweep clearance, visit barriers and solid panels all
//! use the same motion in millimetres. Offset is always along the wall arc.
use crate::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_PI_2;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorStyle {
    #[default]
    Hinged,
    Double,
    Sliding,
    Folding,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowSash {
    #[default]
    Fixed,
    Casement,
    TiltTurn,
}
impl WindowSash {
    fn fixed(&self) -> bool {
        *self == Self::Fixed
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shutter {
    #[default]
    None,
    Manual,
    Motorized,
    Remote,
}
impl Shutter {
    fn absent(&self) -> bool {
        *self == Self::None
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Joinery {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub original: bool,
    pub style: DoorStyle,
    pub right: bool,
    pub glazed: bool,
    #[serde(skip_serializing_if = "WindowSash::fixed")]
    pub sash: WindowSash,
    /// Height from the sill to the horizontal bar above the fixed lower glazing.
    #[serde(skip_serializing_if = "crate::joinery::no_transom")]
    pub fixed_lower: f64,
    #[serde(skip_serializing_if = "Shutter::absent")]
    pub shutter: Shutter,
    /// Zero columns selects a width-dependent default.
    pub columns: u8,
    pub rows: u8,
    /// Percentage of the complete travel, from closed to fully open.
    pub open: u8,
    /// Optional drafting pose, independent of the actual 3D leaf position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_open: Option<u8>,
    pub price: f64,
}
fn no_transom(height: &f64) -> bool {
    *height == 0.
}
impl Default for Joinery {
    fn default() -> Self {
        Self {
            original: false,
            style: DoorStyle::Hinged,
            right: false,
            glazed: false,
            sash: WindowSash::Fixed,
            fixed_lower: 0.,
            shutter: Shutter::None,
            columns: 0,
            rows: 1,
            open: 100,
            plan_open: None,
            price: 0.,
        }
    }
}
impl Joinery {
    pub(crate) fn standard(&self) -> bool {
        *self == Self::default()
    }
    pub(crate) fn valid(&self, kind: OpeningKind) -> bool {
        self.columns <= 8
            && (1..=8).contains(&self.rows)
            && self.open <= 100
            && self
                .plan_open
                .is_none_or(|v| v <= 100 && !self.original && kind == OpeningKind::Door)
            && (0.0..=1e9).contains(&self.price)
            && (0.0..=50_000.).contains(&self.fixed_lower)
            && (kind == OpeningKind::Window
                || (self.sash == WindowSash::Fixed && self.fixed_lower == 0.))
            && (self.shutter == Shutter::None || kind != OpeningKind::Passage)
            && (self.original
                || kind == OpeningKind::Door
                || self.style == DoorStyle::Hinged
                    && (!self.right || self.sash != WindowSash::Fixed)
                    && !self.glazed
                    && self.open == 100)
    }
}

#[derive(Clone, Copy, Debug)]
enum Motion {
    Swing(f64),
    /// Imported sashes define the full plan arc separately from the panel pose.
    ImportedSwing(f64),
    Slide(Point),
    Return(f64),
}

#[derive(Clone, Copy, Debug)]
pub struct Leaf {
    hinge: Point,
    arm: Point,
    motion: Motion,
    amount: f64,
}
impl Leaf {
    /// The two panels of a folding door share a moving hinge. Its free
    /// end stays on the rail as their angles change in opposite directions.
    pub fn at(&self, fraction: f64) -> [Point; 2] {
        let t = fraction.clamp(0., 1.);
        let (origin, arm) = match self.motion {
            Motion::Swing(a) | Motion::ImportedSwing(a) => (self.hinge, rotate(self.arm, t * a)),
            Motion::Slide(delta) => (self.hinge + t * delta, self.arm),
            Motion::Return(a) => (
                self.hinge + rotate(self.arm, t * a),
                rotate(self.arm, -t * a),
            ),
        };
        [origin, origin + arm]
    }
    pub fn panel(&self) -> [Point; 2] {
        self.at(self.amount)
    }
    pub fn trace(&self) -> Vec<Point> {
        let amount = match self.motion {
            Motion::Swing(_) if self.amount > 0. => self.amount,
            Motion::Swing(_) | Motion::ImportedSwing(_) => 1.,
            Motion::Slide(_) => return self.at(0.).to_vec(),
            Motion::Return(_) => return vec![],
        };
        (0..=24)
            .map(|k| self.at(amount * k as f64 / 24.)[1])
            .collect()
    }
    /// Reserve the whole path for labels and furniture, even with the leaf
    /// currently closed. The obstacle for a walking visitor is only the leaf.
    pub fn envelope(&self) -> (Point, Point) {
        bounds((0..=12).flat_map(|k| self.at(k as f64 / 12.))).unwrap()
    }
    pub fn obstructed(&self, footprint: &[Point; 4]) -> bool {
        self.hits(crate::footprint::Pad::rect(footprint))
    }

    pub(crate) fn hits(&self, pad: crate::footprint::Pad) -> bool {
        use crate::footprint::Pad;
        let length = self.arm.length();
        if let Motion::Slide(shift) = self.motion {
            // Both extreme positions and all translations between them.
            return pad.intersects(Pad {
                center: self.hinge + (self.arm + shift) * 0.5,
                axis: self.arm.normalize_or_zero(),
                half: pt((length + shift.length()) * 0.5, 19.),
                ellipse: false,
            });
        }
        let speed = match self.motion {
            Motion::Swing(a) | Motion::ImportedSwing(a) => a.abs() * (length + 19.),
            Motion::Return(a) => a.abs() * (length * 2. + 19.),
            Motion::Slide(_) => unreachable!(),
        };
        self.sweep(pad, length, speed, 0.5, 0.5, 0)
    }

    /// The furthest point travels at most speed * dt. An enlarged midpoint
    /// panel rejects an entire time interval. Subdivide only near a possible
    /// contact, so even thin obstacles between samples cannot be skipped.
    fn sweep(
        &self,
        pad: crate::footprint::Pad,
        length: f64,
        speed: f64,
        mid: f64,
        dt: f64,
        depth: u8,
    ) -> bool {
        let [a, b] = self.at(mid);
        let panel = crate::footprint::Pad {
            center: (a + b) * 0.5,
            axis: (b - a).normalize_or_zero(),
            half: pt(length * 0.5, 19.),
            ellipse: false,
        };
        let margin = speed * dt;
        if !pad.intersects(crate::footprint::Pad {
            half: panel.half + Point::splat(margin),
            ..panel
        }) {
            return false;
        }
        if margin < 0.25 || depth >= 18 || pad.intersects(panel) {
            return true;
        }
        let h = dt * 0.5;
        self.sweep(pad, length, speed, mid - h, h, depth + 1)
            || self.sweep(pad, length, speed, mid + h, h, depth + 1)
    }
}

impl Opening {
    pub fn label(&self) -> String {
        if self.original().is_some()
            && let Some(s) = &self.source
        {
            return s.name.clone();
        }
        format!("{:?}", self.kind)
    }
    /// Keep the opening and lintel fixed. A door or passage reaches the
    /// floor, while a new window gets an editable sill below the lintel.
    pub fn convert(&mut self, kind: OpeningKind) {
        if self.kind == kind {
            return;
        }
        let top = self.sill + self.height;
        self.kind = kind;
        self.sill = if kind == OpeningKind::Window {
            850_f64.min((top - 10.).max(0.))
        } else {
            0.
        };
        self.height = top - self.sill;
        self.joinery = Joinery {
            price: self.joinery.price,
            ..Default::default()
        };
        self.flip = false;
    }
    pub fn default_surface(&self) -> Surface {
        if self.original().is_some()
            && let Some(s) = &self.source
        {
            return s.surface.clone();
        }
        match self.kind {
            OpeningKind::Window => Surface::new([72, 81, 83], Finish::Matte),
            _ => Surface::new([191, 157, 117], Finish::Matte),
        }
    }
    pub fn finish_mut(&mut self) -> &mut Surface {
        let fallback = self.default_surface();
        self.finish.get_or_insert(fallback)
    }
    pub fn columns(&self) -> usize {
        match self.joinery.columns {
            0 if self.kind == OpeningKind::Window && self.width > 850. => 2,
            0 => 1,
            n => n as usize,
        }
    }
    pub fn walkable(&self) -> bool {
        self.walkable_at(1800.)
    }
    pub(crate) fn walkable_at(&self, clearance: f64) -> bool {
        self.kind != OpeningKind::Window
            && self.sill <= 35.
            && self.height >= clearance
            && self
                .original()
                .is_none_or(|m| m.rest.is_some() || !m.closed)
            && (self.kind == OpeningKind::Passage || self.joinery.open > 0)
    }
    /// Conventional partly opened symbol for a side-hung window. The hinge
    /// and opening side agree with the handle in 3D. A window is never
    /// traversable and its symbol does not reserve a door swing on the floor.
    pub fn window_symbol(&self, wall: &Wall) -> Option<Leaf> {
        if self.kind != OpeningKind::Window
            || self.joinery.sash == WindowSash::Fixed
            || self.original().is_some()
        {
            return None;
        }
        let (start, end) = self.range();
        let (mut hinge, mut tip) = (wall.point(start), wall.point(end));
        if self.joinery.right {
            std::mem::swap(&mut hinge, &mut tip);
        }
        let sign = if self.flip ^ self.joinery.right {
            -1.
        } else {
            1.
        };
        Some(Leaf {
            hinge,
            arm: tip - hinge,
            motion: Motion::Swing(sign * std::f64::consts::FRAC_PI_6),
            amount: 1.,
        })
    }

    /// Plan symbols, print and sheet comparison can preserve a door’s
    /// drawn position even when it opens further for a visit.
    pub fn plan_leaves(&self, wall: &Wall) -> Vec<Leaf> {
        let mut leaves = self.leaves(wall);
        if let Some(percent) = self.joinery.plan_open {
            for leaf in &mut leaves {
                leaf.amount = f64::from(percent) / 100.;
            }
        }
        leaves
    }

    pub fn leaves(&self, wall: &Wall) -> Vec<Leaf> {
        if self.kind != OpeningKind::Door && self.original().is_none() {
            return vec![];
        }
        let (left, right) = self.range();
        let a = wall.point(left);
        let b = wall.point(right);
        let axis = (b - a).normalize_or_zero();
        let normal = axis.perp();
        if let Some(m) = self.original()
            && let Some(place) = self.placement(wall)
        {
            let axis = place.axis;
            let normal = axis.perp();
            let depth = place.depth;
            let horizontal = if self.joinery.right ^ m.mirrored {
                -axis
            } else {
                axis
            };
            let vertical = if self.flip { -normal } else { normal };
            let width = place.width;
            let center = place.center;
            return m
                .sashes
                .iter()
                .map(|s| {
                    let hinge =
                        center + horizontal * (s.x - 0.5) * width + vertical * (s.y - 0.5) * depth;
                    let arm =
                        (horizontal * s.start.cos() - vertical * s.start.sin()) * (s.width * width);
                    let angle = (s.start - s.end) * horizontal.perp_dot(vertical);
                    Leaf {
                        hinge,
                        arm,
                        motion: Motion::ImportedSwing(angle),
                        amount: if m.rest.is_some() {
                            self.joinery.open as f64 / 100.
                        } else if m.closed {
                            0.
                        } else {
                            1.
                        },
                    }
                })
                .collect();
        }
        let edge = 42_f64.min(self.height * 0.1).min(a.distance(b) * 0.1);
        let inset = if self.joinery.style == DoorStyle::Sliding {
            0.
        } else {
            edge
        };
        let (a, b) = (a + axis * inset, b - axis * inset);
        let side = if self.flip { -1. } else { 1. };
        let j = &self.joinery;
        let amount = j.open as f64 / 100.;
        let (hinge, arm, direction) = if j.right {
            (b, a - b, -side)
        } else {
            (a, b - a, side)
        };
        let turn = |hinge, arm, angle| Leaf {
            hinge,
            arm,
            motion: Motion::Swing(angle),
            amount,
        };
        match j.style {
            DoorStyle::Hinged => vec![turn(hinge, arm, direction * FRAC_PI_2)],
            DoorStyle::Double => vec![
                turn(a, (b - a) * 0.5, side * FRAC_PI_2),
                turn(b, (a - b) * 0.5, -side * FRAC_PI_2),
            ],
            DoorStyle::Sliding => vec![Leaf {
                hinge: hinge + normal * side * (wall.thickness / 2. + 35.),
                arm,
                motion: Motion::Slide(-arm),
                amount,
            }],
            DoorStyle::Folding => {
                let angle = direction * 84_f64.to_radians();
                vec![
                    turn(hinge, arm * 0.5, angle),
                    Leaf {
                        hinge,
                        arm: arm * 0.5,
                        motion: Motion::Return(angle),
                        amount,
                    },
                ]
            }
        }
    }
    pub fn barriers(&self, wall: &Wall) -> Vec<[Point; 2]> {
        self.barriers_below(wall, 1800.)
    }
    pub(crate) fn barriers_below(&self, wall: &Wall, clearance: f64) -> Vec<[Point; 2]> {
        if self.sill >= clearance || self.sill + self.height <= 35. {
            return vec![];
        }
        if self.kind == OpeningKind::Window
            || self
                .original()
                .is_some_and(|m| m.rest.is_none() && m.closed)
        {
            let (l, r) = self.range();
            return vec![[wall.point(l), wall.point(r)]];
        }
        self.leaves(wall).iter().map(Leaf::panel).collect()
    }
}
