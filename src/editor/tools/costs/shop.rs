use super::*;
use home_model::estimate::Budget;

#[derive(Clone, Copy, PartialEq, Default)]
enum Category {
    #[default]
    All,
    Furniture,
    Materials,
    Expenses,
}

impl Category {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All items",
            Self::Furniture => "Furniture and fittings",
            Self::Materials => "Materials",
            Self::Expenses => "Expenses",
        }
    }

    fn from(id: &LineId) -> Self {
        match id {
            LineId::Object(_) => Self::Furniture,
            LineId::Material(_) => Self::Materials,
            LineId::Expense(_) => Self::Expenses,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Filter {
    #[default]
    Any,
    ByStatus(Status),
    Missing,
    Unpaid,
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Self::Any => "All statuses",
            Self::ByStatus(s) => s.label(),
            Self::Missing => "No price",
            Self::Unpaid => "Still to pay",
        }
    }
    fn matches(self, line: &Line) -> bool {
        match self {
            Self::Any => true,
            Self::ByStatus(Status::Needed) => line.status() == Status::Needed,
            Self::ByStatus(Status::Owned) => line.owned > 0.,
            Self::ByStatus(Status::Purchased) => line.bought > 0.,
            Self::Missing => line.status() == Status::Needed && line.price == 0.,
            Self::Unpaid => line.outstanding() > 0.,
        }
    }
}

#[derive(Default)]
pub(super) struct Filters {
    category: Category,
    filter: Filter,
    query: String,
    new_name: String,
    cache: Option<(bool, Vec<usize>, f64)>,
}

impl Filters {
    fn active(&self) -> bool {
        self.category != Category::All || self.filter != Filter::Any || !self.query.is_empty()
    }

    pub fn invalidate(&mut self) {
        self.cache = None;
    }
    pub fn furniture(&mut self) {
        self.category = Category::Furniture;
        self.invalidate();
    }
    pub fn unpriced(&mut self) {
        self.filter = Filter::Missing;
        self.invalidate();
    }

    fn controls(&mut self, ui: &mut Ui) {
        let mut changed = false;
        let mut categories = |ui: &mut Ui| {
            changed |= select(
                ui,
                "Category",
                &mut self.category,
                &[
                    Category::All,
                    Category::Furniture,
                    Category::Materials,
                    Category::Expenses,
                ],
                Category::label,
            );
        };
        let mut state_changed = false;
        let mut statuses = |ui: &mut Ui| {
            state_changed |= select(
                ui,
                "Purchase status",
                &mut self.filter,
                &[
                    Filter::Any,
                    Filter::ByStatus(Status::Needed),
                    Filter::ByStatus(Status::Purchased),
                    Filter::ByStatus(Status::Owned),
                    Filter::Missing,
                    Filter::Unpaid,
                ],
                Filter::label,
            );
        };
        let mut query_changed = false;
        let mut search = |ui: &mut Ui| {
            query_changed |= entry(
                ui,
                "Search",
                "Search items or suppliers",
                &mut self.query,
                128,
                false,
            );
        };
        if ui.available_width() >= 555. {
            ui.columns(3, |cols| {
                search(&mut cols[0]);
                categories(&mut cols[1]);
                statuses(&mut cols[2]);
            });
        } else {
            search(ui);
            ui.columns(2, |cols| {
                categories(&mut cols[0]);
                statuses(&mut cols[1]);
            });
        }
        if changed || query_changed || state_changed {
            self.invalidate();
        }
    }

    fn update(&mut self, p: &Project, e: &Estimate, expenses: bool) {
        if self
            .cache
            .as_ref()
            .is_some_and(|(exp, ..)| *exp == expenses)
        {
            return;
        }
        let cat = if expenses {
            Category::Expenses
        } else {
            self.category
        };
        let filter = if expenses { Filter::Any } else { self.filter };
        let search = if expenses {
            String::new()
        } else {
            catalog::search_text(self.query.trim())
        };
        let mut rows = Vec::new();
        let mut sum = 0.;
        for (i, line) in e.lines.iter().enumerate() {
            if (cat != Category::All && Category::from(&line.id) != cat) || !filter.matches(line) {
                continue;
            }
            if !search.is_empty() {
                let text = catalog::search_text(&format!(
                    "{} {} {} {}",
                    line.name,
                    line_title(line, e),
                    line_detail(line, p, e, false),
                    line.source.supplier
                ));
                if !search.split_whitespace().all(|word| text.contains(word)) {
                    continue;
                }
            }
            rows.push(i);
            sum += line.cost;
        }
        self.cache = Some((expenses, rows, sum));
    }
}

