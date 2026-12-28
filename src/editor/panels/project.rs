//! Project-wide actions stay on the overview. A level and its blueprint
//! each have a separate, floor-specific view in the same column.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::editor) enum ProjectPage {
    Overview,
    Level,
    Blueprint,
}

pub(super) fn name_field(ui: &mut Ui, label: &str, name: &mut String) -> bool {
    ui.label(RichText::new(tr(label)).font(bold(14.)));
    let field = ui.add(
        egui::TextEdit::singleline(name)
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(7, 6)),
    );
    accessibility::field(&field, label, false);
    field.changed()
}

fn layer_toggle(ui: &mut Ui, label: &str, state: bool, lock: bool, width: f32) -> bool {
    let (glyph, action, field) = match (lock, state) {
        (false, true) => ("Show", "Hide", "Visible"),
        (false, false) => ("Hide", "Show", "Visible"),
        (true, true) => ("Locked", "Unlock", "Lock"),
        (true, false) => ("Unlocked", "Lock", "Lock"),
    };
    let (r, response) = ui.allocate_exact_size(vec2(width, 29.), Sense::click());
    row_background(ui, r, &response, lock && state);
    let active = response.hovered() || response.has_focus();
    let fg = if active || lock && state {
        BLUE
    } else if state {
        INK
    } else {
        MUTED
    };
    if !lock {
        row_text(
            ui,
            Rect::from_min_max(r.min + vec2(4., 0.), r.max - vec2(32., 0.)),
            tr(label),
            FontId::proportional(14.5),
            fg,
        );
    }
    let at = r.right_center() - vec2(16., 0.);
    icon(
        ui.painter(),
        Rect::from_center_size(at, Vec2::splat(18.)),
        glyph,
        fg,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            ui.is_enabled(),
            state,
            format!("{} · {}", tr(label), tr(field)),
        )
    });
    response
        .on_hover_text(format!("{} · {}", tr(action), tr(label)))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

impl Editor {
    pub(super) fn project_panel(&mut self, ui: &mut Ui) {
        use ProjectPage::*;
        let page = self.tools.project_page;
        if page != Overview {
            let back = ui
                .horizontal(|ui| {
                    let response = control(ui, "Previous", "", false, false);
                    accessibility::field(&response, "Back to project", false);
                    ui.label(title(if page == Level {
                        "Level settings"
                    } else {
                        "Blueprint"
                    }));
                    response.on_hover_text(tr("Back to project")).clicked()
                })
                .inner;
            if back {
                self.project_overview();
                return;
            }
        }
        let floor = self.floor().id;
        sidebar_scroll(
            ui,
            ("project", page, (page != Overview).then_some(floor)),
            |ui| match page {
                Overview => self.overview(ui),
                Level => self.level_settings(ui),
                Blueprint => self.blueprint_settings(ui),
            },
        );
    }

    pub(in crate::editor) fn project_overview(&mut self) {
        if self.tool == Tool::Calibrate {
            self.set_tool(Tool::Select);
        }
        self.tools.project_page = ProjectPage::Overview;
        self.side = Side::House;
        self.sidebar = true;
    }

    pub(in crate::editor) fn technical_overlay(&mut self, ui: &mut Ui) {
        if self.floor().has_services() {
            let mut shown = !self.floor().services_hidden;
            if ui.checkbox(&mut shown, tr("Technical overlay")).changed() {
                let level = self.level;
                self.modified(ui, "Technical overlay", move |p| {
                    p.levels[level].services_hidden = !shown;
                    Ok(())
                });
            }
        }
    }

