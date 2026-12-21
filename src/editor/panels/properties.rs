use super::*;
mod lettering;
pub(in crate::editor) use lettering::format_label;
mod structure;
mod trim;

fn object_heading(ui: &mut Ui, label: impl Into<String>) -> bool {
    ui.horizontal_top(|ui| {
        ui.label(title(label));
        ui.with_layout(Flow::right_to_left(Align::Min), |ui| {
            ui.small_button(tr("Hide"))
                .on_hover_text(tr("Hide selection    H"))
                .clicked()
        })
        .inner
    })
    .inner
}
pub(in crate::editor) fn value(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    imperial: bool,
) -> bool {
    measured(ui, label, v, range, imperial, false)
}

fn measured(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    imperial: bool,
    first: bool,
) -> bool {
    let factor = if imperial { 25.4 } else { 1. };
    let mut shown = *v / factor;
    let changed = ui
        .horizontal(|ui| {
            ui.label(tr(label));
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                let field = ui.add_sized(
                    vec2(107., 27.),
                    egui::DragValue::new(&mut shown)
                        .speed(if imperial { 0.25 } else { 5. })
                        .custom_parser(|s| measure::length(s, imperial).map(|mm| mm / factor))
                        .update_while_editing(false)
                        .range(*range.start() / factor..=*range.end() / factor)
                        .max_decimals(if imperial { 2 } else { 1 })
                        .suffix(if imperial { " in" } else { " mm" }),
                );
                accessibility::field(&field, label, first && ui.input(|i| i.key_pressed(Key::F7)));
                field.changed()
            })
            .inner
        })
        .inner;
    if changed {
        *v = shown * factor
    }
    changed
}
pub(in crate::editor) fn number(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
) {
    ui.horizontal(|ui| {
        ui.label(tr(label));
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            let field = ui.add_sized(
                vec2(107., 27.),
                egui::DragValue::new(v)
                    .speed(1.)
                    .range(range)
                    .suffix(suffix),
            );
            accessibility::field(&field, label, false);
        });
    });
}
type Samples = HashMap<String, egui::TextureHandle>;
pub(in crate::editor) fn sample(
    ui: &mut Ui,
    cache: &mut Samples,
    rect: Rect,
    finish: Finish,
    color: Paint,
) {
    ui.painter().rect_filled(rect, 3, rgb(color));
    if finish.textured() && ui.is_rect_visible(rect) {
        let handle = cache
            .entry(format!("preview-{finish:?}"))
            .or_insert_with_key(|name| {
                let pixels = scene::finish_preview(finish);
                ui.ctx().load_texture(
                    name.clone(),
                    egui::ColorImage::from_rgba_unmultiplied([64, 64], pixels.as_raw()),
                    egui::TextureOptions::LINEAR,
                )
            });
        ui.painter().image(handle.id(), rect, UV, rgb(color));
    }
}
fn finish(ui: &mut Ui, s: &mut Surface, cache: &mut Samples) {
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Material"));
        egui::ComboBox::from_id_salt("finish")
            .width(112.)
            .selected_text(tr(s.finish.label()))
            .show_ui(ui, |ui| {
                ui.set_min_width(162.);
                for entry in Finish::ALL {
                    ui.horizontal(|ui| {
                        let (r, response) = ui.allocate_exact_size(vec2(38., 25.), Sense::hover());
                        sample(ui, cache, r, entry, s.color);
                        if ui
                            .selectable_label(
                                s.finish == entry && s.texture.is_none() && s.maps.is_none(),
                                tr(entry.label()),
                            )
                            .clicked()
                            || response.hovered() && ui.input(|i| i.pointer.primary_clicked())
                        {
                            s.finish = entry;
                            s.texture = None;
                            s.maps = None;
                            s.repeat = None;
                            s.mapping = None;
                            s.optics = None;
                            ui.close();
                        }
                    });
                }
            });
        ui.color_edit_button_srgb(&mut s.color);
    });
    let side = ((ui.available_width() - 35.) / 8.).floor();
    for row in PALETTE.chunks(8) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            for (name, c) in row {
                let (r, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
                ui.painter().rect_filled(r, 4, rgb(*c));
                if response.hovered() || s.color == *c {
                    outline(ui.painter(), r.expand(1.5), 5, Stroke::new(1.8_f32, BLUE))
                }
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        ui.is_enabled(),
                        s.color == *c,
                        tr(name),
                    )
                });
                if response.on_hover_text(tr(name)).clicked() {
                    s.color = *c
                }
            }
        });
    }
}
fn material_controls(ui: &mut Ui, s: &mut Surface, allow_mapping: bool) -> Option<MapChannel> {
    let mut load = None;
    ui.collapsing(tr("Surface settings"), |ui| {
        let mut roughness = (s.roughness() as f64 * 100.).round();
        let mut metal = (s.metallic() as f64 * 100.).round();
        let before = (roughness, metal);
        number(ui, "Roughness", &mut roughness, 0.0..=100., " %");
        number(ui, "Metallic", &mut metal, 0.0..=100., " %");
        if (roughness, metal) != before {
            s.optics = Some(Optics::new(roughness as f32 * 0.01, metal as f32 * 0.01));
        }
        if allow_mapping && s.has_pattern() {
            let previous = s.mapping.unwrap_or_default();
            let mut rotation = previous.angle as f64;
            let [mut x, mut y] = previous.offset.map(|d| d as f64 * 100.);
            let before = (rotation, x, y);
            number(ui, "Pattern angle", &mut rotation, -360.0..=360., "°");
            number(ui, "Offset X", &mut x, -1000.0..=1000., " %");
            number(ui, "Offset Y", &mut y, -1000.0..=1000., " %");
            if (rotation, x, y) != before {
                let map = TextureMapping {
                    angle: rotation as f32,
                    offset: [x as f32 * 0.01, y as f32 * 0.01],
                    ..previous
                };
                s.mapping = (map != TextureMapping::default()).then_some(map);
            }
        }
        if (s.optics.is_some() || s.mapping.is_some())
            && ui.button(tr("Reset surface settings")).clicked()
        {
            s.optics = None;
            s.mapping = None;
        }
        ui.collapsing(tr("Material maps"), |ui| {
            for (channel,label,hint) in [
                (MapChannel::Colour,"Base colour…","Colour image in sRGB."),
                (MapChannel::Normal,"Normal map…","Surface relief in OpenGL format (+Y)."),
                (MapChannel::Orm,"ORM map…","Red controls occlusion, green roughness and blue metallic. The sliders multiply these values."),
                (MapChannel::Emissive,"Emissive map…","Glow colour in sRGB. Black stays dark.")
            ] {
                ui.horizontal_wrapped(|ui|{
                    if ui.button(tr(label)).on_hover_text(tr(hint)).clicked() {
                        load=Some(channel);
                    }
                    if s.map(channel).is_some() && ui.small_button(tr("Remove")).on_hover_text(tr(label)).clicked(){
                        remove_map(s, channel);
                    }
                });
            }
        });
    });
    load
}
fn remove_map(s: &mut Surface, channel: MapChannel) {
    s.set_map(channel, None);
    if !s.has_pattern() {
        s.mapping = None;
        s.repeat = None;
    }
}
fn architectural_finish(
    ui: &mut Ui,
    surface: &mut Surface,
    imp: bool,
    cache: &mut Samples,
) -> Option<MapChannel> {
    finish(ui, surface, cache);
    let load = material_controls(ui, surface, true);
    if surface.has_pattern() {
        let mut dimensions = |ui: &mut Ui| {
            let [w, h] = surface.repeat.unwrap_or([1000., 1000.]);
            let (mut width, mut height) = (w as f64, h as f64);
            let x = value(ui, "Tile width", &mut width, 1.0..=100_000., imp);
            let y = value(ui, "Tile height", &mut height, 1.0..=100_000., imp);
            if x || y {
                surface.repeat = Some([width as f32, height as f32]);
            }
        };
        if surface.texture.is_some() {
            dimensions(ui);
            if ui.button(tr("Remove texture")).clicked() {
                remove_map(surface, MapChannel::Colour);
            }
        } else {
            ui.collapsing(tr("Pattern size"), |ui| dimensions(ui));
        }
    }
    load
}
impl Editor {
    fn modified(&mut self, ui: &Ui, label: &str, change: impl FnOnce(&mut Project) -> Result<()>) {
        let key = format!("{}-{:?}-{}", label, self.selection, self.level);
        let merge = self.undo_key.as_ref() == Some(&key)
            && self.last_edit.elapsed() < Duration::from_millis(650);
        let mut project = self.history.project().clone();
        if let Err(e) = change(&mut project) {
            self.fail(e);
            return;
        }
        let result = if merge {
            self.history.amend(label, project)
        } else {
            self.history.commit(label, project)
        };
        if self.edited(result).is_some() {
            self.undo_key = (ui.input(|i| i.pointer.primary_down())
                || ui.ctx().wants_keyboard_input())
            .then_some(key)
        }
    }
    fn measured_room_panel(&mut self, ui: &mut Ui) {
        let imp = self.project().imperial;
        ui.label(title("Draw a room"));
        ui.label(sub(
            "Pick two corners on the plan or enter the inside dimensions here.",
        ));
        ui.add_space(6.);
        let draft = &mut self.plan.room;
        let size = &mut draft.size;
        measured(ui, "Width", &mut size.x, 200.0..=1e6, imp, true);
        value(ui, "Depth", &mut size.y, 200.0..=1e6, imp);
        ui.label(
            RichText::new(area_text(size.x * size.y / 1e6, imp))
                .font(bold(20.))
                .color(BLUE),
        );
        ui.separator();
        ui.label(RichText::new(tr("Starting corner")).font(bold(14.)));
        ui.label(sub("Wall centrelines"));
        let start = if let Some(a) = &mut self.anchor {
            a
        } else {
            &mut draft.start
        };
        value(ui, "Start X", &mut start.x, -1e6..=1e6, imp);
        value(ui, "Start Y", &mut start.y, -1e6..=1e6, imp);
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut draft.sign.x, 1., tr("Right"));
            ui.selectable_value(&mut draft.sign.x, -1., tr("Left"));
            ui.separator();
            ui.selectable_value(&mut draft.sign.y, 1., tr("Down"));
            ui.selectable_value(&mut draft.sign.y, -1., tr("Up"));
        });
        ui.add_space(9.);
        ui.horizontal(|ui| {
            if primary(ui, "Add room").clicked() {
                self.insert_measured_room()
            }
            if ui.button(tr("Cancel")).clicked() {
                self.set_tool(Tool::Select);
                self.select(None, false)
            }
        });
        ui.add_space(7.);
        note_box(
            ui,
            "Shared walls keep their thickness. New walls are 120 mm thick.",
        );
    }
    pub(super) fn properties(&mut self, ui: &mut Ui) {
        if self.tool == Tool::Room {
            return self.measured_room_panel(ui);
        }
        if self.tool == Tool::Text {
            ui.label(title("Text"));
            ui.label(sub("Click on the plan to add a label"));
            lettering::edit(ui, &mut self.label_text, &mut self.label_style, false);
            if ui.button(tr("Cancel")).clicked() {
                self.set_tool(Tool::Select);
                self.select(None, false);
            }
            return;
        }
        let Some(&id) = self.selection.first() else {
            ui.label(title("Inspect"));
            note_box(
                ui,
                "Select a wall, room, opening or furnishing in either view to edit it.",
            );
            return;
        };
        let level = self.level;
        let imp = self.project().imperial;
        let l = self.floor();
        if self.selection.len() > 1 && self.selection.iter().any(|id| l.item(*id).is_none()) {
            if object_heading(
                ui,
                locale::with_value("{value} selected", self.selection.len()),
            ) {
                self.hide_selection();
                return;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Copy")).clicked() {
                    self.copy();
                }
                if ui.button(tr("Duplicate")).clicked() {
                    self.duplicate();
                }
                if ui.button(tr("Rotate 15°")).clicked() {
                    self.rotate(15.);
                }
            });
            ui.separator();
            if ui
                .button(RichText::new(tr("Delete selection")).color(RED))
                .clicked()
            {
                self.remove_selection();
            }
            return;
        }
        let Some(layer) = l.layer(id) else { return };
        if l.layers[layer].locked || l.layers[layer].hidden {
            note_box(
                ui,
                "This layer is locked or hidden. Open Project to change it.",
            );
            return;
        }
        let focus = ui.input(|i| i.key_pressed(Key::F7));
        let mut surface = false;
        let mut map_choice = None;
        if let Some(item) = l.item(id) {
            let mut item = item.clone();
            let before = item.clone();
            let warnings = self
                .scene
                .through_cuts()
                .clearance(l, level, &item, &self.stairs);
            if object_heading(
                ui,
                if self.selection.len() > 1 {
                    locale::with_value("{value} selected", self.selection.len())
                } else {
                    "Furniture".into()
                },
            ) {
                self.hide_selection();
                return;
            }
            if self.selection.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Group")).clicked() {
                        self.group(true)
                    }
                    if ui.button(tr("Ungroup")).clicked() {
                        self.group(false)
                    }
                    for (label, column) in [("Align X", true), ("Align Y", false)] {
                        if ui.button(tr(label)).clicked() {
                            let ids = self.selection.clone();
                            self.change("Align", |p| p.align(level, &ids, column));
                        }
                    }
                });
            }
            let lock = ui.checkbox(&mut item.locked, tr("Lock position and finish"));
            if focus && item.locked {
                lock.request_focus()
            }
            ui.add_enabled_ui(!item.locked, |ui| {
                accessibility::field(
                    &ui.text_edit_singleline(&mut item.name),
                    "Furniture name",
                    focus,
                );
                if let Some(mut lamp) = item.lighting() {
                    ui.horizontal(|ui| {
                        ui.label(tr("Light"));
                        ui.add(
                            egui::DragValue::new(&mut lamp.power)
                                .range(0..=300)
                                .suffix(" %"),
                        )
                        .on_hover_text(tr("Set to zero to switch off"));
                        ui.color_edit_button_srgb(&mut lamp.color);
                    });
                    if Some(lamp) != item.lighting() {
                        item.lamp = Some(lamp)
                    }
                }
                ui.separator();
                value(ui, "Width", &mut item.width, 1.0..=100_000., imp);
                value(ui, "Depth", &mut item.depth, 1.0..=100_000., imp);
                value(ui, "Height", &mut item.height, 1.0..=50000., imp);
                structure::controls(self, ui, &mut item, imp);
                if item.cabinet().is_none()
                    && matches!(
                        item.kind.as_str(),
                        "bookcase" | "wardrobe" | "dresser" | "console"
                    )
                {
                    ui.horizontal(|ui| {
                        ui.label(tr("Sections"));
                        ui.add(egui::DragValue::new(&mut item.sections).range(1..=20));
                    });
                }
                structure::cabinet(ui, &mut item, imp);
                ui.separator();
                value(ui, "X", &mut item.pos.x, -1e6..=1e6, imp);
                value(ui, "Y", &mut item.pos.y, -1e6..=1e6, imp);
                value(ui, "Elevation", &mut item.elevation, 0.0..=50000., imp);
                number(ui, "Angle", &mut item.angle, -360.0..=360., "°");
                number(ui, "Price", &mut item.price, 0.0..=1e9, " €");
                if item.kind.starts_with("photo-") && item.surface.texture.is_some() {
                    if ui.button(tr("Refine photo and scale…")).clicked() {
                        self.photo = Some(photo::Photo::new(
                            self.history.project().clone(),
                            item.clone(),
                        ));
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("Tint"));
                        ui.color_edit_button_srgb(&mut item.surface.color);
                    });
                } else {
                    finish(ui, &mut item.surface, &mut self.cache);
                    let mapped = item.model.is_none() || item.surface.repeat.is_some();
                    map_choice = material_controls(ui, &mut item.surface, mapped)
                        .map(|c| (SurfacePart::Main, c));
                }
                if item.shaft.is_some() || item.model.is_some() || item.kind == "block" {
                    let mut enabled = item.shaft.as_ref().is_some_and(|s| s.enabled);
                    if ui
                        .checkbox(&mut enabled, tr("Cut floors above"))
                        .on_hover_text(tr(
                            "Open each slab this piece reaches and the ceiling below it.",
                        ))
                        .changed()
                    {
                        item.shaft.get_or_insert_with(Default::default).enabled = enabled;
                        if enabled
                            && item.model.is_some()
                            && item.shaft.as_ref().is_some_and(|s| s.treads.is_none())
                            && let Some(scan) = self.scene.measure_stairs(&item)
                            && let Some(shaft) = &mut item.shaft
                        {
                            shaft.treads = Some(scan);
                        }
                    }
                    if let Some(scan) = item.shaft.as_mut().and_then(|s| s.treads.as_mut()) {
                        ui.checkbox(&mut scan.enabled, tr("Walk on treads"));
                        if scan.enabled {
                            let status = if let Some(link) =
                                self.stairs.iter().find(|f| f.item == item.id)
                            {
                                format!(
                                    "{} {}",
                                    tr("Connected to"),
                                    self.project().levels[link.upper].name
                                )
                            } else {
                                tr("No matching landing").to_string()
                            };
                            ui.label(sub(format!(
                                "{} {} · {status}",
                                scan.samples.len(),
                                tr("treads")
                            )));
                        }
                    }
                }
            });
            surface = !item.locked && !item.kind.starts_with("photo-");
            if item != before {
                self.modified(ui, "Change furniture", move |p| {
                    let l = &mut p.levels[level];
                    let target = l
                        .items
                        .iter_mut()
                        .find(|i| i.id == id)
                        .ok_or("Select furniture")?;
                    *target = item;
                    Ok(())
                })
            }
            if ui.button(tr("Save to custom library")).clicked() {
                let result = self.change("Save furnishing", |p| {
                    let selected = p.levels[level]
                        .item(id)
                        .ok_or("Select furniture first.")?
                        .clone();
                    p.remember(&selected)
                });
                if result.is_some() {
                    self.message("Saved to Library → Custom.")
                }
            }
            if let Some(i) = self.floor().item(id)
                && let Some(key) = i.model.as_ref().or(i.surface.texture.as_ref())
                && let Some(asset) = self.project().assets.get(key)
            {
                let mut edit = false;
                let key = key.clone();
                ui.collapsing(tr("Source & licence"), |ui| {
                    ui.label(sub(&asset.source));
                    ui.label(format!("{}  ·  {}", asset.credit, asset.license));
                    ui.label(sub("Pivot at base centre"));
                    edit = ui.button(tr("Edit credits…")).clicked();
                });
                if edit {
                    self.edit_assets(Some(&key))
                }
            }
            if let Some(reason) = warnings.first() {
                ui.colored_label(RED, locale::notice(reason)).on_hover_text(
                    warnings
                        .iter()
                        .map(|w| locale::notice(w))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Duplicate")).clicked() {
                    self.duplicate()
                }
                if ui.button(tr("Rotate 90°")).clicked() {
                    self.rotate(90.)
                }
            });
        } else if let Some(w) = l.wall(id) {
            let mut w = w.clone();
            let before = w.clone();
            let mut rooms = l
                .rooms
                .iter()
                .filter(|r| r.boundary.contains(&id))
                .map(|r| {
                    (
                        r.id,
                        r.name.clone(),
                        w.room_side(r),
                        r.wall_finishes.get(&id).cloned(),
                    )
                })
                .collect::<Vec<_>>();
            rooms.sort_by(|a, b| a.1.cmp(&b.1));
            if let SurfacePart::Room(room) = self.tools.wall_part
                && !rooms.iter().any(|entry| entry.0 == room)
            {
                self.tools.wall_part = SurfacePart::Main;
            }
            let mut local_paint = None;
            if object_heading(ui, "Wall") {
                self.hide_selection();
                return;
            }
            ui.label(sub("Measurements use the centreline."));
            let lock = ui.checkbox(&mut w.locked, tr("Lock wall"));
            if focus && w.locked {
                lock.request_focus()
            }
            let mut length = w.length();
            ui.add_enabled_ui(!w.locked, |ui| {
                if measured(ui, "Length", &mut length, 10.0..=1e6, imp, true) {
                    w.b = w.a + (w.b - w.a) * (length / w.length())
                }
                value(ui, "Thickness", &mut w.thickness, 5.0..=5000., imp);
                value(ui, "Start height", &mut w.height, 0.0..=50000., imp);
                value(ui, "End height", &mut w.end_height, 0.0..=50000., imp);
                number(ui, "Arc", &mut w.arc, -340.0..=340., "°");
                value(ui, "Start X", &mut w.a.x, -1e6..=1e6, imp);
                value(ui, "Start Y", &mut w.a.y, -1e6..=1e6, imp);
                value(ui, "End X", &mut w.b.x, -1e6..=1e6, imp);
                value(ui, "End Y", &mut w.b.y, -1e6..=1e6, imp);
                ui.separator();
                ui.label(RichText::new(tr("Wall finish")).font(bold(14.)));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tools.wall_part, SurfacePart::Main, tr("Both"));
                    ui.selectable_value(&mut self.tools.wall_part, SurfacePart::Left, tr("Left"));
                    ui.selectable_value(&mut self.tools.wall_part, SurfacePart::Right, tr("Right"));
                    if !rooms.is_empty() {
                        ui.menu_button(tr("Room"), |ui| {
                            for (room, name, _, _) in &rooms {
                                if ui
                                    .selectable_value(
                                        &mut self.tools.wall_part,
                                        SurfacePart::Room(*room),
                                        format!("{name}  #{room}"),
                                    )
                                    .clicked()
                                {
                                    ui.close();
                                }
                            }
                        });
                    }
                });
                let part = self.tools.wall_part;
                let side = match part {
                    SurfacePart::Left => Some(WallSide::Left),
                    SurfacePart::Right => Some(WallSide::Right),
                    _ => None,
                };
                if let SurfacePart::Room(room) = part
                    && let Some((_, name, side, custom)) =
                        rooms.iter().find(|entry| entry.0 == room)
                {
                    ui.label(sub(format!("{name}  ·  {}", tr(&format!("{side:?}")))));
                    let current = custom.as_ref().unwrap_or_else(|| w.face(*side));
                    let mut paint = current.clone();
                    map_choice = architectural_finish(ui, &mut paint, imp, &mut self.cache)
                        .map(|c| (part, c));
                    if &paint != current {
                        local_paint = Some((room, paint));
                    }
                    if custom.is_some() && ui.button(tr("Use wall finish")).clicked() {
                        local_paint = Some((room, w.face(*side).clone()));
                    }
                } else if let Some(side) = side {
                    ui.label(sub("Looking from start to end."));
                    let mut paint = w.face(side).clone();
                    map_choice = architectural_finish(ui, &mut paint, imp, &mut self.cache)
                        .map(|c| (part, c));
                    if &paint != w.face(side) {
                        w.set_face(side, Some(paint))
                    }
                    if w.override_for(side).is_some() && ui.button(tr("Use base finish")).clicked()
                    {
                        w.set_face(side, None)
                    }
                } else {
                    if w.left.is_some() || w.right.is_some() || rooms.iter().any(|e| e.3.is_some())
                    {
                        ui.label(sub("Editing both replaces the separate finishes."));
                    }
                    map_choice = architectural_finish(ui, &mut w.surface, imp, &mut self.cache)
                        .map(|c| (part, c));
                    if before.surface != w.surface {
                        w.left = None;
                        w.right = None;
                    }
                }
                map_choice = trim::edit(ui, &mut w, imp, &mut self.cache).or(map_choice);
                if !matches!(part, SurfacePart::Room(_))
                    && rooms
                        .iter()
                        .any(|e| e.3.is_some() && side.is_none_or(|s| s == e.2))
                {
                    ui.label(sub(
                        "Changing this finish replaces room colours on this side.",
                    ));
                }
            });
            if let Some((room, paint)) = local_paint {
                self.modified(ui, "Change finish", move |p| {
                    p.levels[level].finish_in_room(id, room, paint)
                })
            }
            surface = !w.locked;
            if w != before {
                self.modified(ui, "Change wall", move |p| {
                    if w.a != before.a {
                        p.move_wall(level, id, w.a - before.a, Some(false))?
                    }
                    if w.b != before.b {
                        p.move_wall(level, id, w.b - before.b, Some(true))?
                    }
                    let l = &mut p.levels[level];
                    if w.surface != before.surface {
                        l.clear_room_finishes(id, None);
                    } else {
                        for side in [WallSide::Left, WallSide::Right] {
                            if w.override_for(side) != before.override_for(side) {
                                l.clear_room_finishes(id, Some(side));
                            }
                        }
                    }
                    *l.walls
                        .iter_mut()
                        .find(|x| x.id == id)
                        .ok_or("Unknown wall")? = w;
                    p.detect_rooms(level)
                });
            }
        } else if let Some(r) = l.room(id) {
            let mut r = r.clone();
            let old = r.clone();
            if object_heading(
                ui,
                if r.boundary.is_empty() {
                    "Floor"
                } else {
                    "Room"
                },
            ) {
                self.hide_selection();
                return;
            }
            accessibility::field(&ui.text_edit_singleline(&mut r.name), "Room name", focus);
            ui.label(
                RichText::new(area_text(self.scene.through_cuts().room_area(l, &r), imp))
                    .font(bold(20.))
                    .color(BLUE),
            );
            let (a, b) = bounds(r.points.iter().copied()).unwrap();
            ui.label(sub(format!(
                "{} × {} inside bounds",
                length_text(b.x - a.x, imp),
                length_text(b.y - a.y, imp)
            )));
            if !r.boundary.is_empty() && ui.button(tr("Add adjoining room")).clicked() {
                self.set_tool(Tool::Room);
                if self.layout == Layout::Model {
                    self.layout = Layout::Split;
                }
                return;
            }
            map_choice = architectural_finish(ui, &mut r.surface, imp, &mut self.cache)
                .map(|c| (SurfacePart::Main, c));
            let mut top = r.ceiling.is_some();
            if ui
                .checkbox(&mut top, tr("Show ceiling on visits"))
                .changed()
            {
                r.ceiling = top.then(|| Surface::new(PLASTER, Finish::Matte))
            }
            if let Some(c) = &mut r.ceiling {
                ui.horizontal(|ui| {
                    ui.label(tr("Ceiling paint"));
                    ui.color_edit_button_srgb(&mut c.color);
                });
                ui.collapsing(tr("Ceiling finish"), |ui| {
                    if let Some(channel) = architectural_finish(ui, c, imp, &mut self.cache) {
                        map_choice = Some((SurfacePart::Ceiling, channel))
                    }
                });
                value(ui, "Ceiling rise", &mut r.slope, -2000.0..=10000., imp);
            }
            if ui.button(tr("Room layouts…    Ctrl+L")).clicked() {
                self.open_layouts();
                return;
            }
            if ui.button(tr("Style room…    Ctrl+Shift+L")).clicked() {
                self.open_style();
                return;
            }
            let mut shown = !r.floor_hidden;
            if ui.checkbox(&mut shown, tr("Show floor")).changed() {
                r.floor_hidden = !shown;
            }
            if ui.button(tr("Cut floor…")).clicked() {
                self.begin_cutout(id);
                return;
            }
            if !r.voids.is_empty() {
                let mut fill = None;
                ui.collapsing(
                    locale::with_value("Floor cutouts ({value})", r.voids.len()),
                    |ui| {
                        for (n, hole) in r.voids.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{} · {}",
                                    n + 1,
                                    area_text(signed_area(hole).abs() / 1e6, imp)
                                ));
                                if ui.small_button(tr("Fill cutout")).clicked() {
                                    fill = Some(n);
                                }
                            });
                        }
                    },
                );
                if let Some(n) = fill {
                    r.voids.remove(n);
                }
            }
            if r != old {
                self.modified(ui, "Change room", move |p| {
                    *p.levels[level]
                        .rooms
                        .iter_mut()
                        .find(|r| r.id == id)
                        .ok_or("Missing room")? = r;
                    Ok(())
                })
            }
            surface = true;
        } else if let Some((w, o)) = l.opening(id) {
            let mut o = o.clone();
            let before = o.clone();
            let len = w.length();
            let parent = w.id;
            if object_heading(ui, tr(&o.label())) {
                self.hide_selection();
                return;
            }
            ui.label(sub(locale::with_value("Attached to wall {value}", parent)));
            if w.locked {
                ui.label(tr("Unlock this wall to edit the opening."));
                return;
            }
            measured(ui, "Centre", &mut o.offset, 0.0..=len, imp, true);
            value(ui, "Width", &mut o.width, 10.0..=len, imp);
            value(ui, "Height", &mut o.height, 10.0..=50000., imp);
            value(ui, "Sill", &mut o.sill, 0.0..=50000., imp);
            map_choice = joinery(ui, &mut o, imp, &mut self.cache).map(|c| (SurfacePart::Main, c));
            surface = true;
            if let Some(mut item) = self
                .floor()
                .wall(parent)
                .and_then(|wall| o.fitted_piece(wall))
                && ui.button(tr("Save fitting to library")).clicked()
            {
                item.angle = 0.;
                if self
                    .change("Save fitting to library", move |p| p.remember(&item))
                    .is_some()
                {
                    self.message("Saved to Library → Custom.")
                }
                return;
            }
            if o != before {
                self.modified(ui, "Change opening", move |p| {
                    *p.levels[level]
                        .walls
                        .iter_mut()
                        .flat_map(|w| &mut w.openings)
                        .find(|o| o.id == id)
                        .ok_or("Unknown opening")? = o;
                    Ok(())
                })
            }
        } else if let Some(n) = l.notes.iter().find(|n| n.id == id) {
            let mut n = n.clone();
            let original = n.clone();
            if object_heading(
                ui,
                if n.end.is_some() {
                    "Dimension"
                } else {
                    "Label"
                },
            ) {
                self.hide_selection();
                return;
            }
            if let Some(e) = &mut n.end {
                measured(ui, "End X", &mut e.x, -1e6..=1e6, imp, true);
                value(ui, "End Y", &mut e.y, -1e6..=1e6, imp);
            } else {
                let start = self.plan.focus_label.take() == Some(id);
                lettering::edit(ui, &mut n.text, &mut n.style, start || focus);
                if n.style != original.style {
                    self.label_style = n.style;
                }
            }
            value(ui, "X", &mut n.pos.x, -1e6..=1e6, imp);
            value(ui, "Y", &mut n.pos.y, -1e6..=1e6, imp);
            if n != original {
                self.modified(ui, "Edit note", move |p| {
                    *p.levels[level]
                        .notes
                        .iter_mut()
                        .find(|n| n.id == id)
                        .ok_or("Missing note")? = n;
                    Ok(())
                })
            }
        }
        if surface {
            let face = if self.floor().wall(id).is_some() {
                self.tools.wall_part
            } else {
                SurfacePart::Main
            };
            self.saved_finishes(ui, id, face);
            if ui.button(tr("Load texture…")).clicked() {
                map_choice = Some((face, MapChannel::Colour));
            }
            if let Some((part, channel)) = map_choice {
                self.file(FileOp::Texture(id, part, channel))
            }
        }
        if self.floor().room(id).is_none_or(|r| r.boundary.is_empty()) {
            ui.separator();
            if ui
                .button(RichText::new(tr("Delete selection")).color(RED))
                .clicked()
            {
                self.remove_selection()
            }
        }
        ui.label(sub(format!("Object {id}")));
    }
    pub(super) fn house(&mut self, ui: &mut Ui) {
        ui.label(title("Project"));
        let mut name = self.project().name.clone();
        if ui.text_edit_singleline(&mut name).changed() {
            self.modified(ui, "Rename project", move |p| {
                p.name = name;
                Ok(())
            })
        }
        ui.separator();
        ui.label(title("Levels"));
        let level = self.level;
        let imp = self.project().imperial;
        egui::ComboBox::from_id_salt("switch level")
            .selected_text(&self.floor().name)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for idx in 0..self.project().levels.len() {
                    if ui
                        .selectable_label(level == idx, &self.project().levels[idx].name)
                        .clicked()
                    {
                        self.choose_level(idx)
                    }
                }
            });
        let mut name = self.floor().name.clone();
        let mut elevation = self.floor().elevation;
        if ui.text_edit_singleline(&mut name).changed()
            || value(ui, "Elevation", &mut elevation, -1e6..=1e6, imp)
        {
            self.modified(ui, "Edit level", move |p| {
                p.levels[level].name = name;
                p.levels[level].elevation = elevation;
                Ok(())
            })
        }
        ui.horizontal_wrapped(|ui| {
            for (label, offset, copy) in [
                ("Add floor", 2800., false),
                ("Basement", -2800., false),
                ("Copy floor", 2800., true),
            ] {
                if ui.button(tr(label)).clicked() {
                    let new_name = if offset < 0. {
                        "Basement".into()
                    } else {
                        format!("Floor {}", self.project().levels.len())
                    };
                    if let Some(index) = self.change(label, |p| {
                        p.add_level(&new_name, elevation + offset, copy.then_some(level))
                    }) {
                        self.choose_level(index)
                    }
                }
            }
            if ui
                .add_enabled(
                    self.project().levels.len() > 1,
                    egui::Button::new(tr("Remove floor")),
                )
                .clicked()
            {
                self.change("Remove floor", |p| {
                    p.levels.remove(level);
                    Ok(())
                });
                self.choose_level(0);
            }
        });
        if ui
            .button(tr("Add floor from template…"))
            .on_hover_text(tr("Copy the first level of a saved home"))
            .clicked()
        {
            self.file(FileOp::Template)
        }
        if ui
            .checkbox(&mut self.all_levels, tr("Show all levels in 3D"))
            .changed()
        {
            self.view = View::Orbit;
            self.refresh()
        }
        ui.separator();
        ui.label(title("Layers"));
        let mut layers = self.floor().layers;
        for (index, label) in ["Structure", "Furniture", "Notes", "Blueprint"]
            .iter()
            .enumerate()
        {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    let mut visible = !layers[index].hidden;
                    if ui.checkbox(&mut visible, tr(label)).changed() {
                        layers[index].hidden = !visible
                    }
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        ui.checkbox(&mut layers[index].locked, tr("Lock"));
                    });
                })
            });
        }
        if self.floor().layers != layers {
            self.change("Change layer", |p| {
                p.levels[level].layers = layers;
                Ok(())
            });
        }
        ui.checkbox(&mut self.labels, tr("Room labels"));
        ui.checkbox(&mut self.dimensions, tr("Inside dimensions"));
        let hidden = self.floor().hidden_ids().count();
        if hidden > 0 {
            ui.menu_button(
                locale::with_value("Hidden objects ({value})", hidden),
                |ui| {
                    self.restore_menu(ui);
                },
            );
        }
        ui.separator();
        ui.label(title("Blueprint"));
        if ui.button(tr("Load image, SVG or PDF…")).clicked() {
            self.file(FileOp::Blueprint)
        }
        if let Some(mut bp) = self.floor().blueprint.clone() {
            ui.add_enabled_ui(!self.floor().layers[3].locked, |ui| {
                value(ui, "Width", &mut bp.width, 10.0..=1e6, imp);
                value(ui, "X", &mut bp.origin.x, -1e6..=1e6, imp);
                value(ui, "Y", &mut bp.origin.y, -1e6..=1e6, imp);
                ui.add(egui::Slider::new(&mut bp.opacity, 0.05..=1.).text(tr("Opacity")));
                if ui.button(tr("Calibrate from two points")).clicked() {
                    self.set_tool(Tool::Calibrate)
                }
                if self.plan.reference > 0. {
                    value(ui, "Known span", &mut self.tools.reference, 10.0..=1e6, imp);
                    if ui.button(tr("Set scale")).clicked()
                        && let Ok(width) =
                            exchange::calibrate(bp.width, self.plan.reference, self.tools.reference)
                    {
                        bp.width = width;
                        self.plan.reference = 0.;
                        self.plan = PlanState::default()
                    }
                }
                if Some(&bp) != self.floor().blueprint.as_ref() {
                    self.modified(ui, "Adjust blueprint", move |p| {
                        p.levels[level].blueprint = Some(bp);
                        Ok(())
                    })
                }
                ui.add(egui::Slider::new(&mut self.tools.trace.threshold, 10..=230).text(tr("Threshold")));
                value(
                    ui,
                    "Min. wall",
                    &mut self.tools.trace.min_mm,
                    150.0..=10000.,
                    imp,
                );
                ui.checkbox(&mut self.tools.trace.thickness, tr("Estimate wall thickness"));
                ui.checkbox(&mut self.tools.trace.openings, tr("Find doors and windows"))
                    .on_hover_text(tr("Look for gaps between aligned wall strokes. Check the opening types in the preview."));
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
                    ui.checkbox(&mut self.tools.trace.angles,tr("Find angled walls"))
                        .on_hover_text(tr("Keep the rotation of the original page."));
                    ui.checkbox(&mut self.tools.trace.clean,tr("Clean up speckles"));
                    ui.checkbox(&mut self.tools.trace.shadows,tr("Correct paper shadows"));
                    ui.checkbox(&mut self.tools.trace.recognize,tr("Recognise symbols locally"))
                        .on_hover_text(tr("Read door and window symbols and leave likely furniture and dimension lines unchecked."));
                });
                self.trace_controls(ui);
                self.paper_controls(ui);
                if ui.button(tr("Remove blueprint")).clicked() {
                    self.change("Remove blueprint", |p| {
                        p.levels[level].blueprint = None;
                        Ok(())
                    });
                }
            });
        }
        ui.separator();
        if ui.button(tr("Costs & shopping list")).clicked() {
            self.tools.budget = true
        }
        if ui.button(tr("Design history")).clicked() {
            self.open_timeline()
        }
        if ui
            .add_enabled(
                !self.project().assets.is_empty(),
                egui::Button::new(tr("Embedded files & credits…")),
            )
            .clicked()
        {
            self.edit_assets(None)
        }
        if ui.button(tr("Daylight & shadows")).clicked() {
            self.tools.light = true
        }
        let mut settings = self.floor().storey;
        ui.collapsing(tr("Floor and ceiling"), |ui| {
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
        });
        if settings != self.floor().storey {
            self.modified(ui, "Floor and ceiling", move |p| {
                p.levels[level].storey = settings;
                Ok(())
            });
        }
        ui.label(sub(&self.adapter));
    }
}

