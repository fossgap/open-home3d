use super::*;

fn country_label(code: &str) -> &'static str {
    locale::country_names()
        .find(|(c, _)| *c == code)
        .map_or_else(|| tr("Choose a country"), |(_, name)| name)
}

#[derive(Clone, Default)]
struct CountrySearch {
    filter: String,
    cursor: usize,
    focus_next: bool,
}

fn country(ui: &mut Ui, current: &mut String) {
    caption(ui, "Country");
    let label = country_label(current);
    let id = ui.make_persistent_id("country filter");
    let width = ui.available_width();
    let popup = egui::ComboBox::from_id_salt("shopping country")
        .width(width)
        .height(325.)
        .selected_text(label)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .truncate()
        .show_ui(ui, |ui| {
            let previous = ui.data_mut(|d| d.remove_temp::<CountrySearch>(id));
            let opening = previous.is_none();
            let mut search = previous.unwrap_or_default();
            let (up, down, enter) = ui.input_mut(|input| {
                let mut key = |k| input.consume_key(egui::Modifiers::NONE, k);
                (
                    key(Key::ArrowUp),
                    key(Key::ArrowDown),
                    !opening && key(Key::Enter),
                )
            });
            let field = ui.add(
                egui::TextEdit::singleline(&mut search.filter)
                    .hint_text(tr("Name or code"))
                    .char_limit(64)
                    .desired_width((width - 28.).max(60.)),
            );
            accessibility::field(&field, "Find a country", opening || search.focus_next);
            search.focus_next = opening || !field.enabled();
            if search.focus_next {
                ui.ctx().request_repaint();
            }
            let needle = locale::search(search.filter.trim());
            let mut list: Vec<_> = locale::country_names()
                .filter(|(code, name)| {
                    needle.is_empty()
                        || code.eq_ignore_ascii_case(&needle)
                        || locale::search(name).contains(&needle)
                })
                .collect();
            list.sort_by_cached_key(|(code, name)| {
                (!code.eq_ignore_ascii_case(&needle), locale::search(name))
            });
            if opening {
                search.cursor = list
                    .iter()
                    .position(|(code, _)| current == *code)
                    .unwrap_or(0);
            } else if field.changed() {
                search.cursor = 0;
            }
            if up {
                search.cursor = search.cursor.saturating_sub(1);
            }
            if down {
                search.cursor = (search.cursor + 1).min(list.len().saturating_sub(1));
            }
            if list.is_empty() {
                ui.label(sub("No matches"));
            }
            let height = (ui.ctx().content_rect().height() * 0.36).clamp(94., 244.);
            egui::ScrollArea::vertical()
                .id_salt("countries")
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (i, (code, name)) in list.into_iter().enumerate() {
                        let active = search.cursor == i;
                        let label = format!("{name}  ·  {code}");
                        let r = ui
                            .add(
                                egui::Button::selectable(active, &label)
                                    .min_size(vec2((width - 34.).max(64.), 28.))
                                    .truncate(),
                            )
                            .on_hover_text(&label);
                        if active && (opening || field.changed() || up || down) {
                            r.scroll_to_me(None);
                        }
                        if r.clicked() || active && enter {
                            *current = code.into();
                            field.surrender_focus();
                            ui.close();
                        }
                    }
                });
            ui.data_mut(|d| d.insert_temp(id, search));
        });
    if popup.inner.is_none() {
        ui.data_mut(|d| d.remove::<CountrySearch>(id));
    }
    accessibility::choice(&popup.response, "Country", label);
    popup.response.on_hover_text(label);
}

fn status(ui: &mut Ui, msg: &str) {
    let r = ui.label(sub(msg));
    accessibility::announce(&r, msg);
}

fn range_name(range: PriceRange) -> &'static str {
    tr(match range {
        PriceRange::EntryLevel => "Entry-level",
        PriceRange::MidRange => "Mid-range",
        PriceRange::Premium => "Premium",
        PriceRange::CompareAll => "Compare all",
    })
}

fn range_hint(range: PriceRange) -> &'static str {
    tr(match range {
        PriceRange::EntryLevel => "Lower-priced products that meet the specifications.",
        PriceRange::MidRange => "Everyday products that balance price and durability.",
        PriceRange::Premium => "Higher-end materials, construction or finish.",
        PriceRange::CompareAll => "Choose from up to three offers for each product.",
    })
}

