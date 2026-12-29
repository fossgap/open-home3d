use super::*;

fn tile_size(ui: &mut Ui, label: &str, v: &mut f64) {
    decimal(ui, label, v, 0.1..=100_000., " mm", 2);
}

fn packet(ui: &mut Ui, rate: &mut Rate, boards: bool) {
    let litres = matches!(rate.unit, Unit::Litre | Unit::Tin);
    let pack = rate.unit == Unit::Pack;
    if litres {
        ui.columns(if rate.unit == Unit::Tin { 3 } else { 2 }, |cols| {
            decimal(
                &mut cols[0],
                "Coverage",
                &mut rate.coverage,
                0.01..=10_000.,
                " m² / L",
                2,
            );
            caption(&mut cols[1], "Coats");
            let r = cols[1].add_sized(
                vec2(cols[1].available_width(), 29.),
                egui::DragValue::new(&mut rate.coats).range(1..=20),
            );
            accessibility::field(&r, "Coats", false);
            if rate.unit == Unit::Tin {
                decimal(
                    &mut cols[2],
                    "Tin size",
                    &mut rate.litres_per_tin,
                    0.01..=10_000.,
                    " L",
                    2,
                );
            }
        });
    } else if matches!(rate.unit, Unit::Tile | Unit::Pack) || rate.tile[0] > 0. {
        if rate.tile[0] == 0. {
            rate.tile = [300.; 2];
        }
        ui.columns(if pack { 3 } else { 2 }, |cols| {
            tile_size(
                &mut cols[0],
                if boards { "Plank length" } else { "Tile width" },
                &mut rate.tile[0],
            );
            tile_size(
                &mut cols[1],
                if boards { "Plank width" } else { "Tile height" },
                &mut rate.tile[1],
            );
            if pack {
                caption(&mut cols[2], "Pieces per pack");
                let r = cols[2].add_sized(
                    vec2(cols[2].available_width(), 29.),
                    egui::DragValue::new(&mut rate.per_pack).range(1..=100_000),
                );
                accessibility::field(&r, "Pieces per pack", false);
            }
        });
        ui.checkbox(
            &mut rate.count_cuts,
            tr(if boards {
                "Count cut planks"
            } else {
                "Count cut tiles"
            }),
        )
        .on_hover_text(tr("Clear to reuse offcuts by area."));
    }
}

fn rates(ui: &mut Ui, r: &mut Rate, money: &Exchange, boards: bool) {
    let linear = r.unit == Unit::Metre;
    let fields = if ui.available_width() >= 555. { 4 } else { 2 };
    let mut field = |ui: &mut Ui, index: usize| match index {
        0 => {
            caption(ui, "Sold by");
            if linear {
                ui.label("m");
            } else {
                select(
                    ui,
                    "Sold by",
                    &mut r.unit,
                    &[
                        Unit::SquareMetre,
                        Unit::Tile,
                        Unit::Pack,
                        Unit::Litre,
                        Unit::Tin,
                    ],
                    |unit| {
                        if boards && unit == Unit::Tile {
                            "Plank"
                        } else {
                            unit.label()
                        }
                    },
                );
            }
        }
        1 => {
            price(ui, "Price", &mut r.price, money);
        }
        2 => {
            price(
                ui,
                if linear { "Labour / m" } else { "Labour / m²" },
                &mut r.labour,
                money,
            );
        }
        _ => {
            percentage(ui, "Waste", &mut r.waste);
        }
    };
    for start in (0..4).step_by(fields) {
        ui.columns(fields, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                field(col, start + i);
            }
        });
    }
    packet(ui, r, boards);
}

