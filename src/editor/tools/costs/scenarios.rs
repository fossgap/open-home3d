use super::*;

/// Keep only the amounts for comparisons. Large projects have many detailed
/// measurement rows which are never needed by this view.
#[derive(Clone, Copy)]
struct Totals {
    rows: [(&'static str, Option<f64>); 10],
    total: f64,
}

impl From<&Estimate> for Totals {
    fn from(e: &Estimate) -> Self {
        Self {
            total: e.total(),
            rows: [
                ("Furniture and fittings", Some(e.furniture)),
                ("Materials", Some(e.material)),
                ("Labour", Some(e.labour)),
                ("Expenses", Some(e.expenses)),
                ("Tax", Some(e.tax)),
                ("Estimated total", Some(e.total())),
                ("Spent", Some(e.spent)),
                ("Still to pay", Some(e.outstanding())),
                ("Budget target", e.balance().map(|_| e.target)),
                ("Budget remaining", e.balance()),
            ],
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Use,
    Update,
    Remove,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Use => "Use scenario",
            Self::Update => "Update from current",
            Self::Remove => "Delete scenario",
        }
    }

    fn prompt(self) -> &'static str {
        match self {
            Self::Use => {
                "Replace current rates, prices, target, purchases and expenses with this scenario?"
            }
            Self::Update => "Replace this saved scenario with the current budget?",
            Self::Remove => "Delete this scenario?",
        }
    }
}

#[derive(Default)]
pub(super) struct Comparison {
    name: String,
    edited: String,
    confirm: Option<Action>,
    totals: Vec<Totals>,
}

impl Comparison {
    pub fn reset(&mut self) {
        self.edited.clear();
        self.confirm = None;
    }
    pub fn invalidate(&mut self) {
        self.totals.clear();
    }
    fn compute(&mut self, p: &Project) {
        if self.totals.len() != p.cost_scenarios.len() {
            let mut estimate = Estimate::default();
            self.totals = p
                .cost_scenarios
                .iter()
                .map(|s| {
                    let mut draft = p.clone();
                    s.restore(&mut draft);
                    estimate.refresh_budget(&draft);
                    Totals::from(&estimate)
                })
                .collect();
        }
    }
}

fn difference(money: &Exchange, delta: f64) -> String {
    if delta.abs() < 0.005 {
        tr("Same total").into()
    } else {
        let template = if delta > 0. {
            "{value} more"
        } else {
            "{value} less"
        };
        locale::with_value(template, amount(money, delta.abs()))
    }
}

fn compare(ui: &mut Ui, money: &Exchange, current: Totals, saved: Totals) {
    let table_row = |ui: &mut Ui,
                     label: &str,
                     values: [String; 2],
                     strong: bool,
                     alert: [bool; 2]| {
        ui.horizontal(|ui| {
            let width = ui.available_width();
            let gap = ui.spacing().item_spacing.x;
            let name = width * 0.37;
            ui.allocate_ui_with_layout(vec2(name, 22.), Flow::left_to_right(Align::Center), |ui| {
                ui.set_width(name);
                clipped(
                    ui,
                    tr(label),
                    if strong {
                        bold(14.5)
                    } else {
                        FontId::proportional(14.5)
                    },
                    INK,
                );
            });
            for (i, text) in values.iter().enumerate() {
                let size = (width - name) / 2. - gap;
                ui.allocate_ui_with_layout(
                    vec2(size, 22.),
                    Flow::right_to_left(Align::Center),
                    |ui| {
                        ui.set_width(size);
                        let color = if alert[i] {
                            RED
                        } else if strong {
                            NAVY
                        } else {
                            INK
                        };
                        clipped(
                            ui,
                            text,
                            if strong {
                                bold(15.)
                            } else {
                                FontId::proportional(14.5)
                            },
                            color,
                        );
                    },
                );
            }
        });
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 3.;
        table_row(
            ui,
            "Cost breakdown",
            [tr("Current").into(), tr("Scenario").into()],
            true,
            [false; 2],
        );
        ui.separator();
        for ((key, left), (_, right)) in current.rows.into_iter().zip(saved.rows) {
            if left.is_none() && right.is_none() {
                continue;
            }
            if key == "Estimated total" || key == "Budget target" {
                ui.separator();
            }
            let values = [left, right].map(|v| v.map_or_else(|| "—".into(), |x| amount(money, x)));
            let alert = [left, right].map(|v| v.is_some_and(|x| x < 0.));
            table_row(ui, key, values, key == "Estimated total", alert);
        }
    });
}