fn range_picker(ui: &mut Ui, range: &mut PriceRange, compact: bool) {
    let choices = PriceRange::TIERS
        .into_iter()
        .chain([PriceRange::CompareAll]);
    caption(ui, "Price range");
    if compact {
        let mut restore_focus = false;
        let response = egui::ComboBox::from_id_salt("price range")
            .width(165.)
            .selected_text(range_name(*range))
            .show_ui(ui, |ui| {
                for value in choices {
                    let option = ui
                        .selectable_value(range, value, range_name(value))
                        .on_hover_text(range_hint(value));
                    if option.clicked() {
                        restore_focus = option.has_focus();
                        ui.close();
                    }
                }
            })
            .response;
        if restore_focus {
            response.request_focus();
        }
        accessibility::choice(&response, "Price range", range_name(*range));
        response.on_hover_text(range_hint(*range));
    } else {
        for value in choices {
            ui.radio_value(range, value, range_name(value))
                .on_hover_text(range_hint(value));
        }
    }
}

impl Discovery {
    pub(in crate::editor::tools::costs) fn inline_title(&self, ui: &Ui) -> bool {
        !self.has_search() && !self.provider_form && ui.clip_rect().height() < 330.
    }

    fn setup(
        &mut self,
        ui: &mut Ui,
        panel: &mut design::Panel,
        home: &Project,
        summary: &Estimate,
    ) {
        let compact = ui.clip_rect().height() < 405.;
        let dropdown = compact || ui.available_width() < 655.;
        let scope = "Search for furniture, doors, windows and materials still to buy. Expenses and products with links are skipped.";
        if compact {
            ui.spacing_mut().item_spacing.y = 4.;
        }
        if !self.inline_title(ui) {
            ui.label(title("Find local prices"));
        }
        if !compact {
            ui.label(sub(scope));
            ui.add_space(6.);
        }
        ui.columns(2, |cols| {
            country(&mut cols[0], &mut self.market.country);
            caption(&mut cols[1], "City (optional)");
            entry(
                &mut cols[1],
                "City (optional)",
                "Any city",
                &mut self.market.city,
                80,
                false,
            );
        });
        ui.add_space(4.);
        caption(ui, "Assistant provider");
        panel.price_model(ui, &mut self.provider_form);
        let provider = panel.price_profile();
        if let Err(message) = &provider {
            ui.label(sub(message));
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(&mut self.only_missing, tr("Only items without a price"))
                .changed()
            {
                self.rebuild(home, summary);
            }
            if dropdown {
                ui.add_space(12.);
                range_picker(ui, &mut self.range, true);
            }
        });
        if !dropdown {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 18.;
                range_picker(ui, &mut self.range, false);
            });
        }
        if !compact {
            ui.label(sub(range_hint(self.range)));
        }
        let count = self.unique.len();
        if count == 0 {
            ui.label(sub(if self.only_missing {
                "All eligible items have prices. Clear the filter to compare them."
            } else {
                "No unlinked products to buy."
            }));
            return;
        }
        if !compact {
            ui.add_space(6.);
        }
        ui.separator();
        ui.label(sub(if self.range == PriceRange::CompareAll {
            "Your provider receives the country, city and product details for all three ranges. The app checks retailer pages. Search fees may be higher."
        } else {
            "Your provider receives the country, city, price range and product details. The app checks retailer pages. Search fees may apply."
        }));
        if !compact {
            ui.add_space(4.);
        }
        ui.horizontal_wrapped(|ui| {
            let ready = self.market.valid() && provider.is_ok();
            let button = ui
                .add_enabled_ui(ready, |ui| primary(ui, "Search prices"))
                .inner;
            if button.clicked()
                && let Ok(profile) = provider
            {
                self.focus_stop = button.has_focus();
                self.start(profile);
            }
            let text = if count == 1 {
                "{value} product to search"
            } else {
                "{value} products to search"
            };
            let n = if count > LIMIT {
                format!("{LIMIT} / {count}")
            } else {
                count.to_string()
            };
            ui.label(sub(locale::with_value(text, n)));
        });
        if compact {
            ui.add_space(6.);
            ui.label(sub(scope));
        }
        if count > LIMIT {
            ui.label(sub(locale::with_value(
                "Starts with {value} products, missing prices first. You can search more afterwards.",
                LIMIT,
            )));
        }
        ui.label(sub("Location and price range are saved on this device. Closing this window stops the search. You choose which prices to use."));
    }

    fn progress(&mut self, ui: &mut Ui) {
        let Some(profile) = &self.provider else {
            return;
        };
        let mut where_ = country_label(&self.market.country).to_string();
        if !self.market.city.is_empty() {
            where_ = format!("{}, {where_}", self.market.city);
        }
        let context = format!(
            "{}   ·   {where_}   ·   {}   ·   {}",
            range_name(self.range),
            profile.name,
            profile.model
        );
        let heading = if self.running() {
            "Searching for prices…"
        } else if !self.error.is_empty() {
            "Search failed"
        } else if self.paused {
            "Search stopped"
        } else {
            "Search results"
        };
        // The initiating button disappears. Keep keyboard users within
        // reach of Stop without moving focus for mouse users.
        let focus_stop = std::mem::take(&mut self.focus_stop);
        ui.horizontal_wrapped(|ui| {
            let r = ui.label(title(heading));
            accessibility::announce(&r, tr(heading));
            if self.running() {
                ui.spinner();
                let stop = ui.button(tr("Stop search"));
                if focus_stop {
                    stop.request_focus();
                }
                if stop.clicked() {
                    self.stop();
                }
            } else if ui.button(tr("New search"))
                .on_hover_text(tr("Clear these results and choose a location, price range or model. Prices in the draft stay unchanged."))
                .clicked()
            {
                self.new_search();
            }
        });
        if !self.has_search() {
            return;
        }
        clipped(ui, &context, FontId::proportional(14.), MUTED);
        if !self.error.is_empty() {
            let message = locale::notice(&self.error);
            let r = ui.colored_label(RED, &message);
            accessibility::announce(&r, &message);
        }
        let pending = self.unchecked().count();
        // Keep the completed count stable when approvals create linked items.
        let total = self.cache.len() + pending;
        let missing = self
            .cache
            .values()
            .filter(|result| result.is_empty())
            .count();
        let mut parts = vec![];
        if total > 0 {
            parts.push(locale::with_value(
                "{value} products searched",
                format!("{} / {total}", total - pending),
            ));
        }
        if missing > 0 {
            parts.push(locale::with_value("{value} without a match", missing));
        }
        if self.applied > 0 {
            parts.push(locale::with_value(
                "Prices applied to draft · {value}",
                self.applied,
            ));
        }
        ui.horizontal_wrapped(|ui| {
            status(ui, &parts.join("   ·   "));
            if self.running() {
                return;
            }
            let action = if self.paused {
                if self.error.is_empty() {
                    "Resume search"
                } else {
                    "Retry"
                }
            } else if pending > 0 {
                "Find more"
            } else if !self.unique.is_empty() {
                "Refresh prices"
            } else {
                return;
            };
            let button = ui.button(tr(action));
            if button.clicked() {
                self.focus_stop = button.has_focus();
                if self.paused {
                    self.resume();
                } else if pending > 0 {
                    self.queue_next();
                } else {
                    self.restart();
                }
            }
        });
    }
}

