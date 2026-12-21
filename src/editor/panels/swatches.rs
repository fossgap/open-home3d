use super::*;

impl Editor {
    pub(super) fn saved_finishes(&mut self, ui: &mut Ui, id: Id, part: SurfacePart) {
        let Some(paint) = self
            .floor()
            .surface_part(id, part)
            .cloned()
            .or_else(|| self.floor().opening(id).map(|(_, o)| o.default_surface()))
        else {
            return;
        };
        let level = self.level;
        let mut chosen = None;
        let mut remove = None;
        let mut save = false;
        ui.menu_button(tr("Saved finishes"), |ui| {
            ui.set_width(275.);
            let p = self.history.project();
            let same = self.selection.iter().skip(1).all(|&target| {
                let l = &p.levels[level];
                l.surface_part(target, part).map_or_else(
                    || {
                        l.opening(target)
                            .is_some_and(|(_, o)| o.default_surface() == paint)
                    },
                    |s| s == &paint,
                )
            });
            let known = p.swatches.iter().any(|entry| entry.surface == paint);
            if ui
                .add_enabled(same && !known, egui::Button::new(tr("Save current finish")))
                .clicked()
            {
                save = true;
                ui.close();
            }
            if p.swatches.is_empty() {
                ui.label(sub("Or use Furniture → Import to add a texture library."));
                return;
            }
            ui.separator();
            ScrollArea::vertical().max_height(280.).show_rows(
                ui,
                35.,
                p.swatches.len(),
                |ui, range| {
                    for index in range {
                        let entry = &p.swatches[index];
                        ui.horizontal(|ui| {
                            let (r, response) =
                                ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                            let s = &entry.surface;
                            ui.painter().rect_filled(r, 3, rgb(s.color));
                            if let Some(key) = &s.texture {
                                let key = format!("finish-{key}");
                                if !self.cache.contains_key(&key)
                                    && let Some(src) = scene::image_for(p, s)
                                {
                                    let mut pixels = Vec::with_capacity(48 * 48 * 4);
                                    for y in 0..48 {
                                        for x in 0..48 {
                                            pixels.extend(
                                                src[(x * src.width() / 48, y * src.height() / 48)]
                                                    .0,
                                            );
                                        }
                                    }
                                    let img =
                                        egui::ColorImage::from_rgba_unmultiplied([48, 48], &pixels);
                                    self.cache.insert(
                                        key.clone(),
                                        ui.ctx().load_texture(
                                            key.clone(),
                                            img,
                                            egui::TextureOptions::LINEAR,
                                        ),
                                    );
                                }
                                if let Some(t) = self.cache.get(&key) {
                                    ui.painter().image(
                                        t.id(),
                                        r,
                                        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                                        rgb(s.color),
                                    );
                                }
                            }
                            let btn = egui::Button::new(&entry.name)
                                .selected(same && *s == paint)
                                .truncate();
                            let hint = if let Some([w, h]) = s.repeat {
                                format!("{} · {} · {w} × {h} mm", entry.category, entry.name)
                            } else {
                                entry.name.clone()
                            };
                            if ui
                                .add_sized(vec2(191., 30.), btn)
                                .on_hover_text(hint)
                                .clicked()
                                || response.clicked()
                            {
                                chosen = Some(s.clone());
                                ui.close();
                            }
                            if ui
                                .small_button("×")
                                .on_hover_text(tr("Remove saved finish"))
                                .clicked()
                            {
                                remove = Some(index);
                                ui.close();
                            }
                        });
                    }
                },
            );
        });
        if let Some(surface) = chosen {
            let ids = self.selection.clone();
            self.change("Apply saved finish", |p| {
                for id in ids {
                    p.levels[level].set_surface_part(id, part, surface.clone())?;
                }
                Ok(())
            });
        } else if let Some(index) = remove {
            self.change("Remove saved finish", |p| {
                p.swatches.remove(index);
                Ok(())
            });
        } else if save {
            let name = paint
                .texture
                .as_ref()
                .and_then(|k| self.project().assets.get(k))
                .map(|a| a.name.clone())
                .unwrap_or_else(|| {
                    let [r, g, b] = paint.color;
                    format!(
                        "{} · #{r:02X}{g:02X}{b:02X}",
                        tr(&format!("{:?}", paint.finish))
                    )
                });
            self.change("Save current finish", |p| {
                p.swatches.push(Swatch {
                    name,
                    category: String::new(),
                    surface: paint,
                });
                Ok(())
            });
        }
    }
}
