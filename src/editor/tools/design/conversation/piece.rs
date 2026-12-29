//! Inspect small custom items at a useful scale without moving the room
//! camera. The private snapshot and the catalogue share the same triangles.
use super::*;
use home_model::{furniture::Design, render::PhotoPreview};

struct Loaded {
    model: PhotoPreview,
    design: Design,
    samples: Vec<Option<egui::TextureHandle>>,
}
pub(super) struct Piece {
    item: Item,
    selection: Option<Id>,
    imperial: bool,
    pending: Option<Task<Loaded>>,
    loaded: Option<Loaded>,
    rotation: Vec2,
    image: Option<egui::TextureHandle>,
}
const VIEW: Vec2 = vec2(-0.49, 0.28);

fn changed<'a>(project: &'a Project, editor: &Editor) -> Vec<&'a Item> {
    let base = &editor.history.project().levels[editor.level];
    let originals = base
        .items
        .iter()
        .filter(|i| Design::is_assembly(i))
        .map(|i| (i.id, i))
        .collect::<std::collections::BTreeMap<_, _>>();
    project.levels[editor.level]
        .items
        .iter()
        .filter(|i| {
            Design::is_assembly(i)
                && originals
                    .get(&i.id)
                    .is_none_or(|old| old.model != i.model || old.preset != i.preset)
        })
        .collect()
}

/// Keep one close-up loaded. With several pieces in a proposal the user
/// can inspect every material sample before approving the batch.
pub(super) fn choose<'a>(
    slot: &'a mut Option<Piece>,
    editor: &Editor,
    ui: &mut Ui,
) -> Option<&'a mut Piece> {
    let Some(project) = &editor.draft else {
        *slot = None;
        return None;
    };
    let candidates = changed(project, editor);
    let Some(last) = candidates.last() else {
        *slot = None;
        return None;
    };
    let mut selection = slot
        .as_ref()
        .and_then(|p| p.selection)
        .filter(|id| candidates.iter().any(|c| c.id == *id));
    let selected = |id: Option<Id>| {
        candidates
            .iter()
            .copied()
            .find(|c| Some(c.id) == id)
            .unwrap_or(last)
    };
    if candidates.len() > 1 {
        let label = |i: &Item| format!("#{}  ·  {}", i.id, i.name);
        let current = selected(selection);
        egui::ComboBox::from_id_salt("assembly-review")
            .selected_text(label(current))
            .width(ui.available_width())
            .truncate()
            .show_ui(ui, |ui| {
                ui.set_max_width(320.);
                for i in &candidates {
                    if ui.selectable_label(i.id == current.id, label(i)).clicked() {
                        selection = Some(i.id);
                    }
                }
            });
    }
    let item = selected(selection);
    if slot.as_ref().is_none_or(|v| v.item != *item) {
        let rotation = slot
            .as_ref()
            .filter(|v| v.item.id == item.id)
            .map_or(VIEW, |v| v.rotation);
        let source = project.clone();
        let target = item.clone();
        let pending = Task::spawn(move |_| {
            let design = Design::read(&source, &target)?;
            Ok(Loaded {
                model: PhotoPreview::new(&source, &target)?,
                samples: vec![None; design.materials.len()],
                design,
            })
        })
        .ok();
        *slot = Some(Piece {
            item: item.clone(),
            selection,
            imperial: project.imperial,
            pending,
            loaded: None,
            rotation,
            image: None,
        });
    }
    let piece = slot.as_mut()?;
    piece.selection = selection;
    Some(piece)
}
pub(super) fn texture(ui: &Ui, image: image::RgbaImage) -> egui::TextureHandle {
    ui.ctx().load_texture(
        "Assembled furniture",
        egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        ),
        egui::TextureOptions::LINEAR,
    )
}

impl Piece {
    pub(super) fn show(&mut self, ui: &mut Ui, details: bool) {
        if let Some(result) = self.pending.as_mut().and_then(|p| p.poll(ui.ctx())) {
            self.loaded = result.ok();
            self.pending = None;
        }
        let Some(loaded) = &mut self.loaded else {
            if self.pending.is_some() {
                ui.spinner();
            } else {
                ui.label(sub("The model could not be loaded."));
            }
            return;
        };
        let w = ui.available_width();
        let h = (w * 292. / 440.).min(if details { 285. } else { 175. });
        ui.add_space(5.);
        let (r, response) = ui.allocate_exact_size(vec2(w, h), Sense::drag());
        if response.dragged() {
            let delta = response.drag_delta();
            self.rotation.x -= delta.x * 0.016;
            self.rotation.y = (self.rotation.y + delta.y * 0.014).clamp(-1.5, 1.5);
            self.image = None;
        }
        let image = self.image.get_or_insert_with(|| {
            texture(ui, loaded.model.picture(self.rotation.x, self.rotation.y))
        });
        let canvas = Rect::from_center_size(r.center(), vec2(h * 440. / 292., h));
        ui.painter().rect_filled(r, 5, PAPER);
        ui.painter().image(image.id(), canvas, UV, WHITE);
        response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(tr("Drag to inspect the shape from every side."));
        let [w, d, h] = [self.item.width, self.item.depth, self.item.height];
        let dims = if self.imperial {
            format!("{:.1} × {:.1} × {:.1} in", w / 25.4, d / 25.4, h / 25.4)
        } else {
            format!("{w:.0} × {d:.0} × {h:.0} mm")
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&self.item.name).font(bold(14.)).color(INK));
            ui.label(sub(dims))
                .on_hover_text(tr("Width × depth × height"));
        });
        if !details {
            ui.label(sub(
                if loaded.design.materials.iter().any(|m| m.swatch.is_some()) {
                    "Photo textures included. Review them in Details."
                } else {
                    "Drag the preview to rotate."
                },
            ));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (name, angle) in [
                ("Front", Vec2::ZERO),
                ("Side", vec2(std::f32::consts::FRAC_PI_2, 0.)),
                ("Reset", VIEW),
            ] {
                if ui.button(tr(name)).clicked() {
                    self.rotation = angle;
                    self.image = None;
                }
            }
        });
        ui.separator();
        ui.label(title("Materials"));
        for (mat, tex) in loaded.design.materials.iter().zip(&mut loaded.samples) {
            ui.horizontal_wrapped(|ui| {
                if let Some(tile) = &mat.swatch {
                    if tex.is_none()
                        && let Ok(img) = tile.image()
                    {
                        *tex = Some(texture(ui, img));
                    }
                    if let Some(t) = tex {
                        ui.image((t.id(), vec2(28., 28.))).on_hover_ui(|ui| {
                            ui.image((t.id(), t.size_vec2()));
                        });
                    }
                } else {
                    let [r, g, b] = mat.paint();
                    let rect = ui.allocate_exact_size(Vec2::splat(28.), Sense::hover()).0;
                    ui.painter().rect_filled(rect, 3, Color::from_rgb(r, g, b));
                    outline(ui.painter(), rect, 3, Stroke::new(1.0_f32, DIVIDER));
                }
                ui.label(&mat.name);
                ui.label(sub(if mat.swatch.is_some() {
                    "Photo sample"
                } else if mat.glass {
                    "Glass"
                } else {
                    mat.finish.label()
                }));
            });
        }
        ui.separator();
        ui.label(title("Parts"));
        for part in &loaded.design.parts {
            ui.horizontal_wrapped(|ui| {
                ui.label(&part.name);
                if part.count > 1 {
                    ui.label(sub(format!("× {}", part.count)));
                }
                ui.label(sub(&part.material));
            });
        }
    }
}
