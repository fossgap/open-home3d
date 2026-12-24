use super::*;

#[derive(Default)]
pub(super) struct CurrencyEditor {
    code: String,
    rate: f64,
}

impl CurrencyEditor {
    pub fn for_code(code: String) -> Self {
        Self { code, rate: 0. }
    }

    pub fn from(money: &Exchange) -> Self {
        Self {
            code: money.code.clone(),
            rate: money.factor(),
        }
    }
}

impl Draft {
    pub(super) fn overview(&mut self, ui: &mut Ui) {
        let money = self.money().clone();
        ui.horizontal(|ui| {
            ui.label(title("Project budget"));
            if right_button(ui, &format!("{} · {}", tr("Currency"), money.code)) {
                self.currency = CurrencyEditor::from(&money);
                self.go(Page::Overview, Detail::Currency);
            }
        });
        let name = locale::display_name(&self.home.name);
        clipped(ui, name, FontId::proportional(14.), MUTED);
        ui.add_space(6.);
        let e = &self.summary;
        let over = e.balance().is_some_and(|v| v < 0.);
        let status = if over { RED } else { INK };
        let shown = |v| amount(&money, v);
        let mut target = self.home.pricing.budget.target * money.factor();
        ui.horizontal_wrapped(|ui| {
            caption(ui, "Budget target");
            let r = ui.add_sized(
                vec2(148., 30.),
                egui::DragValue::new(&mut target)
                    .suffix(money.suffix())
                    .custom_parser(measure::amount)
                    .fixed_decimals(2)
                    .custom_formatter(|n, _| locale::money(n))
                    .speed(10.)
                    .update_while_editing(false)
                    .range(0.0..=1e12 * money.factor()),
            );
            accessibility::field(&r, "Budget target", false);
            if r.changed() {
                self.home.pricing.budget.target = (target / money.factor()).min(1e12);
                self.recalc = true;
            }
            if e.target > 0. {
                if ui.button(tr("Clear")).clicked() {
                    self.home.pricing.budget.target = 0.;
                    self.recalc = true;
                }
                let alert = balance_text(&money, e.balance().unwrap_or_default());
                ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                    let r = ui.add(
                        egui::Label::new(RichText::new(&alert).color(status).font(bold(14.)))
                            .wrap(),
                    );
                    accessibility::announce(&r, &alert);
                });
            } else {
                ui.label(sub("Set a limit to track overspending."));
            }
        });
        let max = e.target.max(e.total());
        if max > 0. {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
            ui.painter().rect_filled(r, 2, DIVIDER);
            let strip = |v: f64, fill: Color| {
                if v <= 0. {
                    return;
                }
                let mut span = r;
                span.max.x = span.min.x + r.width() * (v / max).clamp(0., 1.) as f32;
                ui.painter().rect_filled(span, 2, fill);
            };
            strip(e.total(), BLUE);
            strip(e.spent, NAVY);
            if over {
                // Spending can itself exceed the target. Mark the excess
                // independently so the paid proportion always stays true.
                let x = r.left() + r.width() * (e.target / max) as f32;
                let y = r.bottom() + 1.;
                ui.painter()
                    .line_segment([pos2(x, y), pos2(r.right(), y)], Stroke::new(2.0_f32, RED));
                ui.painter().line_segment(
                    [pos2(x, r.top() - 2.), pos2(x, y)],
                    Stroke::new(2.0_f32, RED),
                );
            }
        }
        let mut view = None;
        ui.horizontal_wrapped(|ui| {
            for (name, value, color) in [
                ("Spent", e.spent, NAVY),
                ("Still to pay", e.outstanding(), BLUE),
            ] {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(9.), Sense::hover());
                ui.painter().rect_filled(r, 2, color);
                ui.label(tr(name));
                ui.label(RichText::new(shown(value)).font(bold(14.)));
                ui.add_space(15.);
            }
            if e.tax > 0. {
                ui.label(sub("Includes tax"));
            }
        });
        section(ui, "Cost breakdown");
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            for (name, value, page) in [
                ("Furniture and fittings", e.furniture, Page::Shopping),
                ("Materials", e.material, Page::Rates),
                ("Labour", e.labour, Page::Rates),
                ("Expenses", e.expenses, Page::Expenses),
                ("Tax", e.tax, Page::Rates),
            ] {
                if detail_row(ui, tr(name), "", &shown(value), None) {
                    view = Some(page);
                }
            }
        });
        let unpriced = e
            .lines
            .iter()
            .filter(|l| l.status() == Status::Needed && l.price == 0.)
            .count();
        if unpriced > 0 {
            ui.add_space(5.);
            ui.horizontal_wrapped(|ui| {
                ui.label(sub(locale::with_value(
                    if unpriced == 1 {
                        "{value} item still needs a price."
                    } else {
                        "{value} items still need a price."
                    },
                    unpriced,
                )));
                if ui.button(tr("Review prices")).clicked() {
                    self.choose(Page::Shopping);
                    self.shop.unpriced();
                }
                self.find_prices_button(ui);
            });
        }
        if let Some(page) = view {
            self.choose(page);
            if page == Page::Shopping {
                self.shop.furniture();
            }
        }
    }

    pub(super) fn currencies(&mut self, ui: &mut Ui) {
        ui.label(title("Project currency"));
        ui.label(sub("Prices are stored in euros. Enter your own exchange rate to convert the budget and shopping list."));
        ui.add_space(5.);
        let current = &mut self.home.pricing.budget.exchange;
        let editor = &mut self.currency;
        let mut code = editor.code.clone();
        let mut options = vec![
            "EUR", "USD", "GBP", "CAD", "CHF", "AUD", "NZD", "JPY", "CNY", "INR", "BRL", "SEK",
            "NOK", "DKK", "PLN", "CZK", "MXN", "MAD", "ZAR",
        ];
        for key in current.per_euro.keys() {
            if !options.contains(&key.as_str()) {
                options.push(key.as_str());
            }
        }
        ui.horizontal_wrapped(|ui| {
            caption(ui, "Currency");
            let cb = egui::ComboBox::from_id_salt("money code")
                .selected_text(&code)
                .width(112.)
                .show_ui(ui, |ui| {
                    for c in options {
                        if ui.selectable_label(code == c, c).clicked() {
                            code = c.into();
                            ui.close();
                        }
                    }
                });
            accessibility::choice(&cb.response, "Currency", &code);
            ui.label(tr("or enter a code"));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut code)
                    .char_limit(3)
                    .desired_width(62.),
            );
            accessibility::field(&edit, "Currency code", false);
            code.make_ascii_uppercase();
        });
        if code != editor.code {
            editor.rate = current.rate(&code).unwrap_or(0.);
            editor.code = code;
            self.notice.clear();
        }
        if editor.code != "EUR" {
            ui.horizontal_wrapped(|ui| {
                caption(ui, "1 EUR =");
                let r = ui.add_sized(
                    vec2(145., 29.),
                    egui::DragValue::new(&mut editor.rate)
                        .range(0.0..=1e9)
                        .custom_parser(measure::amount)
                        .max_decimals(8)
                        .speed(0.001)
                        .update_while_editing(false)
                        .suffix(format!(" {}", editor.code)),
                );
                accessibility::field(&r, "Exchange rate", false);
                ui.label(sub("Use the number of local units per euro."));
            });
        }
        let mut switch = false;
        let mut save = false;
        ui.horizontal_wrapped(|ui| {
            switch = ui.button(tr("Use currency")).clicked();
            if editor.code != current.code && editor.code != "EUR" {
                save = ui.button(tr("Save rate only")).clicked();
            }
        });
        if switch || save {
            let old = current.code.clone();
            match current.select(&editor.code, editor.rate) {
                Ok(()) => {
                    if save {
                        current.code = old;
                    }
                    self.recalc = true;
                    self.notice.clear();
                    if self.page == Page::Suppliers {
                        self.go(self.page, Detail::Discovery);
                    } else if switch {
                        self.choose(Page::Overview);
                    }
                    return;
                }
                Err(e) => self.notice = e,
            }
        }
        if !current.per_euro.is_empty() {
            section(ui, "Saved exchange rates");
            ui.label(sub(
                "These rates also convert supplier prices. Select a row to change its rate.",
            ));
            for (c, rate) in &current.per_euro {
                if detail_row(ui, c, "", &format!("1 EUR = {rate} {c}"), None) {
                    editor.code = c.clone();
                    editor.rate = *rate;
                }
            }
        }
    }
}