    fn overview(&mut self, ui: &mut Ui) {
        let mut name = self.project().name.clone();
        if name_field(ui, "Project name", &mut name) {
            self.modified(ui, "Rename project", move |p| {
                p.name = name;
                Ok(())
            })
        }
        ui.add_space(8.);
        self.levels(ui);
        section(ui, "Layers");
        self.layer_controls(ui);
        section(ui, "Floor plan");
        ui.checkbox(&mut self.labels, tr("Room labels"));
        ui.checkbox(&mut self.dimensions, tr("Inside dimensions"));
        self.technical_overlay(ui);
        let exists = self.floor().blueprint.is_some();
        let label = if exists {
            "Edit blueprint"
        } else {
            "Import blueprint"
        };
        if action_row(ui, "Plan", label)
            .on_hover_text(tr(if exists {
                "Blueprint"
            } else {
                "Load image, SVG or PDF…"
            }))
            .clicked()
        {
            if exists || self.floor().layers[3].locked {
                self.tools.project_page = ProjectPage::Blueprint;
            } else {
                self.file(FileOp::Blueprint);
            }
        }
        section(ui, "Project tools");
        if action_row(ui, "Costs", "Costs & shopping list").clicked() {
            self.tools.budget = true;
        }
        if action_row(ui, "Sun", "Daylight & shadows").clicked() {
            self.tools.light = true;
        }
        if action_row(ui, "History", "Design history")
            .on_hover_text(tr("Project history…    Ctrl+H"))
            .clicked()
        {
            self.open_timeline();
        }
        let assets = !self.project().assets.is_empty();
        let credits = ui
            .add_enabled_ui(assets, |ui| {
                action_row(ui, "Files", "Embedded files & credits…")
            })
            .inner;
        if !assets {
            credits.on_disabled_hover_text(tr("No embedded files yet."));
        } else if credits
            .on_hover_text(tr("Embedded files and credits"))
            .clicked()
        {
            self.edit_assets(None);
        }
        if !self.adapter.is_empty() {
            ui.separator();
            ui.add(egui::Label::new(sub(&self.adapter)).wrap());
        }
    }

    /// Adding a floor from the middle of a house must not put it at the
    /// same height as its neighbour. A copy still comes from the active floor.
    pub(in crate::editor) fn next_level_elevation(&self, basement: bool) -> f64 {
        let heights = self.project().levels.iter().map(|floor| floor.elevation);
        if basement {
            heights.fold(f64::INFINITY, f64::min) - 2800.
        } else {
            heights.fold(f64::NEG_INFINITY, f64::max) + 2800.
        }
    }

    fn new_level_name(&self, basement: bool) -> String {
        let levels = &self.project().levels;
        let mut number = 1;
        loop {
            let name = match (basement, number) {
                (true, 1) => tr("Basement").to_owned(),
                (true, n) => format!("{} {n}", tr("Basement")),
                (false, n) => locale::with_value("Floor {value}", n),
            };
            if !levels.iter().any(|floor| floor.name == name) {
                return name;
            }
            number += 1;
        }
    }

