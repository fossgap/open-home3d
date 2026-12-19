use super::*;
use home_model::estimate::{Estimate, Material, Pricing, Rate, Unit, Work};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Rates,
    Measurements,
    Furniture,
}
pub(super) struct Draft {
    rev: u64,
    pricing: Pricing,
    floor: f64,
    paint: f64,
    summary: Estimate,
    selected: String,
    tab: Tab,
}
fn price(ui: &mut Ui, name: &str, v: &mut f64) {
    ui.label(tr(name));
    ui.add(
        egui::DragValue::new(v)
            .range(0.0..=1e9)
            .speed(0.1)
            .max_decimals(2)
            .suffix(" €"),
    );
}
fn percent(ui: &mut Ui, name: &str, value: &mut f64) {
    ui.label(tr(name));
    ui.add(
        egui::DragValue::new(value)
            .range(0.0..=100.)
            .speed(0.1)
            .max_decimals(2)
            .suffix(" %"),
    );
}
fn money(x: f64) -> String {
    format!("{x:.2} €")
}
fn name(m: &Material) -> String {
    let [r, g, b] = m.surface.color;
    let profile = m
        .profile
        .map(|[d, h]| format!(" {d} × {h} mm"))
        .unwrap_or_default();
    format!(
        "{}{profile} · {}  #{r:02X}{g:02X}{b:02X}",
        tr(m.work.label()),
        tr(&m.name)
    )
}
fn net(m: &Material) -> String {
    if m.work == Work::Baseboard {
        format!("{:.2} m", m.length)
    } else {
        format!("{:.2} m²", m.area)
    }
}
fn rate_controls(ui: &mut Ui, r: &mut Rate, m: &Material) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Sold by"));
        if m.work == Work::Baseboard {
            ui.label("m");
        } else {
            egui::ComboBox::from_id_salt("order-unit")
                .width(91.)
                .selected_text(tr(r.unit.label()))
                .show_ui(ui, |ui| {
                    for unit in [
                        Unit::SquareMetre,
                        Unit::Tile,
                        Unit::Pack,
                        Unit::Litre,
                        Unit::Tin,
                    ] {
                        ui.selectable_value(&mut r.unit, unit, tr(unit.label()));
                    }
                });
        }
        price(ui, "Price", &mut r.price);
        price(
            ui,
            if r.unit == Unit::Metre {
                "Labour / m"
            } else {
                "Labour / m²"
            },
            &mut r.labour,
        );
        percent(ui, "Waste", &mut r.waste);
    });
    if matches!(r.unit, Unit::Tin | Unit::Litre) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Coverage"));
            ui.add(
                egui::DragValue::new(&mut r.coverage)
                    .range(0.01..=10000.)
                    .speed(0.1)
                    .suffix(" m² / L"),
            );
            ui.label(tr("Coats"));
            ui.add(egui::DragValue::new(&mut r.coats).range(1..=20));
            if r.unit == Unit::Tin {
                ui.label(tr("Tin size"));
                ui.add(
                    egui::DragValue::new(&mut r.litres_per_tin)
                        .range(0.01..=10000.)
                        .speed(0.1)
                        .suffix(" L"),
                );
            }
        });
    } else if matches!(r.unit, Unit::Pack | Unit::Tile) || r.tile[0] > 0. {
        if r.tile[0] == 0. {
            r.tile = [300., 300.];
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Tile size"));
            ui.add(
                egui::DragValue::new(&mut r.tile[0])
                    .range(0.1..=100000.)
                    .suffix(" mm"),
            );
            ui.label("×");
            ui.add(
                egui::DragValue::new(&mut r.tile[1])
                    .range(0.1..=100000.)
                    .suffix(" mm"),
            );
            if r.unit == Unit::Pack {
                ui.label(tr("Pieces per pack"));
                ui.add(egui::DragValue::new(&mut r.per_pack).range(1..=100000));
            }
            ui.checkbox(&mut r.count_cuts, tr("Count cut tiles"))
                .on_hover_text(tr("Clear to reuse offcuts by area."));
        });
    }
    ui.horizontal_wrapped(|ui| {
        if m.work == Work::Baseboard {
            ui.label(format!("{}  {:.2} m", tr("Net length"), m.length));
        } else {
            ui.label(format!("{}  {:.2} m²", tr("Net area"), m.area));
        }
        if let Some(q) = m.pieces {
            ui.label(format!(" · {q} {}", tr("pieces")));
        }
        if let Some(q) = m.litres {
            ui.label(format!(" · {q:.2} L"));
        }
        let qty = match m.rate.unit {
            Unit::Litre | Unit::SquareMetre | Unit::Metre => format!("{:.2}", m.quantity),
            _ => format!("{:.0}", m.quantity),
        };
        ui.label(format!(
            " · {}   {qty} × {}   ·   {} {}",
            tr("Order"),
            money(m.rate.price),
            tr("Labour"),
            money(m.labour)
        ));
        ui.label(RichText::new(money(m.total())).font(bold(15.)).color(BLUE));
    });
    if m.approximate {
        ui.colored_label(RED, tr("Large grid. Quantity uses net area and waste."));
    }
}
impl Draft {
    fn new(p: &Project, rev: u64) -> Self {
        let summary = p.estimate();
        let initial = summary
            .materials
            .iter()
            .find(|(_, m)| m.work == Work::Floor && m.pieces.is_some())
            .or_else(|| {
                summary
                    .materials
                    .iter()
                    .find(|(_, m)| m.work == Work::Floor)
            })
            .or_else(|| summary.materials.first_key_value())
            .map(|(key, _)| key.clone())
            .unwrap_or_default();
        Self {
            rev,
            pricing: p.pricing.clone(),
            floor: p.floor_cost,
            paint: p.paint_cost,
            summary,
            selected: initial,
            tab: Tab::Rates,
        }
    }
    fn write(&self, p: &mut Project) {
        p.floor_cost = self.floor;
        p.paint_cost = self.paint;
        p.pricing = self.pricing.clone();
    }
    fn changed(&self, p: &Project) -> bool {
        p.floor_cost != self.floor || p.paint_cost != self.paint || p.pricing != self.pricing
    }
    fn update(&mut self, p: &Project) {
        let mut next = p.clone();
        self.write(&mut next);
        self.summary = next.estimate();
        if !self.summary.materials.contains_key(&self.selected) {
            self.selected = self
                .summary
                .materials
                .keys()
                .next()
                .cloned()
                .unwrap_or_default();
        }
    }
    fn rates(&mut self, ui: &mut Ui, p: &Project) {
        let before = (self.floor, self.paint, self.pricing.clone());
        ui.label(sub("Default rates apply until you customise a material."));
        ui.horizontal_wrapped(|ui| {
            price(ui, "Floor / m²", &mut self.floor);
            price(ui, "Paint / m²", &mut self.paint);
            price(ui, "Ceiling / m²", &mut self.pricing.ceiling);
        });
        ui.horizontal_wrapped(|ui| {
            price(ui, "Labour / m²", &mut self.pricing.labour);
            percent(ui, "Waste", &mut self.pricing.waste);
            percent(ui, "Tax", &mut self.pricing.tax);
            ui.checkbox(&mut self.pricing.outside, tr("Include outside faces"));
        });
        ui.separator();
        if let Some(m) = self.summary.materials.get(&self.selected) {
            ui.horizontal_wrapped(|ui| {
                let (area, _) = ui.allocate_exact_size(vec2(24., 24.), Sense::hover());
                ui.painter().rect_filled(area, 4., rgb(m.surface.color));
                egui::ComboBox::from_id_salt("material")
                    .width(354.)
                    .selected_text(name(m))
                    .show_ui(ui, |ui| {
                        for (key, m) in &self.summary.materials {
                            let custom = if self.pricing.materials.contains_key(key) {
                                "* "
                            } else {
                                ""
                            };
                            ui.selectable_value(
                                &mut self.selected,
                                key.clone(),
                                format!("{custom}{}   {}", name(m), net(m)),
                            );
                        }
                    });
            });
        }
        if let Some(m) = self.summary.materials.get(&self.selected) {
            let mut r = m.rate.clone();
            rate_controls(ui, &mut r, m);
            if r != m.rate {
                self.pricing.materials.insert(self.selected.clone(), r);
            }
            let custom = self.pricing.materials.contains_key(&self.selected);
            ui.horizontal_wrapped(|ui| {
                ui.label(sub(if custom {
                    "Custom rate"
                } else {
                    "Uses default rates"
                }));
                if ui
                    .add_enabled(custom, egui::Button::new(tr("Use defaults")))
                    .clicked()
                {
                    self.pricing.materials.remove(&self.selected);
                }
            });
        } else {
            ui.label(sub("Draw a floor or wall to measure materials."));
        }
        if (self.floor, self.paint) != (before.0, before.1) || self.pricing != before.2 {
            self.update(p)
        }
    }
    fn measurements(&mut self, ui: &mut Ui, p: &Project) {
        let mut edit = None;
        egui::ScrollArea::vertical()
            .id_salt("measurements")
            .auto_shrink([false, false])
            .max_height(339.)
            .show(ui, |ui| {
                if self.summary.materials.is_empty() {
                    ui.label(sub("Draw a floor or wall to measure materials."));
                }
                for (key, m) in &self.summary.materials {
                    ui.push_id(key, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(name(m)).color(INK).font(bold(14.)));
                            ui.label(format!("{}   ·   {}", net(m), money(m.total())));
                            if ui.button(tr("Edit rate")).clicked() {
                                edit = Some(key.clone());
                            }
                        });
                        for u in &m.uses {
                            let room = if u.room.is_some() {
                                u.location(p)
                            } else {
                                tr("Outside").to_string()
                            };
                            let wall = if let Some((id, side)) = u.wall {
                                format!(
                                    "   ·   {} #{id}  {}",
                                    tr("Wall"),
                                    tr(if side == WallSide::Right {
                                        "Right"
                                    } else {
                                        "Left"
                                    })
                                )
                            } else {
                                String::new()
                            };
                            let pieces = u.pieces.map_or_else(String::new, |v| {
                                format!("   ·   {v} {}", tr("pieces"))
                            });
                            let units = if m.work == Work::Baseboard {
                                format!("{:.3} m", u.length)
                            } else {
                                format!("{:.3} m²", u.area)
                            };
                            ui.label(sub(format!(
                                "{}   /   {room}{wall}   ·   {units}{pieces}",
                                p.levels[u.level].name
                            )));
                        }
                        ui.separator();
                    });
                }
            });
        if let Some(key) = edit {
            self.selected = key;
            self.tab = Tab::Rates
        }
    }
    fn furniture(&self, ui: &mut Ui, p: &Project) {
        ui.label(sub(
            "Illustrative prices in euros. Edit each furnishing in Inspect.",
        ));
        let pieces: Vec<_> = p
            .levels
            .iter()
            .flat_map(|l| {
                l.items
                    .iter()
                    .map(move |i| (l, i.name.clone(), i.price))
                    .chain(
                        l.walls
                            .iter()
                            .flat_map(|w| &w.openings)
                            .filter(|o| o.joinery.price > 0.)
                            .map(move |o| (l, o.label(), o.joinery.price)),
                    )
            })
            .collect();
        egui::ScrollArea::vertical()
            .id_salt("shopping")
            .auto_shrink([false, false])
            .max_height(310.)
            .show_rows(ui, 25., pieces.len(), |ui, range| {
                for (l, name, price) in &pieces[range] {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 136.;
                        ui.add_sized([w * 0.34, 25.], egui::Label::new(&l.name).truncate());
                        ui.add_sized([w * 0.66, 25.], egui::Label::new(tr(name)).truncate());
                        ui.label(money(*price));
                    });
                }
            });
    }
    fn totals(&self, ui: &mut Ui) {
        let e = &self.summary;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (name, amount) in [
                ("Furniture", e.furniture),
                ("Materials", e.material),
                ("Labour", e.labour),
                ("Tax", e.tax),
            ] {
                ui.label(sub(format!("{}   {}", tr(name), money(amount))));
                ui.add_space(8.);
            }
        });
        ui.label(title(format!(
            "{}   {}",
            tr("Estimated total"),
            money(e.total())
        )));
    }
}
impl Editor {
    pub(super) fn costs(&mut self, ctx: &egui::Context) {
        let rev = self.history.revision();
        let p = self.history.project();
        let mut draft = self
            .tools
            .prices
            .take()
            .filter(|d| d.rev == rev)
            .unwrap_or_else(|| Draft::new(p, rev));
        let mut open = true;
        let mut apply = false;
        let mut export = false;
        let mut cancel = false;
        dialog(ctx, "Costs & shopping list", 679.)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 110.).clamp(455., 769.));
                ui.horizontal_wrapped(|ui| {
                    for (value, name) in [
                        (Tab::Rates, "Rates"),
                        (Tab::Measurements, "Measurements"),
                        (Tab::Furniture, "Furniture"),
                    ] {
                        ui.selectable_value(&mut draft.tab, value, tr(name));
                    }
                });
                ui.separator();
                match draft.tab {
                    Tab::Rates => draft.rates(ui, p),
                    Tab::Measurements => draft.measurements(ui, p),
                    Tab::Furniture => draft.furniture(ui, p),
                }
                draft.totals(ui);
                ui.horizontal_wrapped(|ui| {
                    apply = primary(ui, "Apply rates").clicked();
                    export = ui.button(tr("Apply and export CSV")).clicked();
                    cancel = ui.button(tr("Cancel")).clicked();
                });
            });
        if apply || export {
            if draft.changed(p)
                && self
                    .change("Set rates", |p| {
                        draft.write(p);
                        Ok(())
                    })
                    .is_none()
            {
                self.tools.prices = Some(draft);
                return;
            }
            self.tools.budget = false;
            if export {
                self.file(FileOp::Output(Output::List));
            }
        } else if !open || cancel || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.tools.budget = false;
        } else {
            self.tools.prices = Some(draft);
        }
    }
}