pub(super) fn line_title(line: &Line, e: &Estimate) -> String {
    match &line.id {
        LineId::Material(key) => material_name(&e.materials[key]),
        LineId::Expense(_) => line.name.clone(),
        LineId::Object(_) => tr(&line.name).to_owned(),
    }
}

fn line_detail(line: &Line, p: &Project, e: &Estimate, include_status: bool) -> String {
    let mut parts = Vec::new();
    if include_status
        && !(matches!(line.id, LineId::Material(_))
            && line.status() == Status::Needed
            && !line.partial())
    {
        parts.push(tr(line.label()).to_owned());
    }
    match &line.id {
        LineId::Material(key) => {
            let m = &e.materials[key];
            if line.needed() > 1e-8 && line.price == 0. && line.cost > 0. {
                parts.push(tr("No price").into());
            }
            if line.needed() > 1e-8 {
                let unit = unit_name(m, m.rate.unit, line.needed());
                parts.push(format!(
                    "{} {} {unit}",
                    tr("To buy"),
                    quantity(line.needed())
                ));
            } else {
                let unit = unit_name(m, m.rate.unit, line.quantity);
                parts.push(format!("{} {unit}", quantity(line.quantity)));
            }
            if line.outstanding() > 0. && line.needed() <= 1e-8 {
                parts.push(tr("Labour due").to_owned());
            }
            parts.push(colour(m));
        }
        LineId::Object(id) => {
            let level = &p.levels[line.level.unwrap()];
            parts.push(locale::display_name(&level.name).into());
            if let Some(item) = level.item(*id)
                && let Some(room) = level.rooms.iter().find(|r| r.contains(item.pos))
            {
                parts.push(room.name.clone());
            }
            parts.push(format!("#{id}"));
        }
        LineId::Expense(_) => {
            parts.push(format!(
                "{} × {}",
                quantity(line.quantity),
                amount(&p.pricing.budget.exchange, line.price)
            ));
            if !line.taxable {
                parts.push(tr("Tax exempt").to_owned());
            }
        }
    }
    if !line.source.supplier.trim().is_empty() {
        parts.push(line.source.supplier.clone());
    }
    parts.join("   ·   ")
}

pub(super) fn object_price<'a>(p: &'a mut Project, line: &Line) -> &'a mut f64 {
    let LineId::Object(id) = line.id else {
        unreachable!()
    };
    let l = &mut p.levels[line.level.unwrap()];
    if line.opening {
        &mut l
            .walls
            .iter_mut()
            .flat_map(|w| &mut w.openings)
            .find(|o| o.id == id)
            .unwrap()
            .joinery
            .price
    } else {
        &mut l.items.iter_mut().find(|i| i.id == id).unwrap().price
    }
}

pub(super) fn set_order(p: &mut Project, id: Id, order: Order) {
    if order == Order::default() {
        p.pricing.budget.items.remove(&id);
    } else {
        p.pricing.budget.items.insert(id, order);
    }
}

fn expense_mut(p: &mut Project, id: Id) -> &mut Expense {
    p.pricing
        .budget
        .expenses
        .iter_mut()
        .find(|e| e.id == id)
        .unwrap()
}

fn set_status(p: &mut Project, line: &Line, status: Status) {
    match line.id {
        LineId::Object(id) => set_order(
            p,
            id,
            Order {
                status,
                source: line.source.clone(),
            },
        ),
        LineId::Expense(id) => expense_mut(p, id).order.status = status,
        LineId::Material(_) => {}
    }
}

fn purchase_fields(ui: &mut Ui, money: &Exchange, unit: &mut f64, order: &mut Order) {
    ui.columns(2, |col| {
        caption(&mut col[0], "Purchase status");
        select(
            &mut col[0],
            "Purchase status",
            &mut order.status,
            &Status::ALL,
            Status::label,
        );
        let label = if order.status == Status::Purchased {
            "Paid per unit"
        } else {
            "Unit price"
        };
        if price(&mut col[1], label, unit, money) {
            order.source.checked.clear();
        }
    });
    let text = match order.status {
        Status::Owned => "Already owned items are excluded from the budget.",
        Status::Purchased => "The purchase counts towards the total and the amount spent.",
        Status::Needed => "This amount is included in the estimate and still to pay.",
    };
    ui.label(sub(text));
}