impl Draft {
    pub(super) fn scenarios(&mut self, ui: &mut Ui) {
        ui.label(title("Budget scenarios"));
        ui.label(sub("Save the current budget, then change prices or purchases. All scenarios use the current floor plan and currency."));
        ui.add_space(3.);
        let name = &mut self.comparisons.name;
        let mut save = false;
        ui.horizontal(|ui| {
            let room = (ui.available_width() - 205.).max(80.);
            let input = ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text(tr("Scenario name"))
                    .char_limit(64)
                    .margin(egui::Margin::symmetric(8, 6))
                    .desired_width(room),
            );
            accessibility::field(&input, "Scenario name", false);
            if input.changed() {
                self.notice.clear();
            }
            save = ui
                .add_enabled(
                    !name.trim().is_empty(),
                    egui::Button::new(tr("Save current budget")),
                )
                .clicked()
                || !name.trim().is_empty()
                    && input.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter));
        });
        if save {
            match self.home.save_scenario(name) {
                Ok(()) => {
                    name.clear();
                    self.notice.clear();
                }
                Err(e) => self.notice = e,
            }
        }
        let current = self.summary.total();
        ui.add_space(7.);
        pair(ui, "Current budget", &amount(self.money(), current), NAVY);
        if self.home.cost_scenarios.is_empty() {
            ui.label(sub("Save a first scenario to compare alternatives here."));
            return;
        }
        self.comparisons.compute(&self.home);
        section(ui, "Saved scenarios");
        let mut selected = None;
        for (i, scenario) in self.home.cost_scenarios.iter().enumerate() {
            let other = self.comparisons.totals[i].total;
            let desc = difference(self.money(), other - current);
            if detail_row(
                ui,
                &scenario.name,
                &desc,
                &amount(self.money(), other),
                None,
            ) {
                selected = Some(i);
            }
        }
        if let Some(i) = selected {
            self.go(Page::Scenarios, Detail::Scenario(i));
            self.comparisons.edited = self.home.cost_scenarios[i].name.clone();
        }
    }

    pub(super) fn scenario(&mut self, ui: &mut Ui, index: usize) {
        self.comparisons.compute(&self.home);
        let saved = self.comparisons.totals[index];
        let current = Totals::from(&self.summary);
        let name = self.home.cost_scenarios[index].name.clone();
        ui.horizontal(|ui| {
            let room = (ui.available_width() - 130.).max(70.);
            let draft = &mut self.comparisons.edited;
            let field = ui.add(
                egui::TextEdit::singleline(draft)
                    .char_limit(64)
                    .desired_width(room)
                    .font(bold(15.))
                    .margin(egui::Margin::symmetric(8, 6)),
            );
            accessibility::field(&field, "Scenario name", false);
            if field.changed() {
                self.notice.clear();
            }
            if ui
                .add_enabled(draft.trim() != name, egui::Button::new(tr("Rename")))
                .clicked()
            {
                match self.home.check_scenario_name(draft, Some(index)) {
                    Ok(()) => {
                        self.home.cost_scenarios[index].name = draft.trim().into();
                        self.notice.clear();
                    }
                    Err(e) => self.notice = e,
                }
            }
        });
        ui.label(sub(difference(self.money(), saved.total - current.total)));
        compare(ui, self.money(), current, saved);
        ui.add_space(5.);
        if let Some(action) = self.comparisons.confirm {
            let mut active = true;
            if confirmation(ui, action.prompt(), action.label(), &mut active) {
                match action {
                    Action::Use => {
                        let s = self.home.cost_scenarios[index].clone();
                        s.restore(&mut self.home);
                        self.recalc = true;
                        self.choose(Page::Overview);
                    }
                    Action::Update => match self.home.pricing.budget.validate() {
                        Ok(()) => {
                            let name = self.home.cost_scenarios[index].name.clone();
                            self.home.cost_scenarios[index] = Scenario::capture(&self.home, name);
                            self.comparisons.invalidate();
                            self.choose(Page::Scenarios);
                        }
                        Err(e) => self.notice = e,
                    },
                    Action::Remove => {
                        self.home.cost_scenarios.remove(index);
                        self.comparisons.invalidate();
                        self.choose(Page::Scenarios);
                    }
                }
            }
            if !active {
                self.comparisons.confirm = None;
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                for action in [Action::Use, Action::Update, Action::Remove] {
                    let mut text = RichText::new(tr(action.label()));
                    if matches!(action, Action::Remove) {
                        text = text.color(RED);
                    }
                    if ui.button(text).clicked() {
                        self.comparisons.confirm = Some(action);
                    }
                }
            });
        }
    }
}