fn stock(ui: &mut Ui, m: &Material, s: &mut Supply, money: &Exchange) {
    section(ui, "Purchase tracking");
    let suffix = |count| format!(" {}", unit_name(m, m.rate.unit, count));
    let places = if matches!(m.rate.unit, Unit::Tile | Unit::Pack | Unit::Tin) {
        0
    } else {
        3
    };
    let prior = s.bought;
    ui.columns(3, |cols| {
        let owned_unit = suffix(s.owned);
        decimal(
            &mut cols[0],
            "Already owned",
            &mut s.owned,
            0.0..=1e12,
            &owned_unit,
            places,
        );
        decimal(
            &mut cols[1],
            "Purchased",
            &mut s.bought,
            0.0..=1e12,
            &suffix(prior),
            places,
        );
        if places == 0 {
            s.owned = s.owned.round();
            s.bought = s.bought.round();
        }
        if prior == 0. && s.bought > 0. {
            s.paid_price = m.rate.price;
        }
        cols[2].add_enabled_ui(s.bought > 0., |ui| {
            price(ui, "Paid per unit", &mut s.paid_price, money);
        });
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Mark all purchased")).clicked() {
            let total = (m.quantity - s.owned).clamp(0., 1e12);
            // Preserve any earlier purchases made at a different price.
            if total > s.bought {
                s.paid_price = ((s.bought * s.paid_price + (total - s.bought) * m.rate.price)
                    / total)
                    .min(1e9);
                s.bought = total;
            }
        }
        if ui.button(tr("Use existing stock")).clicked() {
            s.owned = (m.quantity - s.bought).clamp(s.owned, 1e12);
        }
        if ui
            .add_enabled(
                s.owned + s.bought > 0.,
                egui::Button::new(tr("Clear quantities")),
            )
            .clicked()
        {
            s.owned = 0.;
            s.bought = 0.;
            s.paid_price = 0.;
        }
        if m.labour > 0. || s.labour_paid {
            ui.checkbox(&mut s.labour_paid, tr("Labour paid"));
        }
    });
    if s.bought == 0. {
        s.paid_price = 0.;
    }
    if s.bought + s.owned > m.quantity + 1e-8 {
        ui.label(sub(
            "Stock exceeds the quantity needed. Purchased units still count as spent.",
        ));
    }
}

impl Draft {
    pub(super) fn rates(&mut self, ui: &mut Ui) {
        ui.label(title("Default rates"));
        ui.label(sub("Default rates apply until you customise a material."));
        ui.add_space(3.);
        let money = self.money().clone();
        ui.columns(3, |cols| {
            self.recalc |= price(
                &mut cols[0],
                "Floor / m²",
                &mut self.home.floor_cost,
                &money,
            );
            self.recalc |= price(
                &mut cols[1],
                "Paint / m²",
                &mut self.home.paint_cost,
                &money,
            );
            self.recalc |= price(
                &mut cols[2],
                "Ceiling / m²",
                &mut self.home.pricing.ceiling,
                &money,
            );
        });
        ui.columns(3, |cols| {
            self.recalc |= price(
                &mut cols[0],
                "Labour / m²",
                &mut self.home.pricing.labour,
                &money,
            );
            self.recalc |= percentage(&mut cols[1], "Waste", &mut self.home.pricing.waste);
            self.recalc |= percentage(&mut cols[2], "Tax", &mut self.home.pricing.tax);
        });
        self.recalc |= ui
            .checkbox(&mut self.home.pricing.outside, tr("Include outside faces"))
            .on_hover_text(tr("Clear to count only wall faces beside rooms."))
            .changed();
        section(ui, "Material rates");
        let mut selected = None;
        if self.summary.materials.is_empty() {
            ui.label(sub("Draw a floor or wall to measure materials."));
        }
        ui.spacing_mut().item_spacing.y = 3.;
        for (key, m) in &self.summary.materials {
            let custom = self.home.pricing.materials.contains_key(key);
            let extra = if custom {
                format!("   ·   {}", tr("Custom rate"))
            } else {
                String::new()
            };
            let detail = format!("{}   ·   {}{extra}", colour(m), net(m));
            let amount = format!(
                "{} / {}",
                amount(&money, m.rate.price * money.factor()),
                unit_name(m, m.rate.unit, 1.)
            );
            if detail_row(
                ui,
                &material_name(m),
                &detail,
                &amount,
                Some(m.surface.representative_color()),
            ) {
                selected = Some(key.clone());
            }
        }
        if let Some(key) = selected {
            self.edit(LineId::Material(key));
        }
    }

