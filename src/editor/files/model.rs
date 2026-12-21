//! Review the original shape and measured extents without touching the
//! catalogue. Importing atlases or a multi-part KMZ can take several seconds.
use super::*;
use exchange::{ModelImport, ModelSize, ModelUp};
use std::thread::JoinHandle;

pub(super) enum Import {
    Reading(JoinHandle<Result<Box<Review>>>),
    Ready(Box<Review>),
}

pub(super) struct Review {
    model: ModelImport,
    preview: render::ModelPreview,
    image: Option<egui::TextureHandle>,
    unit: f64,
    manual: bool,
    size: [f64; 3],
    up: ModelUp,
    rotation: Vec2,
}
impl Review {
    fn open(path: PathBuf, credit: String, license: String) -> Result<Box<Self>> {
        let mut model = ModelImport::read(&path)?;
        model.credits(&credit, &license);
        let preview = render::ModelPreview::new(&model);
        let size = model
            .dimensions(ModelSize::MillimetresPerUnit(1000.), ModelUp::Y)
            .unwrap_or([1200., 600., 950.]);
        Ok(Box::new(Self {
            model,
            preview,
            image: None,
            unit: 1000.,
            manual: false,
            size,
            up: ModelUp::Y,
            rotation: vec2(0.55, 0.44),
        }))
    }
    fn scale(&self) -> ModelSize {
        if self.manual {
            ModelSize::Exact(self.size)
        } else {
            ModelSize::MillimetresPerUnit(self.unit)
        }
    }
    fn view(&mut self, ui: &mut Ui) {
        let size = vec2(448., 244.);
        let (panel, r) = ui.allocate_exact_size(size, Sense::drag());
        ui.painter().rect_filled(panel, 5, PAPER);
        if r.dragged() {
            let change = r.drag_delta();
            self.rotation.x -= change.x * 0.016;
            self.rotation.y = (self.rotation.y + change.y * 0.014).clamp(-1.5, 1.5);
            self.image = None;
        }
        let image = self.image.get_or_insert_with(|| {
            let picture = self.preview.picture(
                &self.model,
                self.size,
                self.up,
                self.rotation.x,
                self.rotation.y,
            );
            ui.ctx().load_texture(
                "Model review",
                egui::ColorImage::from_rgba_unmultiplied([448, 244], picture.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });
        ui.painter().image(image.id(), panel, UV, WHITE);
        r.on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(tr("Drag to inspect the shape from every side."));
    }
    fn show(&mut self, ui: &mut Ui) -> bool {
        ui.set_width(448.);
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(title(self.model.name())).truncate());
            ui.label(sub(locale::with_value(
                "{value} triangles",
                self.model.triangles(),
            )));
        });
        self.view(ui);
        let old = (self.size, self.up);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Up axis"));
            for (name, up) in [("Y", ModelUp::Y), ("Z", ModelUp::Z), ("X", ModelUp::X)] {
                ui.selectable_value(&mut self.up, up, name);
            }
            ui.separator();
            ui.label(tr("Units"));
            for (name, unit) in [
                ("m", 1000.),
                ("cm", 10.),
                ("mm", 1.),
                ("in", 25.4),
                ("ft", 304.8),
            ] {
                if ui
                    .selectable_label(!self.manual && self.unit == unit, name)
                    .clicked()
                {
                    self.unit = unit;
                    self.manual = false;
                }
            }
        });
        ui.checkbox(&mut self.manual, tr("Enter dimensions instead"));
        let error = match self.model.dimensions(self.scale(), self.up) {
            Ok(size) => {
                self.size = size;
                None
            }
            Err(e) => Some(e),
        };
        if let Some(msg) = &error {
            ui.colored_label(RED, locale::notice(msg));
        } else {
            ui.horizontal_wrapped(|ui| {
                for (field, mm) in ["Width", "Depth", "Height"].into_iter().zip(&mut self.size) {
                    ui.label(tr(field));
                    if self.manual {
                        ui.add(
                            egui::DragValue::new(mm)
                                .speed(5.)
                                .range(0.1..=100_000.)
                                .max_decimals(2)
                                .suffix(" mm"),
                        );
                    } else {
                        ui.strong(format!("{mm} mm"));
                    }
                }
            });
        }
        if old != (self.size, self.up) {
            self.image = None;
            ui.ctx().request_repaint();
        }
        error.is_none()
    }
}
impl Editor {
    pub(super) fn read_model(&mut self, path: PathBuf) -> Result<()> {
        let credit = self.files.credit.clone();
        let license = self.files.license.clone();
        let job = std::thread::Builder::new()
            .name("read-model".into())
            .spawn(move || Review::open(path, credit, license))
            .map_err(storage::err)?;
        self.files.model = Some(Import::Reading(job));
        Ok(())
    }
    pub(super) fn review_model(&mut self, ctx: &egui::Context) {
        let Some(mut work) = self.files.model.take() else {
            return;
        };
        if let Import::Reading(job) = &work
            && job.is_finished()
        {
            let Import::Reading(job) = work else {
                unreachable!()
            };
            match job
                .join()
                .unwrap_or_else(|_| Err("The model could not be loaded.".into()))
            {
                Ok(review) => work = Import::Ready(review),
                Err(message) => {
                    self.files.op = Some(FileOp::Model);
                    self.files.error = message;
                    self.files.refocus = true;
                    return;
                }
            }
        }
        let mut cancel = false;
        let mut place = false;
        let mut back = false;
        dialog(ctx, "Review model", 500.)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let valid = match &mut work {
                    Import::Reading(_) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(tr("Reading geometry and textures…"));
                        });
                        ctx.request_repaint_after(Duration::from_millis(32));
                        false
                    }
                    Import::Ready(review) => review.show(ui),
                };
                ui.separator();
                ui.horizontal(|ui| {
                    cancel = ui.button(tr("Cancel")).clicked()
                        || ctx.input(|i| i.key_pressed(Key::Escape));
                    if matches!(work, Import::Ready(_)) {
                        back = ui.button(tr("Back")).clicked();
                        ui.add_enabled_ui(valid, |ui| {
                            place = primary(ui, "Add to library and place").clicked()
                        });
                    }
                });
            });
        if cancel {
            return;
        }
        if back {
            self.files.op = Some(FileOp::Model);
            self.files.refocus = true;
            return;
        }
        if place && let Import::Ready(review) = work {
            let mut project = self.project().clone();
            let scale = review.scale();
            match review
                .model
                .insert(&mut project, scale, review.up)
                .and_then(|kind| {
                    self.history
                        .commit("Add to custom catalogue", project)
                        .map(|_| kind)
                }) {
                Ok(key) => {
                    self.side = Side::Catalog;
                    self.category = "Custom".into();
                    self.search.clear();
                    self.sidebar = true;
                    self.refresh();
                    self.set_tool(Tool::Place(key.into()));
                }
                Err(message) => self.fail(message),
            }
        } else {
            self.files.model = Some(work);
        }
    }
}
