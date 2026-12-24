//! Inventory and purchasing are separate from visibility. The same records
//! drive the cost window, the shopping CSV and the assistant's estimate.
use super::*;
use std::collections::BTreeSet;

fn text_ok(text: &str, max: usize) -> bool {
    text.len() <= max && !text.chars().any(char::is_control)
}

pub fn valid_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|c| c.is_ascii_uppercase())
}

/// Existing object prices, measured rates and budget targets stay in EUR.
/// Currency changes never repeatedly round or rescale the stored values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Exchange {
    pub code: String,
    pub per_euro: BTreeMap<String, f64>,
}

impl Default for Exchange {
    fn default() -> Self {
        Self {
            code: "EUR".into(),
            per_euro: BTreeMap::new(),
        }
    }
}

impl Exchange {
    pub fn rate(&self, code: &str) -> Option<f64> {
        if code == "EUR" {
            Some(1.)
        } else {
            self.per_euro.get(code).copied()
        }
    }

    pub fn factor(&self) -> f64 {
        self.rate(&self.code).unwrap_or(1.)
    }

    pub fn select(&mut self, code: &str, per_euro: f64) -> Result<()> {
        let code = code.trim().to_ascii_uppercase();
        if !valid_code(&code) {
            return Err("Use a three-letter currency code.".into());
        }
        if code != "EUR" {
            if !(0.000001..=1e9).contains(&per_euro) {
                return Err("Enter the value of one euro in this currency.".into());
            }
            if self.per_euro.len() >= 128 && !self.per_euro.contains_key(&code) {
                return Err("This project already has 128 exchange rates.".into());
            }
            self.per_euro.insert(code.clone(), per_euro);
        }
        self.code = code;
        Ok(())
    }

    pub fn suffix(&self) -> String {
        match self.code.as_str() {
            "EUR" => " €".into(),
            "GBP" => " £".into(),
            _ => format!(" {}", self.code),
        }
    }

    pub fn format(&self, euros: f64) -> String {
        format!("{:.2}{}", cents(euros * self.factor()), self.suffix())
    }

    fn valid(&self) -> bool {
        self.per_euro.len() <= 128
            && self.rate(&self.code).is_some()
            && self.per_euro.iter().all(|(code, rate)| {
                valid_code(code) && code != "EUR" && (0.000001..=1e9).contains(rate)
            })
    }
}

/// A project can describe a supplier but never contains executable fetch
/// instructions, authentication headers or an automatic refresh setting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Source {
    pub supplier: String,
    pub url: String,
    pub feed: String,
    pub checked: String,
}

impl Source {
    pub fn endpoint(&self) -> &str {
        if self.feed.is_empty() {
            &self.url
        } else {
            &self.feed
        }
    }

    pub fn parse_url(value: &str) -> Result<url::Url> {
        let error = "Use an HTTP or HTTPS link without login details.";
        if !text_ok(value, 2048)
            || value.contains([' ', '\\'])
            || !value.to_ascii_lowercase().starts_with("https://")
                && !value.to_ascii_lowercase().starts_with("http://")
        {
            return Err(error.into());
        }
        let url = url::Url::parse(value).map_err(|_| error)?;
        if !url.has_host() || !url.username().is_empty() || url.password().is_some() {
            return Err(error.into());
        }
        Ok(url)
    }

