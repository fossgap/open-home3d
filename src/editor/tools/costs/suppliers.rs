use super::*;
use prices::{Prices, Quote};

fn checked_at(utc: &str) -> String {
    utc.strip_suffix('Z').map_or_else(
        || utc.to_owned(),
        |s| format!("{} UTC", s.replace('T', " ")),
    )
}

fn proposed(ui: &mut Ui, money: &Exchange, quote: &Quote, current: f64, checked: &str) -> bool {
    let conversion = quote.euros(money);
    let mut accept = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Supplier offer"));
        let mut offer = format!(
            "{} {}",
            locale::money(quote.offer.price),
            quote.offer.currency
        );
        if let Ok(euros) = conversion
            && quote.offer.currency != money.code
        {
            offer.push_str(&format!("   =   {}", amount(money, euros * money.factor())));
        }
        let r = ui.label(RichText::new(&offer).font(bold(15.)).color(BLUE));
        accessibility::announce(&r, &offer);
        ui.label(sub(checked_at(&quote.checked)));
        if let Ok(price) = conversion {
            if quote.checked == checked && (price - current).abs() < 1e-8 {
                ui.label(sub("Price applied"));
            } else {
                if ui.available_width() > 150. {
                    accept = right_button(ui, "Use price");
                } else {
                    accept = ui.button(tr("Use price")).clicked();
                }
            }
        }
    });
    if let Err(message) = conversion {
        ui.colored_label(RED, tr(&message));
    }
    accept
}

pub(super) fn source_fields(
    ui: &mut Ui,
    checks: &mut Prices,
    money: &Exchange,
    source: &mut Source,
    unit: &mut f64,
    needed: bool,
    focus_invalid: bool,
) {
    section(ui, "Supplier");
    entry(
        ui,
        "Supplier",
        "Supplier name",
        &mut source.supplier,
        128,
        false,
    );
    let has_product = Source::parse_url(&source.url).is_ok();
    let focus_url = focus_invalid && !has_product && !source.url.is_empty();
    ui.horizontal(|ui| {
        caption(ui, "Product link");
        if has_product {
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                if ui
                    .button(tr("Open link"))
                    .on_hover_text(&source.url)
                    .clicked()
                {
                    checks.open_product(&source.url);
                }
                if ui.button(tr("Copy link")).clicked() {
                    ui.ctx().copy_text(source.url.clone());
                }
            });
        }
    });
    if entry(
        ui,
        "Product link",
        "https://…",
        &mut source.url,
        2048,
        focus_url,
    ) {
        source.checked.clear();
    }
    if checks.browser_error.as_ref() == Some(&source.url) {
        ui.colored_label(
            RED,
            tr("Could not open the browser. Copy the link instead."),
        );
    }
    caption(ui, "Price feed (optional)");
    if entry(
        ui,
        "Price feed (optional)",
        "Use the product link when empty",
        &mut source.feed,
        2048,
        focus_invalid && !focus_url,
    ) {
        source.checked.clear();
    }
    if let Err(e) = source.validate() {
        let msg = ui.colored_label(RED, tr(&e));
        accessibility::announce(&msg, tr(&e));
        return;
    }
    let link = source.endpoint();
    if link.is_empty() {
        return;
    }
    if !source.checked.is_empty() {
        ui.label(sub(locale::with_value(
            "Price taken from supplier on {value}",
            checked_at(&source.checked),
        )));
    }
    if !needed {
        ui.label(sub("Price checks apply to items still to buy."));
        return;
    }
    let pending = checks.pending(link);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !checks.running() && !checks.watching(),
                egui::Button::new(tr("Check price")),
            )
            .clicked()
        {
            checks.start(BTreeSet::from([link.to_owned()]), false);
            ui.ctx().request_repaint();
        }
        if pending {
            ui.label(sub("Checking prices…"));
            if ui.button(tr("Stop")).clicked() {
                checks.stop();
            }
        } else {
            ui.label(sub("Checks this link for a price and currency."));
        }
    });
    if let Some(result) = checks.results.get(link) {
        match result {
            Ok(q) => {
                if proposed(ui, money, q, *unit, &source.checked)
                    && let Ok(v) = q.euros(money)
                {
                    *unit = v;
                    source.checked = q.checked.clone();
                }
            }
            Err(msg) => {
                ui.colored_label(RED, tr(msg));
            }
        }
    }
}

