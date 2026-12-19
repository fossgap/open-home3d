//! Editable construction settings. All dimensions on disk are millimetres.
//! Objects created before these settings were added keep their original form.
use crate::Item;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Construction {
    Stairs(StairOptions),
    Roof(RoofOptions),
    Balcony(BalconyOptions),
    Cabinet(crate::Cabinet),
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StairLayout {
    #[default]
    Straight,
    QuarterRight,
    QuarterLeft,
    ReturnRight,
    ReturnLeft,
    SpiralRight,
    SpiralLeft,
}
impl StairLayout {
    pub fn quarter(self) -> bool {
        matches!(self, Self::QuarterRight | Self::QuarterLeft)
    }
    pub fn spiral(self) -> bool {
        matches!(self, Self::SpiralRight | Self::SpiralLeft)
    }
    pub fn returning(self) -> bool {
        matches!(self, Self::ReturnRight | Self::ReturnLeft)
    }
    pub fn profile(self) -> i32 {
        match self {
            Self::Straight => 0,
            Self::QuarterRight => 1,
            Self::QuarterLeft => -1,
            Self::ReturnRight => 2,
            Self::ReturnLeft => -2,
            Self::SpiralRight => 3,
            Self::SpiralLeft => -3,
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Railing {
    #[default]
    Spindles,
    Horizontal,
    Panels,
    None,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StairOptions {
    pub layout: StairLayout,
    /// Zero uses a nominal rise of 180 mm.
    pub risers: u8,
    /// Zero requests a 900 mm wide quarter or spiral flight. Parallel flights
    /// divide the full width between them.
    pub flight_width: f64,
    pub open_risers: bool,
    pub railing: Railing,
}
impl StairOptions {
    pub fn count(self, height: f64) -> usize {
        if self.risers == 0 {
            (height / 180.).round().clamp(3., 64.) as usize
        } else {
            self.risers.clamp(3, 64) as usize
        }
    }
    pub fn width_limit(self, width: f64, depth: f64) -> f64 {
        // Leave at least a tenth of the smaller radius for a spiral's central well.
        width.min(depth) * if self.layout.spiral() { 0.45 } else { 0.75 }
    }
    pub fn run_width(self, width: f64, depth: f64) -> f64 {
        if self.layout.quarter() || self.layout.spiral() {
            let ideal = if self.flight_width == 0. {
                900.
            } else {
                self.flight_width
            };
            ideal.min(self.width_limit(width, depth))
        } else if self.layout.returning() {
            width * 0.5
        } else {
            width
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoofShape {
    #[default]
    Gable,
    Hip,
    Shed,
    Gambrel,
    Mansard,
    Flat,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RoofOptions {
    pub shape: RoofShape,
    /// Eave projection inside the overall footprint, on each side.
    pub eave: f64,
    pub thickness: f64,
    /// Ridge position measured from the back along the depth, as a fraction.
    pub ridge: f64,
    /// Fraction of height at which the lower slope ends.
    pub break_height: f64,
}
impl Default for RoofOptions {
    fn default() -> Self {
        Self {
            shape: RoofShape::Gable,
            eave: 180.,
            thickness: 85.,
            ridge: 0.5,
            break_height: 0.68,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BalconyOptions {
    pub railing: Railing,
    pub slab: f64,
    pub spacing: f64,
    /// Left, front, right and back edges in the item's local frame.
    pub sides: [bool; 4],
}
impl Default for BalconyOptions {
    fn default() -> Self {
        Self {
            railing: Railing::Spindles,
            slab: 100.,
            spacing: 140.,
            sides: [true, true, true, false],
        }
    }
}

impl Construction {
    pub(crate) fn valid(&self, item: &Item) -> bool {
        if item.model.is_some() {
            return false;
        }
        match self {
            Self::Cabinet(c) => item.accepts_cabinet() && c.valid(),
            Self::Stairs(s) => {
                item.kind == "stairs"
                    && (s.risers == 0 || (3..=64).contains(&s.risers))
                    && (s.flight_width == 0. || (200.0..=20_000.).contains(&s.flight_width))
                    && (!s.layout.returning() || item.depth > item.width * 0.5 + 1.)
            }
            Self::Roof(s) => {
                item.kind == "roof"
                    && (0.0..=5000.).contains(&s.eave)
                    && (10.0..=1200.).contains(&s.thickness)
                    && (0.1..=0.9).contains(&s.ridge)
                    && (0.1..=0.9).contains(&s.break_height)
            }
            Self::Balcony(s) => {
                item.kind == "balcony"
                    && (5.0..=1000.).contains(&s.slab)
                    && (50.0..=5000.).contains(&s.spacing)
            }
        }
    }
}
impl Item {
    pub fn stair_options(&self) -> StairOptions {
        if let Some(Construction::Stairs(c)) = self.construction.as_deref() {
            *c
        } else {
            StairOptions::default()
        }
    }
    pub fn roof_options(&self) -> RoofOptions {
        if let Some(Construction::Roof(c)) = self.construction.as_deref() {
            *c
        } else {
            RoofOptions::default()
        }
    }
    pub fn balcony_options(&self) -> BalconyOptions {
        if let Some(Construction::Balcony(c)) = self.construction.as_deref() {
            *c
        } else {
            BalconyOptions::default()
        }
    }
}
impl Item {
    /// Local millimetre segments used by the mesh and both walking engines.
    pub fn balcony_edges(&self) -> impl Iterator<Item = [crate::Point; 2]> {
        let opt = self.balcony_options();
        let size = crate::pt(self.width, self.depth);
        let inset = 0.5 * size - crate::Point::splat(32_f64.min(size.min_element() * 0.1));
        let p = [
            -inset,
            crate::pt(-inset.x, inset.y),
            inset,
            crate::pt(inset.x, -inset.y),
        ];
        (0..4)
            .filter(move |&i| opt.railing != Railing::None && opt.sides[i])
            .map(move |i| [p[i], p[(i + 1) % 4]])
    }
}
