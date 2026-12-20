use super::*;
use exchange::{Drawing, Paper, SheetView};

#[derive(Copy, Clone, PartialEq)]
struct PreviewKey {
    paper: Paper,
    level: usize,
    revision: u64,
    all: bool,
    number: usize,
}
pub(super) struct Preview {
    key: PreviewKey,
    image: Option<Result<egui::TextureHandle>>,
    worker: Option<std::thread::JoinHandle<Result<egui::ColorImage>>>,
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
                    ui.menu_button(tr("More…"),|ui| {
                        ui.label(sub("Model and textures"));
                        for (name,kind) in [("COLLADA   DAE + PNG · ZIP",Output::DaeBundle),("3D Studio   3DS + PNG · ZIP",Output::StudioBundle)] {
                            if ui.button(name).clicked(){ui.close(); self.export_file(kind)}
                        }
                        ui.separator();
                        ui.label(sub("Material colours only"));
                        for (name,kind) in [("COLLADA   DAE",Output::Dae),("3D Studio   3DS",Output::Studio)]{
                            if ui.button(name).clicked(){ui.close(); self.export_file(kind)}
                        }
                        ui.separator();
                        ui.label(sub("Map model with textures"));
                        if ui.button(tr("KMZ at 0°, 0°")).clicked(){ui.close();self.export_file(Output::Kmz)}
                        let sun=&self.project().sun;
                        let coordinates=format!("{:.5}°, {:.5}°",sun.latitude,sun.longitude);
                        if ui.button(locale::with_value("KMZ at {value}",coordinates))
                            .on_hover_text(tr("Share the exact coordinates and north direction from Sun settings.")).clicked(){
                            ui.close();
                            self.export_file(Output::KmzLocated)
                        }
                    }).response.on_hover_text("COLLADA · 3DS · KMZ");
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
    /// One worker per open project. Moving a cut does not enqueue every
    /// intermediate position or replace a newer preview with stale pixels.
    fn sheet(&mut self, ctx: &egui::Context) -> Option<Result<egui::TextureHandle>> {
        let key = PreviewKey {
            paper: self.tools.paper,
            level: self.level,
            revision: self.history.revision(),
            all: self.tools.print_all,
            number: self.tools.sheet_number,
        };
        if let Some(preview) = &mut self.tools.sheet {
            if preview.worker.as_ref().is_some_and(|t| !t.is_finished()) {
                ctx.request_repaint_after(std::time::Duration::from_millis(32));
                return None;
            }
            if preview.key == key {
                if let Some(job) = preview.worker.take() {
                    preview.image = Some(
                        job.join()
                            .unwrap_or_else(|_| Err("The drawing could not be generated.".into()))
                            .map(|image| {
                                ctx.load_texture("Paper", image, egui::TextureOptions::LINEAR)
                            }),
                    );
                }
                return preview.image.clone();
            }
        }
        let p = self.project().clone();
        let worker = std::thread::Builder::new()
            .name("print-preview".into())
            .spawn(move || {
                let d = Drawing::page(&p, key.level, key.paper, key.all, key.number)?;
                let buffer = d.raster(1420)?;
                Ok(egui::ColorImage::from_rgba_unmultiplied(
                    [buffer.width() as usize, buffer.height() as usize],
                    buffer.as_raw(),
                ))
            });
        self.tools.sheet = Some(match worker {
            Ok(worker) => Preview {
                key,
                worker: Some(worker),
                image: None,
            },
            Err(e) => Preview {
                key,
                worker: None,
                image: Some(Err(e.to_string())),
            },
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(20));
        None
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
                let project = self.history.project();
                let (before, old_all) = (paper.view, self.tools.print_all);
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("drawing-view")
                        .selected_text(tr(paper.view.label()))
                        .width(190.)
                        .height(310.)
                        .show_ui(ui, |ui| {
                            for view in [
                                SheetView::Plan,
                                SheetView::South,
                                SheetView::East,
                                SheetView::North,
                                SheetView::West,
                                SheetView::Section,
                                SheetView::Set,
                            ] {
                                ui.selectable_value(&mut paper.view, view, tr(view.label()));
                            }
                        });
                    if before != paper.view && paper.view == SheetView::Set {
                        self.tools.print_all = true
                    }
                    if project.levels.len() > 1 {
                        ui.checkbox(&mut self.tools.print_all, tr("Include all levels"));
                    }
                    if paper.view == SheetView::Set {
                        ui.label(sub("Plans, four elevations and two sections"));
                    }
                });
                let all = self.tools.print_all;
                let count = paper.pages(project, all);
                if before != paper.view || old_all != all {
                    self.tools.sheet_number = 0
                }
                let number = &mut self.tools.sheet_number;
                *number = (*number).min(count - 1);
                ui.horizontal_wrapped(|ui| {
                    let names = [
                        ("A4", [210., 297.]),
                        ("A3", [297., 420.]),
                        ("A2", [420., 594.]),
                        ("A1", [594., 841.]),
                        ("A0", [841., 1189.]),
                        ("Letter", [215.9, 279.4]),
                        ("Legal", [215.9, 355.6]),
                        ("Tabloid", [279.4, 431.8]),
                    ];
                    let name = names
                        .iter()
                        .find(|n| n.1 == paper.size)
                        .map(|p| p.0)
                        .unwrap_or("Paper");
                    egui::ComboBox::from_id_salt("paper")
                        .width(97.)
                        .height(322.)
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for (name, size) in names {
                                ui.selectable_value(&mut paper.size, size, name);
                            }
                        });
                    ui.selectable_value(&mut paper.landscape, true, tr("Landscape"));
                    ui.selectable_value(&mut paper.landscape, false, tr("Portrait"));
                    ui.separator();
                    ui.label(tr("Scale"));
                    egui::ComboBox::from_id_salt("scale")
                        .width(96.)
                        .height(405.)
                        .selected_text(format!("1:{}", paper.scale))
                        .show_ui(ui, |ui| {
                            for k in Paper::SCALES {
                                ui.selectable_value(&mut paper.scale, k as f64, format!("1:{k}"));
                            }
                        });
                    let fit = ui
                        .button(tr("Fit sheets"))
                        .on_hover_text(tr("Use one scale that fits every page"))
                        .clicked();
                    if (fit || before != paper.view && paper.view == SheetView::Set)
                        && let Ok(scale) = paper.fit_scale(project, self.level, all)
                    {
                        paper.scale = scale;
                    }
                });
                if matches!(paper.view, SheetView::Section | SheetView::Set) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Cut angle"));
                        ui.add(
                            egui::DragValue::new(&mut paper.angle)
                                .range(-360.0..=360.)
                                .speed(0.5)
                                .suffix("°"),
                        );
                        ui.separator();
                        ui.label("A–A");
                        ui.add(egui::Slider::new(&mut paper.section, 0.0..=1.).fixed_decimals(3))
                            .on_hover_text(tr("Cut position"));
                        if paper.view == SheetView::Set {
                            ui.label("B–B");
                            ui.add(
                                egui::Slider::new(&mut paper.section_b, 0.0..=1.).fixed_decimals(3),
                            )
                            .on_hover_text(tr("Perpendicular cut"));
                        }
                    });
                }
                if count > 1 {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(*number > 0, egui::Button::new(tr("Previous page")))
                            .clicked()
                        {
                            *number -= 1
                        }
                        ui.label(format!("{} / {}", *number + 1, count));
                        if ui
                            .add_enabled(*number + 1 < count, egui::Button::new(tr("Next page")))
                            .clicked()
                        {
                            *number += 1
                        }
                        if let Ok(name) = paper.page_title(project, self.level, all, *number) {
                            ui.add(egui::Label::new(sub(&name)).truncate());
                        }
                    });
                }
                let height = height
                    - (if count > 1 { 34. } else { 0. })
                    - (if matches!(paper.view, SheetView::Section | SheetView::Set) {
                        34.
                    } else {
                        0.
                    });
                let sheet = self.sheet(ctx);
                let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                ui.painter().rect_filled(r, 5, DIVIDER);
                match &sheet {
                    Some(Ok(img)) => {
                        let extent = img.size_vec2();
                        let factor = (r.shrink(12.).size() / extent).min_elem();
                        ui.painter().image(
                            img.id(),
                            Rect::from_center_size(r.center(), extent * factor),
                            UV,
                            WHITE,
                        );
                    }
                    None => {
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            tr("Preparing sheet…"),
                            bold(14.),
                            INK,
                        );
                    }
                    Some(Err(message)) => {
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
                    ui.add_enabled_ui(matches!(sheet, Some(Ok(_))), |ui| {
                        if primary(ui, "Save PDF").clicked() {
                            self.export_file(Output::Pdf)
                        }
                        if count == 1 && ui.button("SVG").clicked() {
                            self.export_file(Output::Svg)
                        }
                        if count == 1 && ui.button("PNG").clicked() {
                            self.export_file(Output::Png)
                        }
                    });
                    ui.label(sub("Print the PDF at actual size (100%)."));
                });
            });
        self.tools.print &= open && !ctx.input(|i| i.key_pressed(Key::Escape));
    }
}
