//! The cabinet envelope keeps its normal item pivot. Partitions divide the
//! clear internal width in proportion to each bay's integer weight.
use crate::{Construction, Item};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Front {
    #[default]
    Open,
    Single,
    Double,
    Slatted,
    Framed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pull {
    #[default]
    Bar,
    Knob,
    Recess,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bay {
    pub weight: u8,
    pub shelves: u8,
    pub drawers: u8,
    pub rail: bool,
    pub front: Front,
}
impl Default for Bay {
    fn default() -> Self {
        Self {
            weight: 1,
            shelves: 3,
            drawers: 0,
            rail: false,
            front: Front::Open,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cabinet {
    pub board: f64,
    pub plinth: f64,
    pub pull: Pull,
    pub show_doors: bool,
    pub bays: Vec<Bay>,
}
impl Default for Cabinet {
    fn default() -> Self {
        Self {
            board: 18.,
            plinth: 80.,
            pull: Pull::Bar,
            show_doors: true,
            bays: vec![Bay::default(); 3],
        }
    }
}
impl Cabinet {
    pub fn from_item(i: &Item) -> Self {
        let mut c = Self::default();
        let mut bay = Bay::default();
        match i.kind.as_str() {
            "wardrobe" | "closet" => {
                bay.rail = true;
                bay.front = Front::Single;
                bay.shelves = 1;
            }
            "dresser" | "nightstand" => {
                bay.drawers = i.sections;
                bay.shelves = 0;
            }
            "counter" | "console" | "pantry" | "sideboard" | "wall-cabinet" => {
                bay.front = Front::Single;
                bay.shelves = 1;
            }
            "shoe-rack" => {
                bay.shelves = 4;
                bay.front = Front::Slatted;
            }
            "cubicles" => {
                bay.shelves = 2;
                c.plinth = 0.;
            }
            "linen-cupboard" => {
                bay.shelves = 4;
                bay.front = Front::Framed;
            }
            _ => {}
        }
        let count = match i.kind.as_str() {
            "dresser" => 2,
            "nightstand" => 1,
            _ => i.sections,
        };
        c.bays = vec![bay; count.clamp(1, 20) as usize];
        match i.kind.as_str() {
            "pantry" => {
                c.bays[0].shelves = 5;
                c.bays[0].drawers = 2;
            }
            "sideboard" if c.bays.len() > 1 => {
                c.plinth = 135.;
                c.pull = Pull::Recess;
                c.bays[1].drawers = 3;
                c.bays[1].shelves = 0;
                c.bays[1].front = Front::Open;
            }
            "wall-cabinet" => {
                c.plinth = 0.;
                c.pull = Pull::None;
            }
            _ => {}
        }
        if i.kind == "closet" && c.bays.len() >= 3 {
            c.bays[0] = Bay {
                weight: 2,
                drawers: 2,
                shelves: 2,
                rail: false,
                front: Front::Open,
            };
            c.bays[1].weight = 3;
            c.bays[1].front = Front::Double;
            c.bays[2].weight = 2;
            c.bays[2].front = Front::Slatted;
        }
        c
    }
    pub fn valid(&self) -> bool {
        (1..=20).contains(&self.bays.len())
            && (3.0..=120.).contains(&self.board)
            && (0.0..=500.).contains(&self.plinth)
            && self
                .bays
                .iter()
                .all(|b| (1..=20).contains(&b.weight) && b.shelves <= 16 && b.drawers <= 20)
    }
    pub fn board_size(&self, i: &Item) -> f64 {
        self.board
            .min(i.width / ((self.bays.len() + 1) as f64 * 2.))
            .min(i.height * 0.12)
            .min(i.depth * 0.12)
    }
    pub fn clear_width(&self, i: &Item, part: &Bay) -> f64 {
        let width = i.width - self.board_size(i) * (self.bays.len() + 1) as f64;
        width * part.weight as f64
            / self
                .bays
                .iter()
                .map(|b| b.weight as f64)
                .sum::<f64>()
                .max(1.)
    }
}
impl Item {
    pub fn accepts_cabinet(&self) -> bool {
        self.model.is_none()
            && matches!(
                self.kind.as_str(),
                "bookcase"
                    | "wardrobe"
                    | "closet"
                    | "dresser"
                    | "nightstand"
                    | "counter"
                    | "console"
                    | "pantry"
                    | "wall-cabinet"
                    | "shoe-rack"
                    | "cubicles"
                    | "linen-cupboard"
                    | "sideboard"
            )
    }
    pub fn cabinet(&self) -> Option<&Cabinet> {
        if let Some(Construction::Cabinet(c)) = self.construction.as_deref() {
            Some(c)
        } else {
            None
        }
    }
    pub fn configure(&mut self, construction: Construction) -> crate::Result<()> {
        if !construction.valid(self) {
            return Err("Use compatible settings and a valid number of sections or steps.".into());
        }
        if let Construction::Cabinet(c) = &construction {
            self.sections = c.bays.len() as u8;
        }
        self.construction = Some(Box::new(construction));
        Ok(())
    }
}
