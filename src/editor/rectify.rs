use super::*;
use egui::{ColorImage, TextureHandle, TextureOptions};
use exchange::{PAGE_CORNERS, page_corners_valid};

pub(super) struct Correction {
    image: TextureHandle,
    corners: [Point; 4],
    selected: usize,
    drag: Option<Vec2>,
    size: Point,
    revision: u64,
    level: usize,
    error: String,
    job: Option<std::thread::JoinHandle<Result<Project>>>,
}

impl Correction {
    fn new(e: &Editor, ctx: &egui::Context) -> Result<Self> {
        let b = e
            .floor()
            .blueprint
            .as_ref()
            .ok_or("Load a blueprint before tracing")?;
        let source = e
            .project()
            .assets
            .get(b.uncorrected())
            .ok_or("Missing blueprint image")?;
        let pixels = exchange::blueprint_image(&source.bytes, e.tools.trace.ink)?;
        let (w, h) = (pixels.width() as usize, pixels.height() as usize);
        let image = ctx.load_texture(
            "Source drawing",
            ColorImage::from_rgba_unmultiplied([w, h], pixels.as_raw()),
            TextureOptions::LINEAR,
        );
        let (corners, aspect) = b
            .correction
            .as_ref()
            .map_or((PAGE_CORNERS, w as f64 / h as f64), |c| {
                (c.corners, c.aspect)
            });
        Ok(Self {
            image,
            corners,
            selected: 0,
            drag: None,
            size: pt(b.width, b.width / aspect),
            revision: e.history.revision(),
            level: e.level,
            error: String::new(),
            job: None,
        })
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let height = (ui.ctx().content_rect().height() - 322.).clamp(170., 416.);
        let (panel, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(panel, 5, PAPER);
        let pixels = self.image.size_vec2();
        let k = ((panel.size() - Vec2::splat(40.)) / pixels).min_elem();
        let rect = Rect::from_center_size(panel.center(), pixels * k);
        p.image(self.image.id(), rect, UV, WHITE);
        let display = |pt: Point| rect.min + vec2(pt.x as f32, pt.y as f32) * rect.size();
        if (response.drag_started() || response.clicked())
            && let Some(pos) = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| response.interact_pointer_pos())
        {
            self.drag = None;
            if let Some((index, center)) = self
                .corners
                .map(display)
                .into_iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| a.distance_sq(pos).total_cmp(&b.distance_sq(pos)))
                .filter(|(_, center)| center.distance(pos) <= 26.)
            {
                self.selected = index;
                if response.drag_started() {
                    self.drag = Some(center - pos);
                }
            }
        }
        if response.dragged()
            && let (Some(pos), Some(shift)) = (response.interact_pointer_pos(), self.drag)
        {
            let t = (pos + shift - rect.min) / rect.size();
            self.corners[self.selected] = pt(t.x as f64, t.y as f64).clamp(Point::ZERO, Point::ONE);
        }
        if !response.dragged() {
            self.drag = None;
        }
        let ink = if page_corners_valid(self.corners) {
            BLUE
        } else {
            RED
        };
        let centers = self.corners.map(display);
        for i in 0..4 {
            let points = [centers[i], centers[(i + 1) % 4]];
            p.line_segment(points, Stroke::new(4f32, WHITE));
            p.line_segment(points, Stroke::new(2f32, ink));
        }
        for (i, c) in centers.iter().enumerate() {
            p.circle_filled(*c, 11., WHITE);
            p.circle_stroke(*c, 11., Stroke::new(2f32, ink));
            let color = if i == self.selected {
                p.circle_filled(*c, 10., ink);
                WHITE
            } else {
                ink
            };
            p.text(
                *c,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                bold(14.),
                color,
            );
        }
        if self.drag.is_some() {
            // The handle covers the exact junction. Show a magnified view
            // opposite the pointer and keep the cross hair visible at edges.
            let center = centers[self.selected];
            let side = if center.x > panel.center().x {
                panel.left() + 70.
            } else {
                panel.right() - 70.
            };
            let lens = Rect::from_center_size(pos2(side, panel.center().y), Vec2::splat(114.));
            p.rect_filled(lens.expand(3.), 3, NAVY);
            p.rect_filled(lens, 0, DIVIDER);
            let lens_painter = p.with_clip_rect(lens.intersect(p.clip_rect()));
            let target =
                Rect::from_min_size(lens.center() + (rect.min - center) * 5., rect.size() * 5.);
            lens_painter.image(self.image.id(), target, UV, WHITE);
            for axis in [Vec2::X, Vec2::Y] {
                for sign in [-1., 1.] {
                    p.line_segment(
                        [
                            lens.center() + axis * sign * 3.,
                            lens.center() + axis * sign * 24.,
                        ],
                        Stroke::new(1.75f32, BLUE),
                    );
                }
            }
        }
    }

    fn fields(&mut self, ui: &mut Ui, imperial: bool) {
        ui.label(tr("Drag the corners clockwise from the top left. Enter the width and height of that rectangle."));
        self.canvas(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Corner"));
            for i in 0..4 {
                ui.selectable_value(&mut self.selected, i, (i + 1).to_string());
            }
            ui.add_space(6.);
            for (i, label) in ["X", "Y"].into_iter().enumerate() {
                ui.label(label);
                let mut n = self.corners[self.selected][i] * 100.;
                if ui
                    .add(
                        egui::DragValue::new(&mut n)
                            .speed(0.05)
                            .range(0.0..=100.0)
                            .fixed_decimals(2)
                            .suffix("%"),
                    )
                    .changed()
                {
                    self.corners[self.selected][i] = n / 100.;
                }
            }
            if ui.button(tr("Rotate right")).clicked() {
                self.corners.rotate_right(1);
                self.size = pt(self.size.y, self.size.x);
            }
            if ui.button(tr("Full page")).clicked() {
                self.corners = PAGE_CORNERS;
            }
        });
        if ui.available_width() >= 484. {
            ui.columns(2, |columns| {
                panels::value(
                    &mut columns[0],
                    "Width",
                    &mut self.size.x,
                    10.0..=1e6,
                    imperial,
                );
                panels::value(
                    &mut columns[1],
                    "Height",
                    &mut self.size.y,
                    10.0..=1e6,
                    imperial,
                );
            });
        } else {
            panels::value(ui, "Width", &mut self.size.x, 10.0..=1e6, imperial);
            panels::value(ui, "Height", &mut self.size.y, 10.0..=1e6, imperial);
        }
    }
    fn start(&mut self, mut project: Project) -> Result<()> {
        self.error.clear();
        let (level, corners, size) = (self.level, self.corners, self.size);
        self.job = Some(
            std::thread::Builder::new()
                .name("correct-page".into())
                .spawn(move || {
                    exchange::rectify_blueprint(&mut project, level, corners, size)?;
                    Ok(project)
                })
                .map_err(storage::err)?,
        );
        Ok(())
    }
}