impl Draft {
    pub(in crate::editor::tools::costs) fn find_prices_button(&mut self, ui: &mut Ui) {
        let active = self.discovery.has_search();
        let label = if active { "AI offers" } else { "Find with AI" };
        if control(ui, "Assistant", label, active, false).clicked() {
            self.go(Page::Suppliers, Detail::Discovery);
        }
    }

    pub(in crate::editor::tools::costs) fn discovery_page(
        &mut self,
        ui: &mut Ui,
        panel: &mut design::Panel,
    ) {
        let d = &mut self.discovery;
        if !d.prepared {
            d.rebuild(&self.home, &self.summary);
        }
        if !d.has_search() {
            d.setup(ui, panel, &self.home, &self.summary);
            return;
        }
        d.progress(ui);
        if !d.has_search() {
            return;
        }
        let money = &self.home.pricing.budget.exchange;
        let mut rows = Vec::new();
        let mut available = BTreeSet::new();
        let mut missing_rate = None;
        let mut web_only = false;
        for line in &self.summary.lines {
            let Some(found) = d.offer(&line.id) else {
                continue;
            };
            web_only |= found.quote.checked.is_empty();
            if found.quote.euros(money).is_ok() {
                available.insert(line.id.clone());
            } else if money.rate(&found.quote.offer.currency).is_none() {
                missing_rate.get_or_insert(found.quote.offer.currency.clone());
            }
            rows.push((found.position, &line.id));
        }
        if rows.is_empty() {
            if d.running() {
                ui.label(sub("Looking for comparable products…"));
            } else if d.applied > 0 && ui.button(tr("Review linked prices")).clicked() {
                self.choose(Page::Suppliers);
            } else if !d.paused && d.applied == 0 && d.unchecked().next().is_none() {
                ui.label(sub(
                    "No matching offers. Try another price range or location, or set prices in the shopping list.",
                ));
            }
            return;
        }
        d.selected.retain(|id| available.contains(id));
        section(ui, "Review offers");
        ui.label(sub(if d.range == PriceRange::CompareAll {
            "Choose a range for each item, then check the rows to use. Verify web-only prices on the retailer’s site."
        } else if web_only {
            "Check size, finish and unit. Web-only prices still need checking on the retailer’s site."
        } else {
            "Check the size, finish and selling unit before using a price."
        }));
        if let Some(code) = missing_rate {
            let mut convert = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(sub(locale::with_value(
                    "Add a rate to use prices in {value}.",
                    &code,
                )));
                convert = ui.button(tr("Set exchange rate")).clicked();
            });
            if convert {
                self.currency = overview::CurrencyEditor::for_code(code);
                self.go(Page::Suppliers, Detail::Currency);
                return;
            }
        } else if available.len() < rows.len() {
            ui.colored_label(RED, tr("Check the supplier price and exchange rate."));
        }
        let mut apply = false;
        if !available.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let all = d.selected.len() == available.len();
                if ui
                    .button(tr(if all { "Clear selection" } else { "Select all" }))
                    .clicked()
                {
                    if all {
                        d.selected.clear()
                    } else {
                        d.selected = available;
                    }
                }
                ui.add_enabled_ui(!d.selected.is_empty(), |ui| {
                    apply = primary(
                        ui,
                        &locale::with_value("Use selected prices ({value})", d.selected.len()),
                    )
                    .clicked();
                });
            });
        }
        // Later batches append below the offers being reviewed. A new
        // result must not slip under the pointer during a selection.
        rows.sort_by_key(|(position, _)| *position);
        let height = (ui.clip_rect().bottom() - ui.cursor().min.y - 10.).max(120.);
        let render = |ui: &mut Ui| {
            ui.set_width((ui.available_width() - 10.).max(1.));
            for (_, id) in rows {
                let line = &self.summary.lines[self.indices[id]];
                ui.push_id(id, |ui| {
                    ui.separator();
                    offer_row(ui, &mut self.prices, &self.summary, &self.home, line, d);
                });
            }
        };
        if ui.clip_rect().height() < 340. {
            // Let the whole page scroll on short displays.
            render(ui);
        } else {
            egui::ScrollArea::vertical()
                .id_salt("local prices")
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, render);
        }
        if apply {
            self.use_selected();
        }
    }
}

