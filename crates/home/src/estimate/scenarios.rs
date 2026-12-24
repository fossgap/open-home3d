//! A budget scenario keeps prices and purchasing decisions. Compare against
//! the current plan so a room edit affects every alternative consistently.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    floor: f64,
    paint: f64,
    pricing: Pricing,
    prices: BTreeMap<Id, f64>,
}

impl Scenario {
    pub const LIMIT: usize = 24;

    pub fn capture(p: &Project, name: String) -> Self {
        let mut prices = BTreeMap::new();
        for level in &p.levels {
            prices.extend(level.items.iter().map(|item| (item.id, item.price)));
            prices.extend(
                level
                    .walls
                    .iter()
                    .flat_map(|w| &w.openings)
                    .map(|o| (o.id, o.joinery.price)),
            );
        }
        Self {
            name,
            floor: p.floor_cost,
            paint: p.paint_cost,
            pricing: p.pricing.clone(),
            prices,
        }
    }

    /// Retain the reporting currency and prices of objects added since capture.
    pub fn restore(&self, p: &mut Project) {
        let mut pricing = self.pricing.clone();
        pricing.budget.exchange = p.pricing.budget.exchange.clone();
        for (&id, order) in &p.pricing.budget.items {
            if !self.prices.contains_key(&id) {
                pricing.budget.items.insert(id, order.clone());
            }
        }
        p.floor_cost = self.floor;
        p.paint_cost = self.paint;
        p.pricing = pricing;
        for l in &mut p.levels {
            for i in &mut l.items {
                if let Some(price) = self.prices.get(&i.id) {
                    i.price = *price;
                }
            }
            for o in l.walls.iter_mut().flat_map(|w| &mut w.openings) {
                if let Some(price) = self.prices.get(&o.id) {
                    o.joinery.price = *price;
                }
            }
        }
    }

    pub fn compare(&self, p: &Project) -> Estimate {
        let mut draft = p.clone();
        self.restore(&mut draft);
        draft.budget_estimate()
    }
}

impl Project {
    pub fn check_scenario_name(&self, name: &str, except: Option<usize>) -> Result<()> {
        if name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return Err("Enter a short scenario name.".into());
        }
        let name = name.trim().to_lowercase();
        if self
            .cost_scenarios
            .iter()
            .enumerate()
            .any(|(i, s)| Some(i) != except && s.name.trim().to_lowercase() == name)
        {
            return Err("A scenario with this name already exists.".into());
        }
        if except.is_none() && self.cost_scenarios.len() >= Scenario::LIMIT {
            return Err("This project already has 24 scenarios.".into());
        }
        Ok(())
    }

    pub fn save_scenario(&mut self, name: &str) -> Result<()> {
        self.check_scenario_name(name, None)?;
        self.pricing.budget.validate()?;
        self.cost_scenarios
            .push(Scenario::capture(self, name.trim().to_owned()));
        Ok(())
    }

    pub(crate) fn validate_scenarios(&self) -> Result<()> {
        if self.cost_scenarios.len() > Scenario::LIMIT {
            return Err("Too many budget scenarios.".into());
        }
        let mut names = BTreeSet::new();
        for scenario in &self.cost_scenarios {
            let name = scenario.name.trim().to_lowercase();
            if name.is_empty()
                || scenario.name.len() > 256
                || scenario.name.chars().any(char::is_control)
                || !names.insert(name)
                || !scenario.pricing.valid()
                || !(0.0..=1e9).contains(&scenario.floor)
                || !(0.0..=1e9).contains(&scenario.paint)
                || scenario
                    .prices
                    .iter()
                    .any(|(&id, price)| id == 0 || !(0.0..=1e10).contains(price))
            {
                return Err("Invalid budget scenario.".into());
            }
        }
        Ok(())
    }
}
