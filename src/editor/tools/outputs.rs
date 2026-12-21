//! Choose a destination first. The settings, filename and primary action
//! all come from that choice, including the scope used by the file writer.
use super::*;
use render::Media;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Page {
    #[default]
    Tour,
    Render,
    Drawings,
    Model,
    Details,
}

impl Page {
    const ALL: [Self; 5] = [
        Self::Tour,
        Self::Render,
        Self::Drawings,
        Self::Model,
        Self::Details,
    ];

    fn description(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Tour => ("Tour", "Walkthrough", "HTML"),
            Self::Render => ("Camera", "Images and video", "PNG  ·  360°  ·  MP4"),
            Self::Drawings => ("Plan", "Drawings", "PDF  ·  SVG  ·  PNG"),
            Self::Model => ("3D", "3D model", "GLB · OBJ · DAE · KMZ"),
            Self::Details => ("Files", "Project details", "CSV  ·  JSON"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Model {
    #[default]
    Glb,
    Gltf,
    Obj,
    Collada,
    Studio,
    Kmz,
}

impl Model {
    const ALL: [Self; 6] = [
        Self::Glb,
        Self::Gltf,
        Self::Obj,
        Self::Collada,
        Self::Studio,
        Self::Kmz,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Glb => "GLB",
            Self::Gltf => "glTF",
            Self::Obj => "Wavefront OBJ",
            Self::Collada => "COLLADA  ·  DAE",
            Self::Studio => "3D Studio  ·  3DS",
            Self::Kmz => "KMZ",
        }
    }

    fn output(self, bundle: bool, located: bool) -> Output {
        match self {
            Self::Glb => Output::Glb,
            Self::Gltf => Output::Gltf,
            Self::Obj if bundle => Output::ObjBundle,
            Self::Obj => Output::Obj,
            Self::Collada if bundle => Output::DaeBundle,
            Self::Collada => Output::Dae,
            Self::Studio if bundle => Output::StudioBundle,
            Self::Studio => Output::Studio,
            Self::Kmz if located => Output::KmzLocated,
            Self::Kmz => Output::Kmz,
        }
    }
}

#[derive(Default)]
pub(super) struct Options {
    page: Page,
    model: Model,
    bundle: bool,
    located: bool,
    picture: bool,
    json: bool,
}

/// Print preview has a second decision (sheet size and file type) before
/// the chooser. A plan picture uses the editor's exact onscreen pixels.
#[derive(Clone, Copy)]
enum Destination {
    Print,
    File(FileOp),
}

impl Options {
    fn destination(&self, media: Media) -> Destination {
        let file = match self.page {
            Page::Tour => FileOp::Output(Output::Html),
            Page::Render => FileOp::Capture(media),
            Page::Drawings if self.picture => FileOp::PlanPicture,
            Page::Drawings => return Destination::Print,
            Page::Model => FileOp::Output(self.model.output(self.bundle, self.located)),
            Page::Details => FileOp::Output(if self.json {
                Output::Json
            } else {
                Output::List
            }),
        };
        Destination::File(file)
    }

    fn navigation(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 5.;
        let height = ((ui.available_height() - 20.) / 5.).clamp(47., 62.);
        for page in Page::ALL {
            let (glyph, name, formats) = page.description();
            let selected = page == self.page;
            let (r, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
            row_background(ui, r, &response, selected);
            let fg = if selected || response.hovered() || response.has_focus() {
                BLUE
            } else {
                INK
            };
            icon(
                ui.painter(),
                Rect::from_center_size(r.left_center() + vec2(20., 0.), Vec2::splat(21.)),
                glyph,
                fg,
            );
            let left = r.left() + 40.;
            let right = r.right() - 6.;
            let row = |d: f32| {
                Rect::from_min_max(
                    pos2(left, r.center().y + d - 10.),
                    pos2(right, r.center().y + d + 10.),
                )
            };
            row_text(ui, row(-10.), tr(name), bold(14.5), fg);
            row_text(ui, row(10.), formats, FontId::proportional(13.), MUTED);
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    ui.is_enabled(),
                    selected,
                    tr(name),
                )
            });
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.page = page;
            }
        }
    }

    fn model_options(&mut self, ui: &mut Ui, coordinates: &str) {
        ui.label(title("3D model"));
        ui.horizontal(|ui| {
            ui.label(tr("Format"));
            let popup = egui::ComboBox::from_id_salt("3d-file")
                .selected_text(self.model.name())
                .width(ui.available_width())
                .height(250.)
                .show_ui(ui, |ui| {
                    for model in Model::ALL {
                        if ui
                            .selectable_value(&mut self.model, model, model.name())
                            .changed()
                        {
                            self.located = false;
                            ui.close();
                        }
                    }
                });
            accessibility::choice(&popup.response, "Format", self.model.name());
        });
        match self.model {
            Model::Glb | Model::Gltf => {
                ui.label(sub("One file with geometry, materials and textures."));
            }
            Model::Obj | Model::Collada | Model::Studio => {
                ui.checkbox(&mut self.bundle, tr("Include textures in a ZIP file"));
                let description = match self.model.output(self.bundle, false) {
                    Output::ObjBundle => "OBJ + MTL + PNG",
                    Output::DaeBundle => "DAE + PNG",
                    Output::StudioBundle => "3DS + PNG",
                    _ => tr("Material colours only"),
                };
                ui.label(sub(description));
            }
            Model::Kmz => {
                ui.checkbox(
                    &mut self.located,
                    tr("Include project coordinates and north direction"),
                )
                .on_hover_text(tr(
                    "Share the exact coordinates and north direction from Sun settings.",
                ));
                ui.label(sub(if self.located {
                    locale::with_value("KMZ at {value}", coordinates)
                } else {
                    tr("KMZ at 0°, 0°").to_owned()
                }));
            }
        }
    }
}

