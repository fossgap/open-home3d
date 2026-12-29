//! Show the actual draft textures in the approval card. A five-room floor
//! has one swatch. Details still lists every affected face and room.
use super::*;

pub(super) type Textures = HashMap<String, egui::TextureHandle>;

struct Entry<'a> {
    command: &'a Command,
    product: &'a ProductRef,
    color: Paint,
    count: usize,
}

fn entries(commands: &[Command]) -> Vec<Entry<'_>> {
    let mut list: Vec<Entry<'_>> = Vec::new();
    for command in commands {
        let (product, color) = match command {
            Command::Cover { material, .. } => (&material.product, material.color),
            Command::FitVanity { spec, .. } => (&spec.product, spec.color),
            _ => return Vec::new(),
        };
        if let Some(found) = list.iter_mut().find(|e| {
            matches!(
                (e.command, command),
                (Command::Cover { material: a, .. }, Command::Cover { material: b, .. })
                    if a == b
            )
        }) {
            found.count += 1;
        } else {
            list.push(Entry {
                command,
                product,
                color,
                count: 1,
            });
        }
    }
    list
}

fn texture<'a>(
    ui: &Ui,
    cache: &'a mut Textures,
    editor: &Editor,
    change: &Command,
) -> Option<(&'a egui::TextureHandle, Vec2)> {
    let home = editor.draft.as_ref()?;
    let level = home.levels.get(editor.level)?;
    let (key, patch, extent) = match change {
        Command::Cover { id, part, material } if material.swatch.is_some() => {
            let surface = level.surface_part(*id, *part)?;
            let [w, h] = surface.repeat.unwrap_or([1., 1.]);
            (surface.texture.as_ref()?, None, vec2(w, h))
        }
        Command::FitVanity { id, spec } if spec.swatch.is_some() => {
            let [w, _, h] = spec.cabinet_mm;
            (
                level.item(*id)?.model.as_ref()?,
                spec.swatch.as_ref(),
                vec2(w, h),
            )
        }
        _ => return None,
    };
    if !cache.contains_key(key) {
        let pixels = match patch {
            Some(patch) => patch.image().ok()?,
            None => home_model::exchange::decode_image(&home.assets.get(key)?.bytes).ok()?,
        };
        // At most a few distinct images are shown in the compact summary.
        if cache.len() >= 12 {
            cache.clear();
        }
        cache.insert(key.clone(), piece::texture(ui, pixels));
    }
    Some((cache.get(key)?, extent / extent.max_elem()))
}

pub(super) fn show(ui: &mut Ui, cache: &mut Textures, editor: &Editor) -> bool {
    let list = entries(&editor.tools.design.commands);
    for e in list.iter().take(4) {
        ui.add_space(3.);
        ui.horizontal(|ui| {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(48.), Sense::hover());
            ui.painter().rect_filled(rect, 3, rgb(e.color));
            if ui.is_rect_visible(rect)
                && let Some((t, size)) = texture(ui, cache, editor, e.command)
            {
                // The encoded bitmap is square, the physical repeat usually
                // isn't. Crop the chip and preserve the ratio on hover.
                let uv = Rect::from_center_size(UV.center(), vec2(size.y, size.x));
                ui.painter().image(t.id(), rect, uv, Color::WHITE);
                response.on_hover_ui(|ui| {
                    ui.image((t.id(), size * 220.));
                    if let Some(sample) = &e.product.sample {
                        if let Some(label) = &sample.label {
                            ui.label(label);
                        }
                        if let Some(n) = sample.page {
                            ui.label(format!("{} {n}", tr("Page")));
                        }
                        if let Some(url) = &sample.source {
                            ui.label(sub(url));
                        }
                    }
                });
            }
            outline(ui.painter(), rect, 3, Stroke::new(1.0_f32, DIVIDER));
            ui.vertical(|ui| {
                let mut name = e.product.name.clone();
                if e.count > 1 {
                    name.push_str(&format!("  × {}", e.count));
                }
                ui.add(egui::Label::new(RichText::new(name).size(13.5).color(INK)).wrap());
                let [r, g, b] = e.color;
                let label = tr(if e.product.sample.is_some() {
                    "Sampled colour"
                } else {
                    "Estimated appearance"
                });
                let mut detail = format!("{label} · #{r:02X}{g:02X}{b:02X}");
                if e.product.provisional {
                    detail.push_str(&format!(" · {}", tr("Provisional")));
                }
                ui.add(egui::Label::new(sub(detail)).wrap());
            });
        });
    }
    !list.is_empty()
}

#[test]
fn product_card_groups_common_assignments_and_keeps_mixed_reviews_complete() {
    let covering = |id, decor| Command::Cover {
        id,
        part: SurfacePart::Main,
        material: Box::new(
            serde_json::from_value(serde_json::json!({
                "product":{"name":"Limestone"},"color":[162,161,160],
                "size_mm":[600,200],"decor":decor,"finish":"tile"
            }))
            .unwrap(),
        ),
    };
    let mut changes = vec![covering(3, false), covering(4, true), covering(5, false)];
    let cards = entries(&changes);
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].count, 2);
    assert_eq!(cards[1].count, 1);
    changes.push(Command::Delete { id: 4 });
    assert!(entries(&changes).is_empty());
}