    pub(super) fn material(&mut self, ui: &mut Ui, key: &str, focus_invalid: bool) {
        let money = self.money().clone();
        let m = &self.summary.materials[key];
        let custom = self.home.pricing.materials.contains_key(key);
        let mut r = m.rate.clone();
        let mut reset = false;
        ui.horizontal_wrapped(|ui| {
            let (square, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
            ui.painter()
                .rect_filled(square, 3, rgb(m.surface.representative_color()));
            ui.label(title(material_name(m)));
            ui.label(sub(colour(m)));
            if custom {
                reset = ui.button(tr("Use defaults")).clicked();
            } else {
                ui.label(sub("Uses default rates"));
            }
        });
        rates(ui, &mut r, &money, m.surface.is_plank_floor());
        let sum = &self.summary.lines[self.indices[&LineId::Material(key.into())]];
        let amount = |v| amount(&money, v);
        let order_key = m.order_key();
        let supplies = &mut self.home.pricing.budget.supplies;
        let mut supply = supplies.get(&order_key).cloned().unwrap_or_default();
        let tracked = supply.bought + supply.owned > 0.;
        ui.separator();
        let mut measure = net(m);
        if let Some(pieces) = m.pieces {
            measure.push_str(&format!(
                "   ·   {pieces} {}",
                unit_name(m, Unit::Tile, pieces as f64)
            ));
        }
        if let Some(litres) = m.litres {
            measure.push_str(&format!("   ·   {litres:.2} L"));
        }
        if matches!(m.rate.unit, Unit::Pack | Unit::Tin) {
            measure.push_str(&format!(
                "   ·   {} {}",
                quantity(m.quantity),
                unit_name(m, m.rate.unit, m.quantity)
            ));
        }
        pair(
            ui,
            &measure,
            &format!("{}   {}", tr("Before tax"), amount(m.total())),
            BLUE,
        );
        ui.horizontal_wrapped(|ui| {
            if sum.bought > 0. {
                ui.label(sub(format!("{}    {}", tr("Purchased"), amount(m.paid))));
                ui.add_space(8.);
            }
            ui.label(sub(format!(
                "{}    {} × {}",
                tr("To buy"),
                quantity(sum.needed()),
                amount(sum.price)
            )));
            if m.labour > 0. {
                ui.add_space(8.);
                ui.label(sub(format!("{}    {}", tr("Labour"), amount(m.labour))));
            }
        });
        if m.approximate {
            ui.colored_label(RED, tr("Large grid. Quantity uses net area and waste."));
        }
        stock(ui, m, &mut supply, &money);
        if r.price != m.rate.price {
            supply.source.checked.clear();
        }
        suppliers::source_fields(
            ui,
            &mut self.prices,
            &money,
            &mut supply.source,
            &mut r.price,
            sum.needed() > 1e-8,
            focus_invalid,
        );
        if tracked {
            ui.label(sub(
                "Stock is saved separately for each unit and pack size.",
            ));
        }
        if (reset || r != m.rate) && supply.source.validate().is_err() {
            // A change of unit may hide this supplier record. Keep it
            // accessible until the user can correct or clear the link.
            self.focus_invalid = true;
        } else if reset {
            self.home.pricing.materials.remove(key);
            supply.source.checked.clear();
            self.recalc = true;
        } else if r != m.rate || (!custom && !supply.source.checked.is_empty()) {
            // An accepted quote is a fixed price even if it happens to
            // match today's default.
            self.home.pricing.materials.insert(key.into(), r);
            self.recalc = true;
        }
        if supplies.get(&order_key).cloned().unwrap_or_default() != supply {
            if supply == Supply::default() {
                supplies.remove(&order_key);
            } else {
                supplies.insert(order_key, supply);
            }
            self.recalc = true;
        }
    }

    pub(super) fn measurements(&mut self, ui: &mut Ui) {
        let mut edit = None;
        let mut toggle = None;
        let all = !self.summary.materials.is_empty()
            && self
                .summary
                .materials
                .keys()
                .all(|k| self.expanded.contains(k));
        ui.horizontal(|ui| {
            ui.label(title("Measurements"));
            if !self.summary.materials.is_empty()
                && right_button(ui, if all { "Collapse all" } else { "Expand all" })
            {
                self.expanded.clear();
                if !all {
                    self.expanded.extend(self.summary.materials.keys().cloned());
                }
            }
        });
        if self.summary.materials.is_empty() {
            ui.label(sub("Draw a floor or wall to measure materials."));
            return;
        }
        let mut headings = Vec::new();
        if self.summary.floors > 0. {
            headings.push(format!("{}  {:.2} m²", tr("Floor"), self.summary.floors));
        }
        if self.summary.walls > 0. {
            headings.push(format!("{}  {:.2} m²", tr("Wall"), self.summary.walls));
        }
        if self.summary.ceilings > 0. {
            headings.push(format!(
                "{}  {:.2} m²",
                tr("Ceiling"),
                self.summary.ceilings
            ));
        }
        if !headings.is_empty() {
            ui.label(sub(headings.join("     ·     ")));
        }
        ui.separator();
        ui.spacing_mut().item_spacing.y = 4.;
        for (key, m) in &self.summary.materials {
            ui.push_id(key, |ui| {
                let expanded = self.expanded.contains(key);
                let mut detail = format!("{}   ·   {}", colour(m), net(m));
                if let Some(q) = m.pieces {
                    detail.push_str(&format!(
                        "   ·   {q} {}",
                        unit_name(m, Unit::Tile, q as f64)
                    ));
                }
                if let Some(litres) = m.litres {
                    detail.push_str(&format!("   ·   {litres:.2} L"));
                }
                let caption = material_name(m);
                let total = amount(self.money(), m.total());
                if line_row(
                    ui,
                    &caption,
                    &detail,
                    &total,
                    Some(m.surface.representative_color()),
                    Some(expanded),
                ) {
                    toggle = Some(key.clone());
                }
                if !expanded {
                    return;
                }
                ui.horizontal(|ui| {
                    ui.add_space(34.);
                    if ui.button(tr("Edit rate")).clicked() {
                        edit = Some(key.clone());
                    }
                });
                ui.spacing_mut().item_spacing.y = 3.;
                for u in &m.uses {
                    let room = if u.room.is_some() {
                        u.location(&self.home)
                    } else {
                        tr("Outside").to_owned()
                    };
                    let side = u
                        .wall
                        .map(|(id, side)| {
                            format!(
                                "   ·   {} #{id}  {}",
                                tr("Wall"),
                                tr(if side == WallSide::Right {
                                    "Right"
                                } else {
                                    "Left"
                                })
                            )
                        })
                        .unwrap_or_default();
                    let location = format!(
                        "{}   /   {room}{side}",
                        locale::display_name(&self.home.levels[u.level].name)
                    );
                    let units = if m.work == Work::Baseboard {
                        format!("{:.3} m", u.length)
                    } else {
                        format!("{:.3} m²", u.area)
                    };
                    let pieces = u
                        .pieces
                        .map(|q| format!("{q} {}   ·   ", unit_name(m, Unit::Tile, q as f64)))
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        if ui.available_width() > 440. {
                            ui.add_space(34.);
                        }
                        let width = (ui.available_width()
                            - if pieces.is_empty() { 106. } else { 175. })
                        .max(68.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 20.),
                            Flow::left_to_right(Align::Center),
                            |ui| {
                                ui.set_width(width);
                                clipped(ui, &location, FontId::proportional(14.), INK);
                            },
                        );
                        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                            ui.label(sub(format!("{pieces}{units}")));
                        });
                    });
                }
                ui.separator();
            });
        }
        if let Some(key) = toggle
            && !self.expanded.remove(&key)
        {
            self.expanded.insert(key);
        }
        if let Some(key) = edit {
            self.edit(LineId::Material(key));
        }
    }
}