impl Draft {
    pub(super) fn poll_prices(&mut self, ctx: &egui::Context) {
        self.prices.poll(&self.links);
        if self.prices.running() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.prices.watching() {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
    }

    fn use_quote(&mut self, index: usize) {
        let line = &self.summary.lines[index];
        if line.status() != Status::Needed {
            return;
        }
        let Some(Ok(q)) = self.prices.results.get(line.source.endpoint()) else {
            return;
        };
        let Ok(value) = q.euros(self.money()) else {
            return;
        };
        let mut source = line.source.clone();
        source.checked = q.checked.clone();
        self.set_unit_price(index, value, source);
    }

    pub(super) fn set_unit_price(&mut self, index: usize, value: f64, source: Source) {
        let line = &self.summary.lines[index];
        if line.status() != Status::Needed {
            return;
        }
        let p = &mut self.home;
        match &line.id {
            LineId::Object(id) => {
                *shop::object_price(p, line) = value;
                shop::set_order(
                    p,
                    *id,
                    Order {
                        source,
                        status: Status::Needed,
                    },
                );
            }
            LineId::Expense(id) => {
                let expense = p
                    .pricing
                    .budget
                    .expenses
                    .iter_mut()
                    .find(|e| e.id == *id)
                    .unwrap();
                expense.price = value;
                expense.order.source = source;
            }
            LineId::Material(key) => {
                let m = &self.summary.materials[key];
                p.pricing
                    .materials
                    .entry(key.clone())
                    .or_insert_with(|| m.rate.clone())
                    .price = value;
                p.pricing
                    .budget
                    .supplies
                    .entry(m.order_key())
                    .or_default()
                    .source = source;
            }
        }
        self.recalc = true;
    }

    pub(super) fn suppliers(&mut self, ui: &mut Ui) {
        if self.links.is_empty() {
            ui.label(title("Supplier prices"));
            ui.add_space(6.);
            section(ui, "Find local offers");
            ui.label(sub("Search for comparable products in your country with your AI provider. Review prices before you use them."));
            self.find_prices_button(ui);
            ui.add_space(12.);
            section(ui, "Your own prices and links");
            ui.label(sub(
                "Set prices manually or add product links to check directly with suppliers.",
            ));
            if ui.button(tr("Go to shopping list")).clicked() {
                self.choose(Page::Shopping);
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Supplier prices"));
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                self.find_prices_button(ui);
            });
        });
        ui.label(sub(
            "Check the listed links for published prices. Review each offer before you use it.",
        ));
        let busy = self.prices.running();
        let watching = self.prices.watching();
        ui.horizontal_wrapped(|ui| {
            if busy || watching {
                if ui.button(tr("Stop")).clicked() {
                    self.prices.stop();
                    self.repeat = false;
                }
                ui.label(sub(if busy {
                    "Checking prices…"
                } else {
                    "Refreshing every 5 minutes while this window is open."
                }));
            } else {
                if ui.button(tr("Check prices")).clicked() {
                    self.prices.start(self.links.clone(), self.repeat);
                    ui.ctx().request_repaint();
                }
                ui.checkbox(&mut self.repeat, tr("Refresh every 5 minutes while open"));
            }
            ui.label(sub(locale::with_value(
                if self.links.len() == 1 {
                    "{value} link"
                } else {
                    "{value} links"
                },
                self.links.len(),
            )));
        });
        let mut edit = None;
        let mut apply = Vec::new();
        let money = self.money();
        for (i, line) in self.summary.lines.iter().enumerate() {
            let endpoint = line.source.endpoint();
            if endpoint.is_empty() || line.status() != Status::Needed {
                continue;
            }
            ui.push_id(&line.id, |ui| {
                ui.separator();
                let mut title = shop::line_title(line, &self.summary);
                let mut cost = amount(money, line.price);
                match &line.id {
                    LineId::Object(id) => title.push_str(&format!("   #{id}")),
                    LineId::Material(key) => {
                        let rate = &self.summary.materials[key].rate;
                        cost.push_str(&format!(" / {}", unit_name(rate.unit, 1.)));
                    }
                    LineId::Expense(_) => {
                        title.push_str(&format!("   × {}", quantity(line.quantity)));
                    }
                }
                if !line.source.supplier.trim().is_empty() {
                    title.push_str(&format!("   ·   {}", line.source.supplier));
                }
                if detail_row(ui, &title, endpoint, &cost, None) {
                    edit = Some(line.id.clone());
                }
                if let Some(result) = self.prices.results.get(endpoint) {
                    match result {
                        Ok(q) => {
                            if proposed(
                                ui,
                                money,
                                q,
                                line.price / money.factor(),
                                &line.source.checked,
                            ) {
                                apply.push(i);
                            }
                        }
                        Err(msg) => {
                            ui.colored_label(RED, tr(msg));
                        }
                    }
                }
            });
        }
        for i in apply {
            self.use_quote(i);
        }
        if let Some(key) = edit {
            self.edit(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use home_model::estimate::Budget;

    #[test]
    fn using_one_shared_quote_only_updates_the_selected_order_in_the_draft() {
        let mut home = Project::example();
        let tile = home
            .estimate()
            .materials
            .into_values()
            .find(|m| m.rate.tile[0] > 0.)
            .unwrap();
        let product = Source {
            supplier: "Supplier".into(),
            url: "https://shop.example/one".into(),
            ..Default::default()
        };
        let link = product.url.clone();
        let rug_id = home.levels[0].items[0].id;
        let paid_id = home.levels[0].items[1].id;
        let fitting = home.levels[0]
            .walls
            .iter()
            .flat_map(|w| &w.openings)
            .next()
            .unwrap()
            .id;
        let mut budget = Budget::default();
        for (id, status) in [
            (rug_id, Status::Needed),
            (paid_id, Status::Purchased),
            (fitting, Status::Needed),
        ] {
            budget.items.insert(
                id,
                Order {
                    source: product.clone(),
                    status,
                },
            );
        }
        budget.supplies.insert(
            tile.order_key(),
            Supply {
                source: product.clone(),
                bought: 1.,
                paid_price: 30.,
                ..Default::default()
            },
        );
        home.pricing.budget = budget;
        let mut draft = Draft::new(&home, 0);
        let date = "2026-03-10T12:00:00Z";
        draft.prices.results.insert(
            link,
            Ok(Quote {
                offer: offer::Offer {
                    currency: "USD".into(),
                    price: 50.,
                },
                checked: date.into(),
            }),
        );
        assert_eq!(draft.links.len(), 1);
        let item = draft.indices[&LineId::Object(rug_id)];
        let paid = draft.indices[&LineId::Object(paid_id)];
        draft.use_quote(item);
        assert_eq!(home, draft.home, "No implicit exchange rate");
        draft
            .home
            .pricing
            .budget
            .exchange
            .select("USD", 1.25)
            .unwrap();
        draft.update();
        let snapshot = draft.home.clone();
        draft.use_quote(paid);
        assert_eq!(snapshot, draft.home, "Cannot overwrite a paid price");
        draft.use_quote(item);
        draft.update();
        assert_eq!(draft.summary.lines[item].price, 50.);
        assert_eq!(draft.summary.lines[item].source.checked, date);
        assert_eq!(draft.home.levels[0].item(rug_id).unwrap().price, 40.);
        assert_eq!(draft.home.pricing.materials, home.pricing.materials);
        assert_ne!(home.levels[0].item(rug_id).unwrap().price, 40.);
        draft.use_quote(draft.indices[&LineId::Object(fitting)]);
        draft.use_quote(draft.indices[&LineId::Material(tile.key())]);
        draft.update();
        assert_eq!(
            draft.home.levels[0]
                .opening(fitting)
                .unwrap()
                .1
                .joinery
                .price,
            40.
        );
        let material = &draft.summary.materials[&tile.key()];
        assert_eq!(material.rate.price, 40.);
        assert_eq!(material.paid, 37.5);
        let saved = &draft.home.pricing.budget.supplies[&tile.order_key()];
        assert_eq!((saved.bought, saved.paid_price), (1., 30.));
        assert_eq!(saved.source.checked, date);
        draft.home.validate().unwrap();
    }
}
