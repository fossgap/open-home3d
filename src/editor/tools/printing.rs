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
        let escape = !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(Key::Escape));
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
                ui.horizontal_wrapped(|ui| {
                    let ready = matches!(sheet, Some(Ok(_))) && self.job.is_none();
                    ui.add_enabled_ui(ready, |ui| {
                        if primary(ui, "Save PDF").clicked() {
                            self.file(FileOp::Output(Output::Pdf))
                        }
                        if count == 1 && ui.button("SVG").clicked() {
                            self.file(FileOp::Output(Output::Svg))
                        }
                        if count == 1 && ui.button("PNG").clicked() {
                            self.file(FileOp::Output(Output::Png))
                        }
                    });
                    if self.tools.export && ui.button(tr("Back to export")).clicked() {
                        self.tools.print = false;
                    }
                    ui.label(sub(if self.job.is_some() {
                        "Finish or cancel the current export first."
                    } else {
                        "Print the PDF at actual size (100%)."
                    }));
                });
            });
        self.tools.print &= open && !escape;
        self.tools.export &= open;
    }
}