impl Draft {
    fn add_expense(&mut self, ui: &mut Ui) -> bool {
        let name = &mut self.shop.new_name;
        let mut add = false;
        ui.horizontal(|ui| {
            let room = (ui.available_width() - 112.).max(60.);
            let field = ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text(tr("Expense name, e.g. plumbing"))
                    .margin(egui::Margin::symmetric(8, 6))
                    .char_limit(128)
                    .desired_width(room),
            );
            accessibility::field(&field, "Expense name", false);
            let valid = !name.trim().is_empty()
                && self.home.pricing.budget.expenses.len() < Budget::MAX_EXPENSES;
            add = ui
                .add_enabled(valid, egui::Button::new(tr("Add")))
                .clicked()
                || valid && field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        });
        if add {
            let b = &mut self.home.pricing.budget;
            let id = b.next_expense();
            let mut item = Expense::new(id);
            item.name = name.trim().into();
            name.clear();
            b.expenses.push(item);
            self.recalc = true;
            self.edit(LineId::Expense(id));
        }
        add
    }

    pub(super) fn shopping(&mut self, ui: &mut Ui, expenses: bool) {
        if expenses {
            ui.label(title("Expenses"));
            ui.label(sub(
                "Add services, delivery or other costs that aren’t on the plan.",
            ));
            if self.add_expense(ui) {
                return;
            }
        } else {
            let mut add = false;
            ui.horizontal(|ui| {
                ui.label(title("Shopping list"));
                ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                    add = ui.button(tr("Add expense")).clicked();
                    if ui.available_width() > 200. {
                        self.find_prices_button(ui);
                    }
                });
            });
            if add {
                self.choose(Page::Expenses);
                return;
            }
            self.shop.controls(ui);
        }
        self.shop.update(&self.home, &self.summary, expenses);
        let (_, rows, sum) = self.shop.cache.as_ref().unwrap();
        if rows.is_empty() {
            ui.add_space(10.);
            if expenses {
                ui.label(sub("Enter a name above to add your first expense."));
            } else if self.summary.lines.is_empty() {
                ui.label(sub(
                    "Add furniture, materials or an expense to start your list.",
                ));
            } else {
                ui.label(sub("No items match these filters."));
                if ui.button(tr("Clear filters")).clicked() {
                    self.shop = Filters::default();
                }
            }
            return;
        }
        let money = self.money().clone();
        let mut clear = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(sub(locale::with_value(
                if rows.len() == 1 {
                    "{value} item"
                } else {
                    "{value} items"
                },
                rows.len(),
            )));
            if !expenses && self.shop.active() {
                clear = ui.small_button(tr("Clear filters")).clicked();
            }
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                ui.label(sub(format!(
                    "{}   {}",
                    tr("Before tax"),
                    amount(&money, *sum)
                )));
            });
        });
        if clear {
            self.shop = Filters::default();
            return;
        }
        ui.separator();
        let wide = ui.available_width() >= 505.;
        let mut selected = None;
        let mut status_change = None;
        ui.spacing_mut().item_spacing.y = 3.;
        let height = (ui.clip_rect().bottom() - ui.cursor().min.y - 4.).max(112.);
        egui::ScrollArea::vertical()
            .id_salt("shopping rows")
            .max_height(height)
            .auto_shrink([false, true])
            .show_rows(ui, 46., rows.len(), |ui, range| {
                for n in range {
                    let line = &self.summary.lines[rows[n]];
                    let material = if let LineId::Material(key) = &line.id {
                        Some(&self.summary.materials[key])
                    } else {
                        None
                    };
                    let name = line_title(line, &self.summary);
                    let detail = line_detail(line, &self.home, &self.summary, !wide);
                    let price =
                        if line.price == 0. && line.status() == Status::Needed && line.cost == 0. {
                            tr("No price").into()
                        } else {
                            amount(&money, line.cost)
                        };
                    ui.push_id(&line.id, |ui| {
                        let mut width = ui.available_width();
                        if wide {
                            width -= 172.;
                        }
                        ui.horizontal(|ui| {
                            let cell = ui.allocate_ui_with_layout(
                                vec2(width, 46.),
                                Flow::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(width);
                                    detail_row(
                                        ui,
                                        &name,
                                        &detail,
                                        &price,
                                        material.map(|m| m.surface.representative_color()),
                                    )
                                },
                            );
                            if cell.inner {
                                selected = Some(line.id.clone());
                            }
                            if wide {
                                if material.is_none() {
                                    let mut next = line.status();
                                    if select(
                                        ui,
                                        "Purchase status",
                                        &mut next,
                                        &Status::ALL,
                                        Status::label,
                                    ) {
                                        status_change = Some((rows[n], next));
                                    }
                                } else if ui
                                    .add_sized(
                                        vec2(ui.available_width(), 29.),
                                        egui::Button::new(tr(line.label())).truncate(),
                                    )
                                    .on_hover_text(tr("Purchase tracking"))
                                    .clicked()
                                {
                                    selected = Some(line.id.clone());
                                }
                            }
                        });
                    });
                }
            });
        if let Some((i, state)) = status_change {
            set_status(&mut self.home, &self.summary.lines[i], state);
            self.recalc = true;
        }
        if let Some(id) = selected {
            self.edit(id);
        }
    }

    pub(super) fn order(&mut self, ui: &mut Ui, key: LineId) {
        let Some(&idx) = self.indices.get(&key) else {
            return;
        };
        let money = self.money().clone();
        let line = &self.summary.lines[idx];
        let focus_invalid = std::mem::take(&mut self.focus_invalid);
        match key {
            LineId::Material(k) => self.material(ui, &k, focus_invalid),
            LineId::Object(id) => {
                ui.label(title(line_title(line, &self.summary)));
                let size = dimensions(line.size.unwrap(), self.home.imperial);
                let info = format!(
                    "{}   ·   {size}",
                    line_detail(line, &self.home, &self.summary, false)
                );
                clipped(ui, &info, FontId::proportional(14.), MUTED);
                let mut order = Order {
                    status: line.status(),
                    source: line.source.clone(),
                };
                let value = object_price(&mut self.home, line);
                let before = *value;
                purchase_fields(ui, &money, value, &mut order);
                let needed = order.status == Status::Needed;
                suppliers::source_fields(
                    ui,
                    &mut self.prices,
                    &money,
                    &mut order.source,
                    value,
                    needed,
                    focus_invalid,
                );
                if *value != before || order.status != line.status() || order.source != line.source
                {
                    set_order(&mut self.home, id, order);
                    self.recalc = true;
                }
            }
            LineId::Expense(id) => {
                ui.horizontal(|ui| {
                    ui.label(title("Edit expense"));
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button(RichText::new(tr("Remove expense")).color(RED))
                            .clicked()
                        {
                            self.confirm = true;
                        }
                    });
                });
                if self.confirm
                    && confirmation(
                        ui,
                        "Remove this expense?",
                        "Remove expense",
                        &mut self.confirm,
                    )
                {
                    self.home.pricing.budget.expenses.retain(|e| e.id != id);
                    self.recalc = true;
                    self.go(self.page, Detail::None);
                    return;
                }
                let e = expense_mut(&mut self.home, id);
                let before = e.clone();
                caption(ui, "Expense name");
                let focus_name = focus_invalid && e.name.trim().is_empty();
                entry(
                    ui,
                    "Expense name",
                    "Expense name",
                    &mut e.name,
                    128,
                    focus_name,
                );
                purchase_fields(ui, &money, &mut e.price, &mut e.order);
                ui.columns(2, |c| {
                    decimal(&mut c[0], "Quantity", &mut e.quantity, 0.001..=1e6, "", 3);
                    c[1].checkbox(&mut e.taxable, tr("Apply project tax"));
                    clipped(&mut c[1], &amount(&money, line.cost), bold(16.), INK);
                });
                let needed = e.order.status == Status::Needed;
                suppliers::source_fields(
                    ui,
                    &mut self.prices,
                    &money,
                    &mut e.order.source,
                    &mut e.price,
                    needed,
                    focus_invalid && !focus_name,
                );
                self.recalc |= *e != before;
            }
        }
    }
}