    fn levels(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(title("Levels"));
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                let add = ui
                    .menu_button(tr("Add"), |ui| {
                        let level = self.level;
                        for (label, action, basement, copy) in [
                            ("New floor above", "Add floor", false, None),
                            ("Basement", "Basement", true, None),
                            ("Copy current floor", "Copy floor", false, Some(level)),
                        ] {
                            let elevation = self.next_level_elevation(basement);
                            let height = length_text(elevation, self.project().imperial);
                            if ui
                                .button(tr(label))
                                .on_hover_text(format!("{} · {height}", tr("Elevation")))
                                .clicked()
                            {
                                ui.close();
                                let name = self.new_level_name(basement);
                                if let Some(index) =
                                    self.change(action, |p| p.add_level(&name, elevation, copy))
                                {
                                    self.choose_level(index);
                                }
                            }
                        }
                        ui.separator();
                        if ui
                            .button(tr("Add floor from template…"))
                            .on_hover_text(tr("Copy the first level of a saved home"))
                            .clicked()
                        {
                            ui.close();
                            self.file(FileOp::Template);
                        }
                    })
                    .response;
                accessibility::field(&add, "Add floor", false);
                add.on_hover_text(tr("Add floor"));
            });
        });
        let indices = self.level_order();
        let mut choose = None;
        let spacing = ui.spacing().item_spacing.y;
        // Leave the pencil clear of the inner scrollbar on taller houses.
        let gutter = if indices.len() > 4 { 11. } else { 0. };
        let mut list = ScrollArea::vertical()
            .id_salt("level list")
            .max_height(4. * 31. + 3. * spacing)
            .auto_shrink([false, true]);
        let key = ui.make_persistent_id("active level");
        let active = self.floor().id;
        if ui.data_mut(|d| d.remove_temp::<Id>(key)) != Some(active)
            && let Some(n) = indices.iter().position(|&i| i == self.level)
        {
            list = list.vertical_scroll_offset(n.saturating_sub(2) as f32 * (31. + spacing));
        }
        ui.data_mut(|d| d.insert_temp(key, active));
        list.show_rows(ui, 31., indices.len(), |ui, range| {
            for &index in &indices[range] {
                let level = &self.project().levels[index];
                let selected = self.level == index;
                let name = locale::display_name(&level.name);
                let height = length_text(level.elevation, self.project().imperial);
                let caption = format!("{name} · {height}");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    let width = ui.available_width() - 32. - gutter;
                    let (r, response) = ui.allocate_exact_size(vec2(width, 31.), Sense::click());
                    row_background(ui, r, &response, selected);
                    let color = if selected { BLUE } else { INK };
                    let compact = r.width() < 190.;
                    if selected {
                        icon(
                            ui.painter(),
                            Rect::from_center_size(
                                r.left_center() + vec2(if compact { 10. } else { 13. }, 0.),
                                Vec2::splat(15.),
                            ),
                            "Check",
                            color,
                        );
                    }
                    let right = ui.painter().text(
                        r.right_center() - vec2(if compact { 5. } else { 7. }, 0.),
                        Align2::RIGHT_CENTER,
                        height,
                        FontId::proportional(13.),
                        if selected { BLUE } else { MUTED },
                    );
                    row_text(
                        ui,
                        Rect::from_min_max(
                            r.min + vec2(if compact { 20. } else { 25. }, 0.),
                            pos2(right.left() - 5., r.bottom()),
                        ),
                        name,
                        if selected {
                            bold(14.)
                        } else {
                            FontId::proportional(14.)
                        },
                        color,
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            ui.is_enabled(),
                            selected,
                            &caption,
                        )
                    });
                    if response
                        .on_hover_text(caption)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        && !selected
                    {
                        choose = Some((index, false));
                    }
                    let response = control(ui, "Pencil", "", false, false);
                    accessibility::choice(&response, "Edit level", name);
                    if response
                        .on_hover_text(format!("{} · {name}", tr("Level settings")))
                        .clicked()
                    {
                        choose = Some((index, true));
                    }
                });
            }
        });
        if let Some((index, edit)) = choose {
            if index != self.level {
                self.choose_level(index);
            }
            if edit {
                self.tools.project_page = ProjectPage::Level;
            }
        }
        // This preference also applies to the next floor the user adds.
        if ui
            .checkbox(&mut self.all_levels, tr("Show all levels in 3D"))
            .changed()
        {
            self.view = View::Orbit;
            self.refresh()
        }
    }

    fn layer_controls(&mut self, ui: &mut Ui) {
        let level = self.level;
        let mut layers = self.floor().layers;
        for (index, label) in ["Structure", "Furniture", "Notes", "Blueprint"]
            .into_iter()
            .enumerate()
        {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 32. - ui.spacing().item_spacing.x;
                    let layer = &mut layers[index];
                    if layer_toggle(ui, label, !layer.hidden, false, width) {
                        layer.hidden = !layer.hidden;
                    }
                    if layer_toggle(ui, label, layer.locked, true, 32.) {
                        layer.locked = !layer.locked;
                    }
                });
            });
        }
        if self.floor().layers != layers {
            self.change("Change layer", |p| {
                p.levels[level].layers = layers;
                Ok(())
            });
        }
        let hidden = self.floor().hidden_ids().count();
        if hidden > 0 {
            ui.menu_button(
                locale::with_value("Hidden objects ({value})", hidden),
                |ui| self.restore_menu(ui),
            );
        }
    }

    fn level_settings(&mut self, ui: &mut Ui) {
        let level = self.level;
        let imp = self.project().imperial;
        let mut name = self.floor().name.clone();
        let mut elevation = self.floor().elevation;
        let renamed = name_field(ui, "Level name", &mut name);
        if value(ui, "Elevation", &mut elevation, -1e6..=1e6, imp) || renamed {
            self.modified(ui, "Edit level", move |p| {
                p.levels[level].name = name;
                p.levels[level].elevation = elevation;
                Ok(())
            })
        }
        section(ui, "Floor and ceiling");
        let mut settings = self.floor().storey;
        value(ui, "Slab thickness", &mut settings.slab, 0.0..=5000., imp);
        let mut automatic = settings.ceiling.is_none();
        if ui
            .checkbox(&mut automatic, tr("Follow wall heights"))
            .changed()
        {
            settings.ceiling = (!automatic).then(|| {
                self.floor()
                    .walls
                    .iter()
                    .map(|w| w.height.max(w.end_height))
                    .reduce(f64::max)
                    .unwrap_or(HEIGHT)
                    .clamp(1., 100000.)
            });
        }
        if let Some(h) = &mut settings.ceiling {
            value(ui, "Ceiling height", h, 1.0..=100_000., imp);
        }
        if settings != self.floor().storey {
            self.modified(ui, "Floor and ceiling", move |p| {
                p.levels[level].storey = settings;
                Ok(())
            });
        }
        section(ui, "Floor plan");
        let project = self
            .displayed
            .as_deref()
            .or(self.draft.as_ref())
            .unwrap_or_else(|| self.history.project());
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.), Sense::hover());
        let parts = preview_parts(&project.levels[level], false);
        floor_preview(ui, r, project, parts, &mut self.cache);
        ui.add_space(12.);
        ui.separator();
        ui.add_enabled_ui(self.project().levels.len() > 1, |ui| {
            ui.menu_button(RichText::new(tr("Remove floor")).color(RED), |ui| {
                ui.set_width(265.);
                ui.with_layout(Flow::top_down(Align::Min), |ui| {
                    let name = locale::display_name(&self.floor().name);
                    ui.label(locale::with_value(
                        "Remove “{value}” and its contents?",
                        name,
                    ));
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        ui.close();
                    }
                    if ui
                        .button(RichText::new(tr("Remove floor")).color(RED))
                        .clicked()
                    {
                        ui.close();
                        if self
                            .change("Remove floor", |p| {
                                p.levels.remove(level);
                                Ok(())
                            })
                            .is_some()
                        {
                            self.choose_level(level.saturating_sub(1));
                            self.project_overview();
                        }
                    }
                });
            });
        });
    }
}