fn opening_slider(ui: &mut Ui, open: &mut u8) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Open by"));
        ui.spacing_mut().slider_width = (ui.available_width() - 56.).clamp(66., 106.);
        ui.add(egui::Slider::new(open, 0..=100).suffix(" %"));
    });
}

fn joinery(ui: &mut Ui, o: &mut Opening, imp: bool, cache: &mut Samples) -> Option<MapChannel> {
    let visible_columns = o.columns();
    let original = o
        .mount()
        .filter(|m| m.kind == o.kind)
        .map(|m| (m.rest, m.closed));
    let j = &mut o.joinery;
    if let Some((rest, closed)) = original {
        if ui
            .checkbox(&mut j.original, tr("Use imported model"))
            .changed()
        {
            if j.original {
                j.open = rest.unwrap_or(100);
            } else if o.kind != OpeningKind::Door {
                *j = Joinery {
                    price: j.price,
                    ..Default::default()
                };
            } else if rest.is_none() {
                j.open = 100;
            }
        }
        if j.original {
            if rest.is_some() {
                opening_slider(ui, &mut j.open);
            } else if closed && o.kind == OpeningKind::Door {
                ui.label(sub(
                    "This model is closed. Switch off the imported model to use an opening door.",
                ));
            }
            ui.checkbox(&mut j.right, tr("Mirror across width"));
            ui.checkbox(&mut o.flip, tr("Opposite face"));
        }
    }
    if o.kind == OpeningKind::Door && !j.original {
        let style_label = |style| {
            tr(match style {
                DoorStyle::Hinged => "Hinged",
                DoorStyle::Double => "Double doors",
                DoorStyle::Sliding => "Sliding",
                DoorStyle::Folding => "Folding",
            })
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Type"));
            egui::ComboBox::from_id_salt("leaf-style")
                .selected_text(style_label(j.style))
                .show_ui(ui, |ui| {
                    for style in [
                        DoorStyle::Hinged,
                        DoorStyle::Double,
                        DoorStyle::Sliding,
                        DoorStyle::Folding,
                    ] {
                        ui.selectable_value(&mut j.style, style, style_label(style));
                    }
                });
        });
        opening_slider(ui, &mut j.open);
        if j.style != DoorStyle::Double {
            ui.checkbox(
                &mut j.right,
                tr(if j.style == DoorStyle::Sliding {
                    "Slide to the right"
                } else {
                    "Hinge on the right"
                }),
            );
        }
        ui.checkbox(
            &mut o.flip,
            tr(if j.style == DoorStyle::Sliding {
                "Opposite face"
            } else {
                "Reverse swing"
            }),
        );
        ui.checkbox(&mut j.glazed, tr("Glazed panels"));
    }
    if !j.original && (o.kind == OpeningKind::Window || j.glazed) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Panes across"));
            let mut shown = visible_columns as u8;
            if ui
                .add(egui::DragValue::new(&mut shown).range(1..=8))
                .changed()
            {
                j.columns = shown
            }
            let mut auto = j.columns == 0;
            if ui.checkbox(&mut auto, tr("Auto")).changed() {
                j.columns = if auto { 0 } else { shown }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Panes high"));
            ui.add(egui::DragValue::new(&mut j.rows).range(1..=8));
        });
    }
    number(ui, "Price", &mut j.price, 0.0..=1e9, " €");
    let mut surface = o.finish.clone().unwrap_or_else(|| o.default_surface());
    let previous = surface.clone();
    let load = architectural_finish(ui, &mut surface, imp, cache);
    if previous != surface {
        o.finish = Some(surface)
    }
    if o.finish.is_some() && ui.button(tr("Restore original finish")).clicked() {
        o.finish = None
    }
    ui.menu_button(tr("Convert opening"), |ui| {
        for kind in [OpeningKind::Door, OpeningKind::Window, OpeningKind::Passage] {
            if kind != o.kind && ui.button(tr(&format!("{kind:?}"))).clicked() {
                o.convert(kind);
                ui.close();
            }
        }
    });
    load
}