fn offer_price(quote: &prices::Quote, money: &Exchange) -> String {
    let offer = &quote.offer;
    if offer.currency == money.code {
        return amount(money, offer.price);
    }
    let mut price = format!("{} {}", locale::money(offer.price), offer.currency);
    if let Ok(eur) = quote.euros(money) {
        price.push_str(&format!(" ({})", amount(money, eur * money.factor())));
    }
    price
}

fn compare_offers(ui: &mut Ui, offers: &Offers, money: &Exchange, selected: &mut PriceRange) {
    ui.columns(3, |cols| {
        for (ui, tier) in cols.iter_mut().zip(PriceRange::TIERS) {
            let name = range_name(tier);
            let Some(found) = offers.get(&tier) else {
                ui.add_enabled_ui(false, |ui| {
                    let _ = ui.radio(false, format!("{name}   {}", tr("No offer")));
                });
                continue;
            };
            let price = offer_price(&found.quote, money);
            let text = RichText::new(format!("{name}   {price}"));
            let text = if *selected == tier {
                text.font(bold(14.)).color(BLUE)
            } else {
                text
            };
            let r = ui.radio_value(selected, tier, text);
            accessibility::field(
                &r,
                &format!(
                    "{name} · {price} · {} · {}",
                    found.title, found.source.supplier
                ),
                false,
            );
            r.on_hover_text(format!("{} · {}", found.title, found.source.supplier));
        }
    });
}