impl Editor {
    pub(super) fn paper_controls(&mut self, ui: &mut Ui) {
        let Some(bp) = self.floor().blueprint.as_ref() else {
            return;
        };
        let pdf = bp.pdf;
        let corrected = bp.correction.is_some();
        let older_pdf = pdf.is_none()
            && bp
                .original
                .as_ref()
                .and_then(|k| self.project().assets.get(k))
                .is_some_and(|a| a.media == "application/pdf");
        let level = self.level;
        let mut load = None;
        if let Some(sheet) = pdf.filter(|s| s.pages > 1) {
            let revision = self.history.revision();
            let floor = self.floor().id;
            let mut selected = self
                .tools
                .selected_page
                .filter(|(id, r, _)| *id == floor && *r == revision)
                .map_or(sheet.page, |(_, _, n)| n);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                ui.spacing_mut().button_padding.x = 6.;
                ui.label("PDF");
                let field = ui.add(
                    egui::DragValue::new(&mut selected)
                        .speed(1.)
                        .range(1..=sheet.pages),
                );
                accessibility::field(&field, "PDF page", false);
                ui.label(sub(format!("/ {}", sheet.pages)));
                if ui
                    .add_enabled(selected != sheet.page, egui::Button::new(tr("Load page")))
                    .clicked()
                {
                    load = Some(selected);
                }
            });
            if selected != sheet.page && load.is_none() {
                ui.label(sub(format!(
                    "{} {} / {}",
                    tr("PDF page"),
                    sheet.page,
                    sheet.pages
                )));
            }
            self.tools.selected_page = Some((floor, revision, selected));
        } else if older_pdf && ui.button(tr("Read PDF pages")).clicked() {
            load = Some(1);
        }
        if let Some(page) = load
            && self
                .change("Change PDF page", |p| exchange::switch_page(p, level, page))
                .is_some()
        {
            self.plan = PlanState::default();
            self.tools.selected_page = None;
        }
        if ui.button(tr("Correct perspective…")).clicked() {
            match Correction::new(self, ui.ctx()) {
                Ok(form) => self.correction = Some(form),
                Err(message) => self.fail(message),
            }
        }
        if corrected
            && ui.button(tr("Restore original page")).clicked()
            && self
                .change("Restore original page", |p| {
                    exchange::restore_blueprint(p, level)
                })
                .is_some()
        {
            self.plan = PlanState::default();
        }
    }

    pub(super) fn correction_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.correction.take() else {
            return;
        };
        if self.history.revision() != f.revision || self.level != f.level {
            self.fail("Plan or settings changed. Preview the scan again.");
            return;
        }
        if let Some(job) = f.job.take() {
            if job.is_finished() {
                match job
                    .join()
                    .map_err(|_| "The scan stopped.".to_owned())
                    .and_then(|r| r)
                    .and_then(|p| self.history.commit("Correct perspective", p))
                {
                    Ok(()) => {
                        self.plan = PlanState::default();
                        self.refresh();
                        return;
                    }
                    Err(message) => f.error = message,
                }
            } else {
                f.job = Some(job);
                ctx.request_repaint_after(Duration::from_millis(32));
            }
        }
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let width = (ctx.content_rect().width() - 60.).clamp(260., 688.);
        dialog(ctx, "Correct perspective", 710.)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .collapsible(false)
            .resizable(false)
            .default_width(width)
            .show(ctx, |ui| {
                ui.set_width(width);
                let active = f.job.is_none();
                ui.add_enabled_ui(active, |ui| f.fields(ui, self.project().imperial));
                let valid = page_corners_valid(f.corners);
                if !valid {
                    ui.colored_label(
                        RED,
                        tr("Place four separate corners clockwise, starting at top left."),
                    );
                } else if !f.error.is_empty() {
                    ui.colored_label(RED, tr(&f.error));
                } else {
                    ui.label(sub(
                        "Existing walls stay in place. You can restore the original page later.",
                    ));
                }
                ui.horizontal_wrapped(|ui| {
                    close |= ui.button(tr("Cancel")).clicked();
                    if active {
                        ui.add_enabled_ui(valid, |ui| {
                            if primary(ui, "Apply corrections").clicked() {
                                if let Err(message) = f.start(self.history.project().clone()) {
                                    f.error = message;
                                }
                                ctx.request_repaint();
                            }
                        });
                    } else {
                        ui.spinner();
                        ui.label(tr("Correcting page…"));
                    }
                });
            });
        if !close {
            self.correction = Some(f);
        }
    }
}