impl Editor {
    fn blueprint_settings(&mut self, ui: &mut Ui) {
        let level = self.level;
        let imp = self.project().imperial;
        let layer = self.floor().layers[3];
        let floor = locale::display_name(&self.floor().name);
        ui.add(egui::Label::new(sub(floor)).truncate())
            .on_hover_text(floor);
        if layer.locked {
            note_box(ui, "Unlock the blueprint layer first.");
            if ui.button(tr("Unlock")).clicked() {
                self.change("Change layer", |p| {
                    p.levels[level].layers[3].locked = false;
                    Ok(())
                });
            }
            // The layer lock prevents edits, but its source, dimensions and
            // scan settings are still useful when checking a drawing.
            ui.disable();
        }
        let Some(mut bp) = self.floor().blueprint.clone() else {
            if primary(ui, "Load image, SVG or PDF…").clicked() {
                self.file(FileOp::Blueprint);
            }
            return;
        };
        if let Some(asset) = self
            .project()
            .assets
            .get(bp.original.as_ref().unwrap_or(&bp.asset))
        {
            ui.add(egui::Label::new(&asset.name).truncate())
                .on_hover_text(&asset.name);
        }
        if layer.hidden && ui.button(tr("Show blueprint")).clicked() {
            self.change("Change layer", |p| {
                p.levels[level].layers[3].hidden = false;
                Ok(())
            });
        }
        self.paper_controls(ui);
        // Changing PDF pages or restoring the source replaces the entire
        // blueprint. Never reapply values copied from the old page.
        if self.floor().blueprint.as_ref() != Some(&bp) {
            return;
        }
        section(ui, "Scale and position");
        value(ui, "Width", &mut bp.width, 10.0..=1e6, imp);
        value(ui, "X", &mut bp.origin.x, -1e6..=1e6, imp);
        value(ui, "Y", &mut bp.origin.y, -1e6..=1e6, imp);
        let mut percent = bp.opacity * 100.;
        if labelled_slider(
            ui,
            "Opacity",
            egui::Slider::new(&mut percent, 5.0..=100.).suffix(" %"),
        ) {
            bp.opacity = percent / 100.;
        }
        if self.tool == Tool::Calibrate {
            ui.label(sub("Pick both ends of a known distance"));
            if ui.button(tr("Cancel")).clicked() {
                self.set_tool(Tool::Select);
            }
        } else if ui.button(tr("Calibrate from two points")).clicked() {
            // A span can also come from the plan while the image is hidden.
            self.plan.reference = 0.;
            self.set_tool(Tool::Calibrate);
            if self.layout == Layout::Model {
                self.layout = Layout::Split;
            }
        }
        if self.plan.reference > 0. {
            value(ui, "Known span", &mut self.tools.reference, 10.0..=1e6, imp);
            if primary(ui, "Set scale").clicked() {
                match exchange::calibrate(bp.width, self.plan.reference, self.tools.reference) {
                    Ok(width) => {
                        bp.width = width;
                        self.plan = PlanState::default();
                    }
                    Err(error) => self.fail(error),
                }
            }
        }
        if Some(&bp) != self.floor().blueprint.as_ref() {
            self.modified(ui, "Adjust blueprint", move |p| {
                p.levels[level].blueprint = Some(bp);
                Ok(())
            })
        }
        section(ui, "Wall detection");
        labelled_slider(
            ui,
            "Threshold",
            egui::Slider::new(&mut self.tools.trace.threshold, 10..=230),
        );
        value(
            ui,
            "Min. wall",
            &mut self.tools.trace.min_mm,
            150.0..=10000.,
            imp,
        );
        ui.checkbox(
            &mut self.tools.trace.thickness,
            tr("Estimate wall thickness"),
        );
        ui.checkbox(&mut self.tools.trace.openings, tr("Find doors and windows"))
            .on_hover_text(tr("Look for gaps between aligned wall strokes. Check the opening types in the preview."));
        self.scan_settings(ui);
        self.trace_controls(ui);
        ui.add_space(8.);
        ui.separator();
        if ui.button(tr("Replace blueprint…")).clicked() {
            self.file(FileOp::Blueprint);
        }
        if ui
            .button(RichText::new(tr("Remove blueprint")).color(RED))
            .clicked()
            && self
                .change("Remove blueprint", |p| {
                    p.levels[level].blueprint = None;
                    Ok(())
                })
                .is_some()
        {
            self.plan.reference = 0.;
            self.project_overview();
        }
    }

