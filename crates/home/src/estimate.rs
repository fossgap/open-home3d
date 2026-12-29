//! The shopping list and desktop cost editor share a single takeoff.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
mod budget;
mod csv;
mod scenarios;
mod tiles;
mod trim;
pub use budget::*;
pub use csv::shopping;
pub use scenarios::Scenario;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    SquareMetre,
    Metre,
    Tile,
    Pack,
    Litre,
    Tin,
}
impl Unit {
    pub fn label(self) -> &'static str {
        match self {
            Self::SquareMetre => "m²",
            Self::Metre => "m",
            Self::Tile => "Tile",
            Self::Pack => "Pack",
            Self::Litre => "Litre",
            Self::Tin => "Tin",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rate {
    pub unit: Unit,
    pub price: f64,
    pub labour: f64,
    pub waste: f64,
    /// Width and height in millimetres. Zeroes denote a continuous finish.
    pub tile: [f64; 2],
    pub per_pack: u32,
    pub count_cuts: bool,
    pub coverage: f64,
    pub coats: u8,
    pub litres_per_tin: f64,
}
impl Default for Rate {
    fn default() -> Self {
        Self {
            unit: Unit::SquareMetre,
            price: 0.,
            labour: 0.,
            waste: 0.,
            tile: [0.; 2],
            per_pack: 10,
            count_cuts: true,
            coverage: 10.,
            coats: 2,
            litres_per_tin: 5.,
        }
    }
}
impl Rate {
    fn cut_grid(&self) -> Option<[f64; 2]> {
        (self.tile[0] > 0. && self.count_cuts && !matches!(self.unit, Unit::Litre | Unit::Tin))
            .then_some(self.tile)
    }

    fn valid(&self) -> bool {
        (0.0..=1e9).contains(&self.price)
            && (0.0..=1e9).contains(&self.labour)
            && (0.0..=100.).contains(&self.waste)
            && ((self.tile == [0.; 2] && !matches!(self.unit, Unit::Tile | Unit::Pack))
                || self.tile.iter().all(|mm| (0.1..=100000.).contains(mm)))
            && (1..=100000).contains(&self.per_pack)
            && (0.01..=10000.).contains(&self.coverage)
            && (1..=20).contains(&self.coats)
            && (0.01..=10000.).contains(&self.litres_per_tin)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pricing {
    pub ceiling: f64,
    pub labour: f64,
    pub waste: f64,
    pub tax: f64,
    pub outside: bool,
    pub materials: BTreeMap<String, Rate>,
    #[serde(skip_serializing_if = "Budget::is_empty")]
    pub budget: Budget,
}
impl Default for Pricing {
    fn default() -> Self {
        Self {
            ceiling: 0.,
            labour: 0.,
            waste: 0.,
            tax: 0.,
            outside: true,
            materials: BTreeMap::new(),
            budget: Budget::default(),
        }
    }
}
impl Pricing {
    pub(crate) fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub(crate) fn valid(&self) -> bool {
        (0.0..=1e9).contains(&self.ceiling)
            && (0.0..=1e9).contains(&self.labour)
            && (0.0..=100.).contains(&self.waste)
            && (0.0..=100.).contains(&self.tax)
            && self.budget.validate().is_ok()
            && self.materials.len() <= 16384
            && self.materials.iter().all(|(k, r)| {
                !k.is_empty()
                    && k.len() < 512
                    && r.valid()
                    && (k.starts_with("Baseboard/") == (r.unit == Unit::Metre))
            })
    }
}
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord)]
pub enum Work {
    Baseboard,
    Floor,
    Wall,
    Ceiling,
}
impl Work {
    pub fn label(self) -> &'static str {
        match self {
            Self::Floor => "Floor",
            Self::Baseboard => "Baseboard",
            Self::Wall => "Wall",
            Self::Ceiling => "Ceiling",
        }
    }
    pub fn key(self, s: &Surface) -> String {
        let [r, g, b] = s.color;
        let [u, v] = s.repeat.unwrap_or([1000.; 2]);
        let mut result = format!(
            "{self:?}/{:?}/{r:02x}{g:02x}{b:02x}/{u}x{v}/{}",
            s.finish,
            s.texture.as_deref().unwrap_or("")
        );
        if let Some(m) = &s.maps {
            for id in [&m.normal, &m.orm, &m.emissive] {
                result.push('/');
                result.push_str(id.as_deref().unwrap_or(""));
            }
        }
        if let Some(product) = &s.product {
            let sku = format!("{}\n{:?}", product.name, product.thickness_mm);
            result.push('/');
            result.push_str(&storage::digest(sku.as_bytes()));
        }
        if s.is_plank_floor() {
            result.push_str("/boards");
        }
        result
    }
}
fn key(work: Work, s: &Surface, profile: Option<[f64; 2]>) -> String {
    let name = work.key(s);
    if let Some([depth, height]) = profile {
        format!("{name}/{depth}x{height}")
    } else {
        name
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub length: f64,
    pub level: usize,
    pub room: Option<Id>,
    pub wall: Option<(Id, WallSide)>,
    pub area: f64,
    pub pieces: Option<u64>,
}
impl Use {
    pub fn location(&self, p: &Project) -> String {
        let l = &p.levels[self.level];
        self.room
            .and_then(|id| l.room(id))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "Outside".into())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub profile: Option<[f64; 2]>,
    pub length: f64,
    pub work: Work,
    pub surface: Surface,
    pub name: String,
    pub uses: Vec<Use>,
    pub rate: Rate,
    pub area: f64,
    pub quantity: f64,
    pub pieces: Option<u64>,
    pub litres: Option<f64>,
    pub approximate: bool,
    pub cost: f64,
    /// Cost of units already paid for at the historical price.
    pub paid: f64,
    pub labour: f64,
}
impl Material {
    pub fn key(&self) -> String {
        key(self.work, &self.surface, self.profile)
    }
    pub fn total(&self) -> f64 {
        cents(self.cost + self.labour)
    }
    pub fn area_with_waste(&self) -> f64 {
        self.area * (1. + self.rate.waste / 100.)
    }
    /// A purchase of one pack of six must not be silently treated as
    /// one pack of twelve or one square metre after a change of unit.
    pub fn order_key(&self) -> String {
        let r = &self.rate;
        let variant = match r.unit {
            Unit::Tile | Unit::Pack => format!(
                "{:?}/{}x{}/{}/whole",
                r.unit,
                r.tile[0],
                r.tile[1],
                if r.unit == Unit::Pack { r.per_pack } else { 1 }
            ),
            Unit::Tin => format!("Tin/{}/whole", r.litres_per_tin),
            other => format!("{other:?}"),
        };
        format!("{}/{variant}", self.key())
    }

    fn price(&mut self, budget: &Budget, factor: f64) {
        self.measure_quantity();
        let rate = &self.rate;
        let supply = budget.supplies.get(&self.order_key());
        let needed = supply.map_or(self.quantity, |s| {
            (self.quantity - s.owned - s.bought).max(0.)
        });
        self.paid = supply.map_or(0., |s| cents(s.bought * s.paid_price * factor));
        self.cost = cents(self.paid + cents(needed * rate.price * factor));
        let fitted = if rate.unit == Unit::Metre {
            self.length
        } else {
            self.area
        };
        self.labour = cents(fitted * rate.labour * factor);
    }

    fn measure_quantity(&mut self) {
        self.pieces = None;
        self.litres = None;
        self.approximate = false;
        let rate = &self.rate;
        if rate.unit == Unit::Metre {
            self.quantity = self.length * (1. + rate.waste / 100.);
            return;
        }
        let area = self.area_with_waste();
        if rate.tile[0] > 0. && !matches!(rate.unit, Unit::Tin | Unit::Litre) {
            let grid = self.uses.iter().map(|u| u.pieces).sum::<Option<u64>>();
            let net = area * 1e6 / (rate.tile[0] * rate.tile[1]);
            self.approximate = rate.count_cuts && grid.is_none();
            let raw = if rate.count_cuts {
                grid.map_or(net, |n| n as f64 * (1. + rate.waste / 100.))
            } else {
                net
            };
            self.pieces = Some(ceil(raw));
        }
        let litres = area * rate.coats as f64 / rate.coverage;
        if matches!(rate.unit, Unit::Litre | Unit::Tin) {
            self.litres = Some(litres);
        }
        self.quantity = match rate.unit {
            Unit::SquareMetre => area,
            Unit::Metre => unreachable!(),
            Unit::Tile => self.pieces.unwrap_or_default() as f64,
            Unit::Pack => self
                .pieces
                .unwrap_or_default()
                .div_ceil(rate.per_pack as u64) as f64,
            Unit::Litre => litres,
            Unit::Tin => ceil(litres / rate.litres_per_tin) as f64,
        };
    }
}
#[derive(Debug, Default, PartialEq)]
pub struct Estimate {
    outside: Option<bool>,
    pub materials: BTreeMap<String, Material>,
    pub floors: f64,
    pub walls: f64,
    pub ceilings: f64,
    pub furniture: f64,
    pub material: f64,
    pub labour: f64,
    pub tax: f64,
    pub expenses: f64,
    pub target: f64,
    pub spent: f64,
    pub paid_tax: f64,
    pub lines: Vec<Line>,
}
impl Estimate {
    pub fn total(&self) -> f64 {
        cents(self.subtotal() + self.tax)
    }
    pub fn subtotal(&self) -> f64 {
        cents(self.material + self.labour + self.furniture + self.expenses)
    }

    /// Refresh prices and purchases on the same plan. This avoids clipping
    /// every floor and tracing every tile for each keystroke in the dialog.
    /// After editing geometry or finishes, start with a new estimate.
    pub fn refresh_budget(&mut self, p: &Project) {
        if self.outside != Some(p.pricing.outside) {
            *self = p.budget_estimate();
            return;
        }
        for (key, material) in &mut self.materials {
            let rate = p.takeoff_rate(key, material.work, &material.surface);
            if rate.cut_grid() != material.rate.cut_grid() {
                *self = p.budget_estimate();
                return;
            }
            material.rate = rate;
        }
        // Keep only the measurements, discarding every monetary aggregate.
        *self = Self {
            outside: self.outside,
            materials: std::mem::take(&mut self.materials),
            floors: self.floors,
            walls: self.walls,
            ceilings: self.ceilings,
            ..Self::default()
        };
        self.price(p, p.pricing.budget.exchange.factor());
    }

    fn price(&mut self, p: &Project, factor: f64) {
        for m in self.materials.values_mut() {
            m.price(&p.pricing.budget, factor);
            self.material += m.cost;
            self.labour += m.labour;
        }
        self.material = cents(self.material);
        self.labour = cents(self.labour);
        self.inventory(p, factor);
    }
}
fn ceil(n: f64) -> u64 {
    (n - 1e-9).ceil().max(0.) as u64
}
pub(crate) fn cents(n: f64) -> f64 {
    (n * 100.).round() / 100.
}

impl Project {
    fn material<'a>(
        &self,
        estimate: &'a mut Estimate,
        work: Work,
        s: &Surface,
        profile: Option<[f64; 2]>,
    ) -> &'a mut Material {
        let key = key(work, s, profile);
        estimate.materials.entry(key.clone()).or_insert_with(|| {
            let name = s
                .product
                .as_ref()
                .map(|p| p.name.clone())
                .or_else(|| {
                    s.texture
                        .as_ref()
                        .and_then(|k| self.assets.get(k))
                        .map(|a| a.name.clone())
                })
                .unwrap_or_else(|| s.finish.label().to_string());
            Material {
                surface: s.clone(),
                name,
                profile,
                length: 0.,
                rate: self.takeoff_rate(&key, work, s),
                work,
                uses: vec![],
                area: 0.,
                quantity: 0.,
                pieces: None,
                litres: None,
                approximate: false,
                cost: 0.,
                paid: 0.,
                labour: 0.,
            }
        })
    }
    fn takeoff_rate(&self, key: &str, work: Work, s: &Surface) -> Rate {
        self.pricing.materials.get(key).cloned().unwrap_or_else(|| {
            if work == Work::Baseboard {
                return Rate {
                    unit: Unit::Metre,
                    waste: self.pricing.waste,
                    ..Default::default()
                };
            }
            let tile = s.piece_size().unwrap_or([0.; 2]);
            Rate {
                price: match work {
                    Work::Floor => self.floor_cost,
                    Work::Wall => self.paint_cost,
                    Work::Ceiling => self.pricing.ceiling,
                    Work::Baseboard => 0.,
                },
                labour: self.pricing.labour,
                waste: self.pricing.waste,
                tile,
                ..Rate::default()
            }
        })
    }
    pub fn estimate(&self) -> Estimate {
        self.estimate_at(1.)
    }