    pub fn validate(&self) -> Result<()> {
        if !text_ok(&self.supplier, 512) || !text_ok(&self.checked, 40) {
            return Err("Check the supplier details.".into());
        }
        for link in [&self.url, &self.feed] {
            if !link.is_empty() {
                Self::parse_url(link)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Needed,
    Purchased,
    Owned,
}

impl Status {
    pub const ALL: [Status; 3] = [Self::Needed, Self::Purchased, Self::Owned];

    pub fn label(self) -> &'static str {
        match self {
            Self::Needed => "To buy",
            Self::Purchased => "Purchased",
            Self::Owned => "Already owned",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Order {
    pub status: Status,
    pub source: Source,
}

/// Store the quantity acquired, not a blanket flag on a finish. Adding
/// another room can require more of a material already purchased.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Supply {
    pub source: Source,
    pub owned: f64,
    pub bought: f64,
    pub paid_price: f64,
    pub labour_paid: bool,
}

impl Supply {
    fn validate(&self, key: &str) -> Result<()> {
        self.source.validate()?;
        if !(0.0..=1e9).contains(&self.paid_price)
            || [self.owned, self.bought]
                .iter()
                .any(|q| !(0.0..=1e12).contains(q) || (key.ends_with("/whole") && q.fract() != 0.))
        {
            return Err("Check the quantities and purchase price.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expense {
    pub id: Id,
    pub name: String,
    pub quantity: f64,
    pub price: f64,
    pub taxable: bool,
    #[serde(default)]
    pub order: Order,
}

impl Expense {
    pub fn new(id: Id) -> Self {
        Self {
            id,
            name: String::new(),
            quantity: 1.,
            price: 0.,
            taxable: true,
            order: Order::default(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() || !text_ok(&self.name, 512) {
            return Err("Enter an expense name.".into());
        }
        if self.id == 0
            || !(0.001..=1e6).contains(&self.quantity)
            || !(0.0..=1e9).contains(&self.price)
        {
            return Err("Check the expense quantity and price.".into());
        }
        self.order.source.validate()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Budget {
    pub exchange: Exchange,
    pub target: f64,
    pub items: BTreeMap<Id, Order>,
    pub supplies: BTreeMap<String, Supply>,
    pub expenses: Vec<Expense>,
}

impl Budget {
    pub const MAX_EXPENSES: usize = 4096;

    pub(super) fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn validate(&self) -> Result<()> {
        if !self.exchange.valid() || !(0.0..=1e12).contains(&self.target) {
            return Err("Check the currency and budget target.".into());
        }
        if self.items.len() > 100_000
            || self.supplies.len() > 16384
            || self.expenses.len() > Self::MAX_EXPENSES
        {
            return Err("Too many shopping list entries.".into());
        }
        for (&id, order) in &self.items {
            if id == 0 {
                return Err("Invalid shopping list item.".into());
            }
            order.source.validate()?;
        }
        for (key, supply) in &self.supplies {
            if key.is_empty() || !text_ok(key, 768) {
                return Err("Invalid material order.".into());
            }
            supply.validate(key)?;
        }
        let mut ids = BTreeSet::new();
        for expense in &self.expenses {
            expense.validate()?;
            if !ids.insert(expense.id) {
                return Err("Duplicate expense.".into());
            }
        }
        Ok(())
    }

    /// Prices edited directly in Inspect no longer represent the last quote.
    pub fn forget_quote(&mut self, id: Id) {
        if let Some(order) = self.items.get_mut(&id) {
            order.source.checked.clear();
        }
    }

    pub fn next_expense(&self) -> Id {
        let used: BTreeSet<_> = self.expenses.iter().map(|e| e.id).collect();
        (1..).find(|id| !used.contains(id)).unwrap()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineId {
    Object(Id),
    Material(String),
    Expense(Id),
}

/// All money fields on an estimate and its lines are in the same currency.
/// Line totals include installation. Tax is charged only once, on the sum.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: LineId,
    pub name: String,
    pub level: Option<usize>,
    pub opening: bool,
    pub size: Option<[f64; 3]>,
    pub quantity: f64,
    pub owned: f64,
    pub bought: f64,
    pub price: f64,
    pub cost: f64,
    pub paid: f64,
    pub taxable: bool,
    pub source: Source,
}

impl Line {
    pub fn needed(&self) -> f64 {
        (self.quantity - self.owned - self.bought).max(0.)
    }

    pub fn outstanding(&self) -> f64 {
        cents(self.cost - self.paid)
    }

    pub fn status(&self) -> Status {
        if self.needed() > 1e-8 {
            Status::Needed
        } else if self.bought > 0. {
            Status::Purchased
        } else {
            Status::Owned
        }
    }

    pub fn partial(&self) -> bool {
        self.needed() > 1e-8 && self.bought + self.owned > 0.
    }

    pub fn label(&self) -> &'static str {
        if self.partial() {
            "Partly covered"
        } else {
            self.status().label()
        }
    }

    fn from_order(id: LineId, name: String, qty: f64, price: f64, order: &Order) -> Self {
        let cost = if order.status == Status::Owned {
            0.
        } else {
            cents(qty * price)
        };
        let purchased = order.status == Status::Purchased;
        Self {
            id,
            name,
            level: None,
            opening: false,
            size: None,
            quantity: qty,
            owned: if order.status == Status::Owned {
                qty
            } else {
                0.
            },
            bought: if purchased { qty } else { 0. },
            price,
            cost,
            paid: if purchased { cost } else { 0. },
            taxable: true,
            source: order.source.clone(),
        }
    }
}

impl Estimate {
    pub fn outstanding(&self) -> f64 {
        cents(self.total() - self.spent)
    }

    pub fn balance(&self) -> Option<f64> {
        (self.target > 0.).then(|| cents(self.target - self.total()))
    }

    pub(super) fn inventory(&mut self, project: &Project, factor: f64) {
        let budget = &project.pricing.budget;
        let default = Order::default();
        for (index, l) in project.levels.iter().enumerate() {
            let openings = l.walls.iter().flat_map(|w| {
                w.openings
                    .iter()
                    // A plain passage has no product. Doors and windows
                    // still need a quote even when their price is unknown.
                    .filter(|o| {
                        o.kind != OpeningKind::Passage
                            || o.joinery.price > 0.
                            || budget.items.contains_key(&o.id)
                    })
                    .map(move |o| {
                        (
                            o.id,
                            o.label(),
                            o.joinery.price,
                            [o.width, w.thickness, o.height],
                            true,
                        )
                    })
            });
            let furniture = l.items.iter().map(|item| {
                (
                    item.id,
                    item.name.clone(),
                    item.price,
                    [item.width, item.depth, item.height],
                    false,
                )
            });
            for (id, name, price, size, opening) in furniture.chain(openings) {
                let order = budget.items.get(&id).unwrap_or(&default);
                let mut line =
                    Line::from_order(LineId::Object(id), name, 1., price * factor, order);
                line.level = Some(index);
                line.opening = opening;
                line.size = Some(size);
                self.furniture += line.cost;
                self.lines.push(line);
            }
        }
        for (key, m) in &self.materials {
            let supply = budget
                .supplies
                .get(&m.order_key())
                .cloned()
                .unwrap_or_default();
            self.lines.push(Line {
                id: LineId::Material(key.clone()),
                name: m.name.clone(),
                level: None,
                opening: false,
                size: None,
                quantity: m.quantity,
                owned: supply.owned,
                bought: supply.bought,
                price: m.rate.price * factor,
                cost: m.total(),
                paid: cents(m.paid + if supply.labour_paid { m.labour } else { 0. }),
                taxable: true,
                source: supply.source,
            });
        }
        for e in &budget.expenses {
            let mut line = Line::from_order(
                LineId::Expense(e.id),
                e.name.clone(),
                e.quantity,
                e.price * factor,
                &e.order,
            );
            line.taxable = e.taxable;
            self.expenses += line.cost;
            self.lines.push(line);
        }
        self.furniture = cents(self.furniture);
        self.expenses = cents(self.expenses);
        self.target = cents(budget.target * factor);
        let mut taxable = 0.;
        let mut taxed_paid = 0.;
        for line in &self.lines {
            self.spent += line.paid;
            if line.taxable {
                taxable += line.cost;
                taxed_paid += line.paid;
            }
        }
        let tax = project.pricing.tax;
        self.tax = cents(cents(taxable) * tax / 100.);
        self.paid_tax = cents(cents(taxed_paid) * tax / 100.);
        self.spent = cents(self.spent + self.paid_tax);
    }
}