fn offer_row(
    ui: &mut Ui,
    prices: &mut prices::Prices,
    summary: &Estimate,
    home: &Project,
    line: &Line,
    discovery: &mut Discovery,
) {
    let id = &line.id;
    let Some((offers, original_tier)) = discovery.options(id) else {
        return;
    };
    let mut tier = original_tier;
    let comparing = discovery.range == PriceRange::CompareAll;
    let was_selected = discovery.selected.contains(id);
    let mut selected = was_selected;
    let money = &home.pricing.budget.exchange;
    let mut name = shop::line_title(line, summary);
    let mut unit = String::new();
    match &line.id {
        LineId::Material(k) => {
            let m = &summary.materials[k];
            unit = format!(" / {}", unit_name(m.rate.unit, 1.));
            name.push_str(&format!("   ·   {}", colour(m)));
            if matches!(m.rate.unit, Unit::Pack | Unit::Tile) {
                name.push_str(&format!(
                    "   ·   {} mm",
                    m.rate.tile.map(quantity).join(" × ")
                ));
            }
            if m.rate.unit == Unit::Pack {
                let n = m.rate.per_pack;
                name.push_str(&format!("   ·   {n} {}", unit_name(Unit::Tile, n as f64)));
            } else if m.rate.unit == Unit::Tin {
                name.push_str(&format!("   ·   {} L", quantity(m.rate.litres_per_tin)));
            }
        }
        LineId::Object(id) => {
            name.push_str(&format!("   #{id}"));
            if let Some(size) = line.size {
                name.push_str(&format!("   ·   {}", dimensions(size, home.imperial)));
            }
        }
        LineId::Expense(_) => return,
    }
    let quote = &offers[&tier].quote;
    let proposed = offer_price(quote, money);
    if !line.source.supplier.trim().is_empty() {
        name.push_str(&format!("   ·   {}", line.source.supplier));
    }
    let original = locale::with_value(
        "Current {value}",
        format!("{}{}", amount(money, line.price), unit),
    );
    let proposed = locale::with_value("Offer {value}", format!("{proposed}{unit}"));
    let description = format!(
        "{name}   ·   {original}   ·   {}   ·   {proposed}",
        range_name(tier)
    );
    let w = |text: &str, font: FontId| ui.painter().layout_no_wrap(text.into(), font, INK).size().x;
    let fits = w(&name, bold(14.5))
        + w(&original, FontId::proportional(13.))
        + if comparing {
            0.
        } else {
            w(&proposed, bold(15.))
        }
        + 60.
        <= ui.available_width();
    let mut checkbox = |ui: &mut Ui| {
        let cb = ui.add_enabled(
            quote.euros(money).is_ok(),
            egui::Checkbox::new(&mut selected, RichText::new(&name).font(bold(14.5))),
        );
        accessibility::field(&cb, &description, false);
    };
    let offer_text = RichText::new(&proposed).font(bold(15.)).color(BLUE);
    if fits {
        ui.horizontal(|ui| {
            checkbox(ui);
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                if !comparing {
                    ui.label(offer_text);
                    ui.add_space(6.);
                }
                ui.label(sub(&original));
            });
        });
    } else {
        ui.scope(checkbox);
        ui.horizontal_wrapped(|ui| {
            ui.label(sub(&original));
            if !comparing {
                ui.label(offer_text);
            }
        });
    }
    if comparing {
        compare_offers(ui, offers, money, &mut tier);
    }
    show_supplier(ui, prices, &offers[&tier]);
    if tier != original_tier {
        discovery.choose_range(id, tier);
    } else if selected != was_selected {
        if selected {
            discovery.selected.insert(id.clone());
        } else {
            discovery.selected.remove(id);
        }
    }
}

fn show_supplier(ui: &mut Ui, prices: &mut prices::Prices, found: &Found) {
    let link = &found.source.url;
    let domain = Source::parse_url(link)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    let evidence = if found.quote.checked.is_empty() {
        "Web only"
    } else {
        "Price confirmed"
    };
    ui.horizontal(|ui| {
        let open = ui.button(tr("Open link")).on_hover_text(link);
        accessibility::choice(&open, "Open link", format!("{} · {domain}", found.title));
        if open.clicked() {
            prices.open_product(link);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.;
            clipped(ui, &found.title, FontId::proportional(14.), INK);
            let source = format!(
                "{}   ·   {domain}   ·   {}",
                tr(evidence),
                found.source.supplier
            );
            clipped(ui, &source, FontId::proportional(13.), MUTED);
        });
    });
    if prices.browser_error.as_ref() == Some(link) {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                RED,
                tr("Could not open the browser. Copy the link instead."),
            );
            if ui.button(tr("Copy link")).clicked() {
                ui.ctx().copy_text(link.clone());
            }
        });
    }
}