    /// Round each line in the selected reporting currency, as in the CSV.
    pub fn budget_estimate(&self) -> Estimate {
        self.estimate_at(self.pricing.budget.exchange.factor())
    }

    fn estimate_at(&self, factor: f64) -> Estimate {
        let mut estimate = Estimate {
            outside: Some(self.pricing.outside),
            ..Default::default()
        };
        let stairs = self.stair_links(false);
        let mut budget = 4_000_000;
        for (index, l) in self.levels.iter().enumerate() {
            let mut add = |work: Work,
                           s: &Surface,
                           room: Option<Id>,
                           wall: Option<(Id, WallSide)>,
                           rings: Vec<Vec<Point>>| {
                let net = signed_area(&rings[0]).abs()
                    - rings[1..]
                        .iter()
                        .map(|ring| signed_area(ring).abs())
                        .sum::<f64>();
                let area = net.max(0.) / 1e6;
                if area < 1e-10 {
                    return;
                }
                match work {
                    Work::Floor => estimate.floors += area,
                    Work::Wall => estimate.walls += area,
                    Work::Ceiling => estimate.ceilings += area,
                    Work::Baseboard => unreachable!(),
                }
                let m = self.material(&mut estimate, work, s, None);
                m.area += area;
                let pieces = m
                    .rate
                    .cut_grid()
                    .and_then(|tile| tiles::count_mapped(rings, tile, &mut budget, s, work));
                m.uses.push(Use {
                    length: 0.,
                    level: index,
                    room,
                    wall,
                    area,
                    pieces,
                })
            };
            let cuts = self.construction_cuts(l);
            for r in &l.rooms {
                if !r.floor_hidden {
                    for plate in cuts.plates(l, r, false, &stairs) {
                        add(
                            Work::Floor,
                            &r.surface,
                            Some(r.id),
                            None,
                            plate.into_rings(),
                        );
                    }
                }
                if let Some(s) = &r.ceiling {
                    let (lo, hi) = bounds(r.points.iter().copied()).unwrap_or_default();
                    let slope = (r.slope / (hi.x - lo.x).max(1.)).hypot(1.);
                    for plate in cuts.plates(l, r, true, &stairs) {
                        let mut rings = plate.into_rings();
                        for p in rings.iter_mut().flatten() {
                            p.x = (p.x - lo.x) * slope;
                        }
                        add(Work::Ceiling, s, Some(r.id), None, rings)
                    }
                }
            }
            let walls = l.wall_runs();
            for w in &l.walls {
                for &run in &walls[&w.id] {
                    if !self.pricing.outside && run.room.is_none() {
                        continue;
                    }
                    let face = run
                        .room
                        .and_then(|id| l.room(id)?.wall_finishes.get(&w.id))
                        .unwrap_or_else(|| w.face(run.side));
                    add(
                        Work::Wall,
                        face,
                        run.room,
                        Some((w.id, run.side)),
                        wall_area(w, run, &cuts),
                    );
                }
            }
            for w in &l.walls {
                self.measure_trim(&mut estimate, index, w, &walls[&w.id], &cuts);
            }
        }
        estimate.price(self, factor);
        estimate
    }
}