fn switch(ui: &mut Ui, state: &mut bool, first: &str, second: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(state, false, tr(first));
        ui.selectable_value(state, true, tr(second));
    });
}

impl Editor {
    pub(in crate::editor) fn open_export(&mut self) {
        self.tools.outputs.located = false;
        self.tools.tour_all = false;
        self.tools.export = true;
    }

    fn export_scope(&mut self, ui: &mut Ui, all: bool, page: Page) {
        let project = self
            .draft
            .as_ref()
            .unwrap_or_else(|| self.history.project());
        let visible = if page == Page::Details {
            project
        } else {
            self.displayed.as_deref().unwrap_or(project)
        };
        let single = !all || visible.levels.len() == 1;
        let width = (ui.available_width() * 0.52).clamp(100., 253.);
        let height = if single { 166. } else { 94. };
        let order = if single {
            vec![self.level]
        } else {
            self.level_order()
        };
        for index in order {
            let level = &visible.levels[index];
            let parts @ (walls, rooms, items) = preview_parts(level, page == Page::Details);
            if page == Page::Tour
                && !single
                && walls.is_empty()
                && rooms.is_empty()
                && items.is_empty()
            {
                continue;
            }
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                floor_preview(ui, r, visible, parts, &mut self.cache);
                ui.add_space(5.);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    ui.spacing_mut().interact_size.y = 17.;
                    let name = locale::display_name(&level.name);
                    ui.horizontal(|ui| {
                        let label =
                            egui::Label::new(RichText::new(name).font(bold(15.))).truncate();
                        if visible.levels.len() > 1 {
                            let height = length_text(level.elevation, visible.imperial);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(sub(height));
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(label).on_hover_text(name);
                                        },
                                    );
                                },
                            );
                        } else {
                            ui.add(label).on_hover_text(name);
                        }
                    });
                    let counts = [
                        ("Rooms", rooms.len()),
                        ("Furniture", items.len()),
                        ("Saved viewpoints", level.shots.len()),
                    ];
                    for (label, count) in counts {
                        if label != "Saved viewpoints" || page == Page::Tour {
                            ui.horizontal(|ui| {
                                ui.add(egui::Label::new(sub(label)).wrap());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(RichText::new(count.to_string()).font(bold(14.)));
                                    },
                                );
                            });
                        }
                    }
                });
            });
        }
    }

    fn export_settings(&mut self, ui: &mut Ui) {
        let page = self.tools.outputs.page;
        let multiple = self.project().levels.len() > 1;
        match page {
            Page::Tour => {
                ui.label(title("Interactive walkthrough"));
                ui.label(tr("One offline HTML file with saved viewpoints."));
                ui.label(sub("Open the file in a browser to explore the home in 3D."));
            }
            Page::Render => return self.render_options(ui),
            Page::Drawings => {
                ui.label(title("Drawings"));
                let picture = &mut self.tools.outputs.picture;
                switch(ui, picture, "Scale drawing", "Floor plan picture");
                if !*picture {
                    ui.label(tr("Plan, elevation or section on a measured sheet."));
                }
                ui.label(sub(if *picture {
                    "Capture the plan exactly as shown, including zoom, grid and labels."
                } else {
                    "Set scale, paper size and floors in print preview. Save a PDF or export one sheet as SVG or PNG."
                }));
            }
            Page::Model => {
                let sun = &self.project().sun;
                let location = format!("{:.5}°, {:.5}°", sun.latitude, sun.longitude);
                self.tools.outputs.model_options(ui, &location);
            }
            Page::Details => {
                ui.label(title("Project details"));
                let assets = !self.project().assets.is_empty();
                let json = &mut self.tools.outputs.json;
                switch(ui, json, "Shopping list   CSV", "Project data   JSON");
                if !*json {
                    ui.label(sub(
                        "Quantities, dimensions and costs for the whole project.",
                    ));
                } else if !assets {
                    ui.label(sub(
                        "Project data for other tools. Images and 3D file contents are excluded.",
                    ));
                }
                if assets {
                    if ui
                        .button(tr("Review embedded files and credits…"))
                        .clicked()
                    {
                        self.tools.export = false;
                        self.edit_assets(None);
                        return;
                    }
                    ui.label(sub(
                        "Check the sharing rights of imported assets. JSON excludes binary data.",
                    ));
                }
            }
        }
        let all = match page {
            Page::Tour => Some(&mut self.tools.tour_all),
            Page::Model => Some(&mut self.tools.export_all),
            _ => None,
        };
        if let Some(all) = all {
            section(ui, "Levels");
            if multiple {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(all, tr("Include all levels"));
                    if *all && page == Page::Tour {
                        ui.add_space(5.);
                        ui.label(sub("All floors with visible geometry"));
                    }
                });
            } else {
                *all = false;
            }
            let include = *all;
            self.export_scope(ui, include, page);
        } else {
            let include = page == Page::Details;
            section(ui, if include { "Levels" } else { "Current floor" });
            self.export_scope(ui, include, page);
        }
    }

    fn export_footer(&mut self, ui: &mut Ui) {
        let cfg = self.tools.output;
        let destination = self.tools.outputs.destination(cfg.media);
        let label = match destination {
            Destination::Print => tr("Print preview").to_owned(),
            Destination::File(FileOp::Output(Output::Html)) => tr("Save walkthrough").to_owned(),
            Destination::File(FileOp::Capture(Media::Movie)) => tr("Render MP4").to_owned(),
            Destination::File(FileOp::Capture(_)) => tr("Render PNG").to_owned(),
            Destination::File(FileOp::PlanPicture) => tr("Save PNG").to_owned(),
            Destination::File(FileOp::Output(output)) => {
                locale::with_value("Export {value}", output.ext()[0].to_uppercase())
            }
            Destination::File(_) => unreachable!(),
        };
        let render = self.tools.outputs.page == Page::Render;
        let ready = self.job.is_none()
            || matches!(
                destination,
                Destination::Print | Destination::File(FileOp::PlanPicture)
            );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled_ui(ready, |ui| primary(ui, &label))
                .inner
                .on_disabled_hover_text(tr("Finish or cancel the current export first."))
                .clicked()
            {
                match destination {
                    Destination::Print => self.tools.print = true,
                    Destination::File(FileOp::PlanPicture) => self.plan_picture(ui.ctx()),
                    Destination::File(op) => self.file(op),
                }
            }
            if render
                && ui
                    .add_enabled(ready, egui::Button::new(tr("Preview")))
                    .clicked()
            {
                self.render_preview();
            }
            let cancel = ui.button(tr("Cancel"));
            // “Undo” and “Cancel” share a translation in some locales.
            accessibility::choice(&cancel, "Cancel", tr("Export"));
            if cancel.clicked() {
                self.tools.export = false;
            }
            if let Destination::File(file) = destination {
                let filename = self.suggested_filename(file);
                let caption = if render {
                    format!(
                        "{} × {} px  ·  {}",
                        cfg.width,
                        cfg.height,
                        tr("Ray tracing")
                    )
                } else {
                    filename.clone()
                };
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(sub(caption)).truncate())
                        .on_hover_text(filename);
                });
            }
        });
    }

    pub(super) fn export_options(&mut self, ctx: &egui::Context) {
        if self.render_dialog(ctx) {
            return;
        }
        let mut open = true;
        let escape = !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(Key::Escape));
        let screen = ctx.content_rect().size();
        let width = (screen.x - 56.).clamp(310., 736.);
        let narrow = width < 685. || screen.y < 446.;
        let height = (screen.y - 168.).clamp(150., 365.);
        egui::Window::new(tr("Export"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(width);
                let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                let content = rect.shrink2(vec2(9., 7.));
                let mut right = content;
                if narrow {
                    let mut tabs = area(ui, "output types", content);
                    let page = &mut self.tools.outputs.page;
                    egui::ComboBox::from_id_salt("output type")
                        .width(tabs.available_width())
                        .selected_text(tr(page.description().1))
                        .show_ui(&mut tabs, |ui| {
                            for choice in Page::ALL {
                                ui.selectable_value(page, choice, tr(choice.description().1));
                            }
                        });
                    right.min.y += 39.;
                } else {
                    let split = content.left() + 214.;
                    let mut nav = area(
                        ui,
                        "export navigation",
                        Rect::from_min_max(content.min, pos2(split - 10., content.bottom())),
                    );
                    self.tools.outputs.navigation(&mut nav);
                    ui.painter().line_segment(
                        [pos2(split, content.top()), pos2(split, content.bottom())],
                        Stroke::new(1.0_f32, DIVIDER),
                    );
                    right.min.x = split + 18.;
                }
                // Keep widget identities separate when a category replaces a
                // text label with a button or input at the same row.
                let page = self.tools.outputs.page;
                let mut detail = area(ui, ("export settings", page), right);
                egui::ScrollArea::vertical()
                    .id_salt("options")
                    .auto_shrink([false, false])
                    .show(&mut detail, |ui| {
                        ui.set_width((ui.available_width() - 7.).max(1.));
                        self.export_settings(ui);
                        ui.add_space(5.);
                    });
                ui.separator();
                let (footer, _) = ui.allocate_exact_size(vec2(width, 41.), Sense::hover());
                self.export_footer(&mut area(
                    ui,
                    ("export actions", page),
                    footer.shrink2(vec2(9., 0.)),
                ));
            });
        self.tools.export &= open && !escape;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_previews_follow_visibility_without_dropping_inventory() {
        let mut house = Project::prototype();
        let sofa = house.add_item(0, "sofa", pt(1800., 1200.)).unwrap();
        house.add_item(0, "coffee", pt(2000., 2200.)).unwrap();
        let counts = |level: &Level, inventory| {
            let (walls, rooms, items) = preview_parts(level, inventory);
            (walls.len(), rooms.len(), items.len())
        };
        let visual = |home: &Project| counts(&home.for_display().levels[0], false);
        assert_eq!(visual(&house), (7, 2, 2));
        house.levels[0].set_hidden(&[sofa], true).unwrap();
        assert_eq!(visual(&house), (7, 2, 1));
        house.levels[0].layers[0].hidden = true;
        assert_eq!(visual(&house), (0, 0, 1));
        house.levels[0].layers[1].hidden = true;
        assert_eq!(visual(&house), (0, 0, 0));
        assert_eq!(counts(&house.levels[0], true), (7, 2, 2));
    }

    #[test]
    fn model_choices_have_distinct_file_types_and_names() {
        let mut editor = Editor::from_project(Project::blank(), None);
        editor.tools.outputs.page = Page::Model;
        for (model, bundle, located, expected, suffix) in [
            (Model::Glb, false, false, Output::Glb, ".glb"),
            (Model::Gltf, true, true, Output::Gltf, ".gltf"),
            (Model::Obj, false, false, Output::Obj, ".obj"),
            (Model::Obj, true, false, Output::ObjBundle, ".zip"),
            (Model::Collada, false, false, Output::Dae, ".dae"),
            (Model::Collada, true, false, Output::DaeBundle, ".dae.zip"),
            (Model::Studio, false, false, Output::Studio, ".3ds"),
            (Model::Studio, true, false, Output::StudioBundle, ".3ds.zip"),
            (Model::Kmz, false, false, Output::Kmz, ".kmz"),
            (Model::Kmz, true, true, Output::KmzLocated, ".kmz"),
        ] {
            let options = &mut editor.tools.outputs;
            options.model = model;
            options.bundle = bundle;
            options.located = located;
            let Destination::File(file) = options.destination(Media::Movie) else {
                panic!()
            };
            assert_eq!(file, FileOp::Output(expected));
            assert!(editor.suggested_filename(file).ends_with(suffix));
        }
    }

    #[test]
    fn reopening_export_never_silently_includes_coordinates_or_expands_the_tour() {
        let mut editor = Editor::from_project(Project::blank(), None);
        editor.tools.outputs.page = Page::Model;
        editor.tools.outputs.model = Model::Kmz;
        editor.tools.outputs.located = true;
        editor.tools.tour_all = true;
        editor.open_export();
        assert!(!editor.tools.tour_all);
        assert!(matches!(
            editor.tools.outputs.destination(Media::Still),
            Destination::File(FileOp::Output(Output::Kmz))
        ));
    }

    #[test]
    fn drawing_capture_and_print_preview_have_separate_paths() {
        let mut options = Options {
            page: Page::Drawings,
            ..Default::default()
        };
        assert!(matches!(
            options.destination(Media::Still),
            Destination::Print
        ));
        options.picture = true;
        assert!(matches!(
            options.destination(Media::Movie),
            Destination::File(FileOp::PlanPicture)
        ));
        options.page = Page::Render;
        assert!(matches!(
            options.destination(Media::Movie),
            Destination::File(FileOp::Capture(Media::Movie))
        ));
    }
}