    fn scan_settings(&mut self, ui: &mut Ui) {
        ui.collapsing(tr("Scan settings"), |ui| {
            use exchange::TraceInk;
            let label = |ink| tr(match ink {
                TraceInk::Auto => "Automatic",
                TraceInk::Dark => "Dark lines",
                TraceInk::Light => "Light lines",
            });
            ui.horizontal_wrapped(|ui| {
                let description = ui.label(tr("Line colour"));
                egui::ComboBox::from_id_salt("drawing-ink")
                    .selected_text(label(self.tools.trace.ink))
                    .show_ui(ui, |ui| {
                        for ink in [TraceInk::Auto, TraceInk::Dark, TraceInk::Light] {
                            ui.selectable_value(&mut self.tools.trace.ink, ink, label(ink));
                        }
                    })
                    .response
                    .labelled_by(description.id)
                    .on_hover_text(tr("Choose the colour of the walls on the source drawing."));
            });
            ui.checkbox(&mut self.tools.trace.angles, tr("Find angled walls"))
                .on_hover_text(tr("Keep the rotation of the original page."));
            ui.checkbox(&mut self.tools.trace.clean, tr("Clean up speckles"));
            ui.checkbox(&mut self.tools.trace.shadows, tr("Correct paper shadows"));
            ui.checkbox(&mut self.tools.trace.recognize, tr("Recognise symbols locally"))
                .on_hover_text(tr(
                    "Read door and window symbols and leave likely furniture and dimension lines unchecked.",
                ));
        });
    }
}

fn labelled_slider(ui: &mut Ui, label: &str, slider: egui::Slider<'_>) -> bool {
    ui.horizontal(|ui| {
        ui.label(tr(label));
        ui.spacing_mut().slider_width = (ui.available_width() - 62.).clamp(64., 100.);
        let field = ui.add(slider);
        accessibility::field(&field, label, false);
        field.changed()
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_levels_keep_clear_of_the_house_and_existing_names() {
        let mut house = Project::blank();
        let lower_name = tr("Basement");
        let upper_name = locale::with_value("Floor {value}", 1);
        house.add_level(&upper_name, 3100., None).unwrap();
        house.add_level(lower_name, -2500., None).unwrap();
        let editor = Editor::from_project(house, None);
        assert_eq!(editor.level, 0);
        assert_eq!(editor.level_order(), [1, 0, 2]);
        assert_eq!(editor.next_level_elevation(false), 5900.);
        assert_eq!(editor.next_level_elevation(true), -5300.);
        assert_eq!(editor.new_level_name(true), format!("{lower_name} 2"));
        assert_eq!(
            editor.new_level_name(false),
            locale::with_value("Floor {value}", 2)
        );
    }
}