/// Flatten a sloping or curved strip at the radius of the finished face.
/// A junction may fall in an opening. Only deduct the part inside this strip.
fn wall_area(w: &Wall, run: WallRun, cuts: &ThroughCuts) -> Vec<Vec<Point>> {
    let factor = w.face_scale(run.side);
    let span = (run.to - run.from) * factor;
    let mut rings = vec![vec![
        Point::ZERO,
        pt(span, 0.),
        pt(span, w.height_at(run.to)),
        pt(0., w.height_at(run.from)),
    ]];
    for c in cuts.removed(w, run.from, run.to) {
        let a = (c.left - run.from) * factor;
        let b = (c.right - run.from) * factor;
        rings.push(vec![
            pt(a, c.bottom),
            pt(b, c.end_bottom),
            pt(b, c.top[1]),
            pt(a, c.top[0]),
        ]);
    }
    for o in &w.openings {
        let (start, end) = o.range();
        if start >= run.to || end <= run.from {
            continue;
        }
        let mut outline = o.outline();
        if outline.is_empty() {
            outline = rectangle(
                pt(o.offset, o.sill + o.height * 0.5),
                pt(o.width, o.height),
                0.,
            )
            .to_vec();
        }
        for (limit, lower) in [(run.from, true), (run.to, false)] {
            if (lower && limit <= start) || (!lower && limit >= end) {
                continue;
            }
            let mut clipped = vec![];
            for (a, b) in edges(&outline) {
                let inside = |x: f64| if lower { x >= limit } else { x <= limit };
                if inside(a.x) {
                    clipped.push(a)
                }
                if inside(a.x) != inside(b.x) {
                    clipped.push(a.lerp(b, (limit - a.x) / (b.x - a.x)));
                }
            }
            outline = clipped;
        }
        if outline.len() >= 3 {
            for p in &mut outline {
                p.x = (p.x - run.from) * factor;
            }
            rings.push(outline);
        }
    }
    // True distance along this wall face. Unmapped grids start at each
    // run's minimum, while explicit offsets use the wall's fixed origin.
    for p in rings.iter_mut().flatten() {
        p.x += run.from * factor;
    }
    rings
}
