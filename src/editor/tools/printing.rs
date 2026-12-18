use super::*;
use exchange::{Drawing, Paper, SheetView};

pub(super) struct Preview {
    paper: Paper,
    level: usize,
    revision: u64,
    image: Result<egui::TextureHandle>,
}
impl Editor {
    fn export_file(&mut self, output: Output) {
        self.tools.print = false;
        self.tools.export = false;
        self.file(FileOp::Output(output))
    }
    pub(super) fn export_options(&mut self, ctx: &egui::Context) {
        let mut open = true;
        dialog(ctx, "Export", 690.)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(390.);
                ui.label(title("Interactive walkthrough"));
                ui.label(sub("One offline HTML file with saved viewpoints."));
                if self.project().levels.len() > 1 {
                    ui.checkbox(&mut self.tools.tour_all, tr("Include all levels"));
                }
                let scope = if self.tools.tour_all {
                    tr("All floors with visible geometry").to_owned()
                } else {
                    format!("{} · {}", tr("Current floor"), self.floor().name)
                };
                ui.add(egui::Label::new(sub(scope)).truncate());
                if primary(ui, "Save walkthrough").clicked() {
                    self.export_file(Output::Html)
                }
                ui.separator();
                ui.label(title("Render a view"));
                if ui
                    .button(tr("Still image  /  Panorama  /  Video"))
                    .clicked()
                {
                    self.tools.export = false;
                    self.tools.capture = true
                }
                ui.separator();
                ui.label(title("Scale drawing"));
                ui.label(sub("Plan, elevation or section on a measured sheet."));
                if ui
                    .button(tr("Print preview    PDF  /  SVG  /  PNG"))
                    .clicked()
                {
                    self.tools.export = false;
                    self.tools.print = true
                }
                ui.separator();
                ui.label(title("3D model"));
                if self.project().levels.len() > 1 {
                    ui.checkbox(&mut self.tools.export_all, tr("Include all levels"));
                }
                ui.horizontal(|ui| {
                    for (name, output) in [
                        ("GLB", Output::Glb),
                        ("glTF", Output::Gltf),
                        ("OBJ", Output::Obj),
                        ("OBJ + MTL · ZIP", Output::ObjBundle),
                    ] {
                        if ui.button(name).clicked() {
                            self.export_file(output)
                        }
                    }
                });
                ui.separator();
                ui.label(title("Project details"));
                if !self.project().assets.is_empty()
                    && ui
                        .button(tr("Review embedded files and credits…"))
                        .clicked()
                {
                    self.tools.export = false;
                    self.edit_assets(None)
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Shopping list   CSV")).clicked() {
                        self.export_file(Output::List)
                    }
                    if ui.button(tr("Project data   JSON")).clicked() {
                        self.export_file(Output::Json)
                    }
                });
                if !self.project().assets.is_empty() {
                    ui.label(sub(
                        "Check the sharing rights of imported assets. JSON excludes binary data.",
                    ));
                }
            });
        self.tools.export &= open && !ctx.input(|i| i.key_pressed(Key::Escape));
    }
    fn sheet(&mut self, ctx: &egui::Context) -> Result<egui::TextureHandle> {
        let paper = self.tools.paper;
        let level = self.level;
        let revision = self.history.revision();
        if let Some(s) = &self.tools.sheet
            && s.paper == paper
            && s.level == level
            && s.revision == revision
        {
            return s.image.clone();
        }
        let image = Drawing::new(self.project(), level, paper)
            .and_then(|d| d.raster(1250))
            .map(|buffer| {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [buffer.width() as usize, buffer.height() as usize],
                    buffer.as_raw(),
                );
                ctx.load_texture("Paper", img, egui::TextureOptions::LINEAR)
            });
        self.tools.sheet = Some(Preview {
            paper,
            level,
            revision,
            image: image.clone(),
        });
        image
    }
    pub(super) fn print_preview(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let width = (ctx.content_rect().width() - 110.).clamp(532., 830.);
        let height = (ctx.content_rect().height() - 252.).clamp(180., 570.);
        egui::Window::new(tr("Print preview"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(width);
                let paper = &mut self.tools.paper;
                ui.horizontal(|ui| {
                    for (view, name) in [
                        (SheetView::Plan, "Plan"),
                        (SheetView::South, "South elevation"),
                        (SheetView::Section, "Section"),
                    ] {
                        ui.selectable_value(&mut paper.view, view, tr(name));
                    }
                    if paper.view == SheetView::Section {
                        ui.add(
                            egui::Slider::new(&mut paper.section, 0.0..=1.)
                                .text(tr("Cut position")),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    let names = [
                        ("A4", [210., 297.]),
                        ("A3", [297., 420.]),
                        ("Letter", [215.9, 279.4]),
                    ];
                    let name = names
                        .iter()
                        .find(|n| n.1 == paper.size)
                        .map(|p| p.0)
                        .unwrap_or("Paper");
                    egui::ComboBox::from_id_salt("paper")
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for (name, size) in names {
                                ui.selectable_value(&mut paper.size, size, name);
                            }
                        });
                    ui.selectable_value(&mut paper.landscape, true, tr("Landscape"));
                    ui.selectable_value(&mut paper.landscape, false, "Portrait");
                    ui.separator();
                    ui.label(tr("Scale"));
                    egui::ComboBox::from_id_salt("scale")
                        .selected_text(format!("1:{}", paper.scale))
                        .show_ui(ui, |ui| {
                            for k in [10, 20, 25, 50, 75, 100, 150, 200, 250, 500, 1000] {
                                ui.selectable_value(&mut paper.scale, k as f64, format!("1:{k}"));
                            }
                        });
                });
                let sheet = self.sheet(ctx);
                let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                ui.painter().rect_filled(r, 5, DIVIDER);
                match &sheet {
                    Ok(img) => {
                        let extent = img.size_vec2();
                        let factor = (r.shrink(12.).size() / extent).min_elem();
                        ui.painter().image(
                            img.id(),
                            Rect::from_center_size(r.center(), extent * factor),
                            UV,
                            WHITE,
                        );
                    }
                    Err(message) => {
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            message,
                            bold(14.),
                            INK,
                        );
                    }
                }
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(sheet.is_ok(), |ui| {
                        if primary(ui, "Save PDF").clicked() {
                            self.export_file(Output::Pdf)
                        }
                        if ui.button("SVG").clicked() {
                            self.export_file(Output::Svg)
                        }
                        if ui.button("PNG").clicked() {
                            self.export_file(Output::Png)
                        }
                    });
                    ui.label(sub("Print the PDF at actual size (100%)."));
                });
            });
        self.tools.print &= open && !ctx.input(|i| i.key_pressed(Key::Escape));
    }
}
