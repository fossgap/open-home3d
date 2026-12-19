use super::*;
use crate::scene::Cell;

/// Trim follows one wall face. An unset paint inherits the finish of that side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Baseboard {
    pub thickness: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Surface>,
}

impl Default for Baseboard {
    fn default() -> Self {
        Self {
            thickness: 13.,
            height: 84.,
            surface: Some(Surface::new([217, 214, 203], Finish::Matte)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Baseboards {
    pub left: Option<Baseboard>,
    pub right: Option<Baseboard>,
}

impl Default for Baseboards {
    fn default() -> Self {
        Self {
            left: Some(Baseboard::default()),
            right: Some(Baseboard::default()),
        }
    }
}
impl Baseboards {
    pub fn none() -> Self {
        Self {
            left: None,
            right: None,
        }
    }
    pub fn side(&self, side: WallSide) -> Option<&Baseboard> {
        match side {
            WallSide::Left => self.left.as_ref(),
            WallSide::Right => self.right.as_ref(),
        }
    }
    pub fn set(&mut self, side: WallSide, board: Option<Baseboard>) {
        *match side {
            WallSide::Left => &mut self.left,
            WallSide::Right => &mut self.right,
        } = board;
    }
    pub(super) fn standard(&self) -> bool {
        self == &Self::default()
    }
    pub(super) fn valid(&self) -> bool {
        self.left
            .iter()
            .chain(&self.right)
            .all(|b| (0.1..=500.).contains(&b.thickness) && (0.1..=50000.).contains(&b.height))
    }
    pub(super) fn surfaces(&self) -> impl Iterator<Item = &Surface> {
        self.left
            .iter()
            .chain(&self.right)
            .filter_map(|b| b.surface.as_ref())
    }
}
impl Baseboard {
    /// A tall panel may cross an arched opening or the sloping top of a wall.
    /// Split at each crossing before clamping heights to the panel top.
    pub(crate) fn sections(&self, cell: Cell) -> impl Iterator<Item = Cell> {
        let bottom = [cell.bottom, cell.end_bottom];
        let h = self.height;
        let cross = |[a, b]: [f64; 2]| {
            if (a - h) * (b - h) < 0. {
                (h - a) / (b - a)
            } else {
                1.
            }
        };
        let mut cuts = [0., cross(bottom), cross(cell.top), 1.];
        cuts.sort_by(f64::total_cmp);
        let mut last = 0.;
        cuts.into_iter().skip(1).filter_map(move |b| {
            let a = last;
            last = b;
            let at = |[x, y]: [f64; 2], f: f64| x + (y - x) * f;
            let base = [a, b].map(|f| at(bottom, f).min(h));
            let top = [a, b].map(|f| at(cell.top, f).min(h));
            if b - a < 1e-10 || (top[0] - base[0]).max(top[1] - base[1]) < 1e-5 {
                return None;
            }
            let [left, right] = [a, b].map(|f| at([cell.left, cell.right], f));
            Some(Cell {
                left,
                right,
                bottom: base[0],
                end_bottom: base[1],
                top,
            })
        })
    }
}
impl Wall {
    /// Length on the selected face divided by centreline length.
    pub(crate) fn face_scale(&self, side: WallSide) -> f64 {
        let sign = if side == WallSide::Left { 1. } else { -1. };
        (1. + sign * self.arc.to_radians() * self.thickness * 0.5 / self.length()).max(0.)
    }
}
