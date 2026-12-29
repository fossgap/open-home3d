use super::*;
mod batch;
mod common;
mod header;
mod lettering;
mod paint;
pub(in crate::editor) use lettering::format_label;
mod structure;
mod trim;

fn set_cut(scene: &Scene, item: &mut Item, enabled: bool) {
    item.shaft.get_or_insert_with(Default::default).enabled = enabled;
    if enabled
        && item.model.is_some()
        && item.shaft.as_ref().is_some_and(|s| s.treads.is_none())
        && let Some(scan) = scene.measure_stairs(item)
        && let Some(shaft) = &mut item.shaft
    {
        shaft.treads = Some(scan);
    }
}

// A horizontal layout normally expands to fit unbroken labels. Reserve the
// input column even for long translations and nested material settings.
fn field_label(ui: &mut Ui, label: &str) {
    let width = (ui.available_width() - 107. - ui.spacing().item_spacing.x).max(38.);
    ui.allocate_ui_with_layout(vec2(width, 27.), Flow::left_to_right(Align::Center), |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(tr(label)).wrap());
    });
}

fn name_input(ui: &mut Ui, label: &str, name: &mut String, mixed: bool, focus: bool) -> bool {
    let hint = if mixed {
        format!("{} · {}", tr(label), tr("Mixed"))
    } else {
        tr(label).into()
    };
    let field = ui.add(
        egui::TextEdit::singleline(name)
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(7, 6))
            .hint_text(RichText::new(hint).color(MUTED)),
    );
    accessibility::field(&field, label, focus);
    field.changed()
}

fn count_input(ui: &mut Ui, label: &str, n: &mut u8, range: std::ops::RangeInclusive<u8>) -> bool {
    ui.horizontal(|ui| {
        field_label(ui, label);
        let field = ui.add_sized(vec2(107., 27.), egui::DragValue::new(n).range(range));
        accessibility::field(&field, label, false);
        field.changed()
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
            field_label(ui, label);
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
        field_label(ui, label);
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
fn price_field(ui: &mut Ui, price: &mut f64, money: &estimate::Exchange) {
    if let Some(value) = common::quantity(
        ui,
        "Price",
        std::iter::once(*price),
        0.0..=1e9,
        common::Unit::Price(money),
    ) {
        *price = value.min(1e9);
    }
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
    if let Some(edit) = paint::picker(ui, &[s], cache, false) {
        edit.apply(s);
    }
}
fn material_controls(ui: &mut Ui, s: &mut Surface, allow_mapping: bool) -> Option<MapChannel> {
    let (edit, load) = paint::settings(ui, &[s], allow_mapping);
    if let Some(edit) = edit {
        edit.apply(s);
    }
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
    if paint::measured(surface) {
        if let Some(edit) = paint::piece_size(ui, &[surface], imp) {
            edit.apply(surface);
        }
    } else if surface.has_pattern() {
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
    pub(super) fn modified(
        &mut self,
        ui: &Ui,
        label: &str,
        change: impl FnOnce(&mut Project) -> Result<()>,
    ) {
        self.modified_field(ui, label, label, |p, _| change(p))
    }
    fn modified_field(
        &mut self,
        ui: &Ui,
        label: &str,
        field: &str,
        change: impl FnOnce(&mut Project, &Scene) -> Result<()>,
    ) {
        let key = format!("{}-{:?}-{}", field, self.selection, self.level);
        let merge = self.undo_key.as_ref() == Some(&key)
            && self.last_edit.elapsed() < Duration::from_millis(650);
        let mut project = self.history.project().clone();
        if let Err(e) = change(&mut project, &self.scene) {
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
    fn locked_layer_help(ui: &mut Ui) -> bool {
        note_box(
            ui,
            "This layer is locked or hidden. Open Project to change it.",
        );
        action_row(ui, "Layers", "Open layers").clicked()
    }

    fn properties(&mut self, ui: &mut Ui) {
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
            ui.label(title("Select an object"));
            ui.label(sub(
                "Select a wall, room, opening or furnishing in either view to edit it.",
            ));
            ui.add_space(8.);
            if action_row(ui, "Search", "Find object")
                .on_hover_text(tr("Find object…    Ctrl+F"))
                .clicked()
            {
                self.find_object();
            }
            if action_row(ui, "Select", "Next object")
                .on_hover_text("F6")
                .clicked()
            {
                self.cycle_object(false);
            }
            if action_row(ui, "Measure", "Insert by measurement")
                .on_hover_text(tr("Insert by measurement…    Ctrl+K"))
                .clicked()
            {
                self.begin_insert();
            }
            return;
        };
        let level = self.level;
        let imp = self.project().imperial;
        let l = self.floor();
        if self.selection.len() > 1 {
            return self.batch_properties(ui);
        }
        let Some(layer) = l.layer(id) else { return };
        if l.layers[layer].locked || l.layers[layer].hidden {
            if Self::locked_layer_help(ui) {
                self.project_overview();
            }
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
            let lock = ui.checkbox(&mut item.locked, tr("Lock position and finish"));
            if focus && item.locked {
                lock.request_focus()
            }
            ui.add_enabled_ui(!item.locked, |ui| {
                name_input(ui, "Furniture name", &mut item.name, false, focus);
                price_field(ui, &mut item.price, &self.project().pricing.budget.exchange);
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
                section(ui, "Dimensions");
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
                    count_input(ui, "Sections", &mut item.sections, 1..=20);
                }
                structure::cabinet(ui, &mut item, imp);
                section(ui, "Position");
                value(ui, "X", &mut item.pos.x, -1e6..=1e6, imp);
                value(ui, "Y", &mut item.pos.y, -1e6..=1e6, imp);
                value(ui, "Elevation", &mut item.elevation, 0.0..=50000., imp);
                number(ui, "Angle", &mut item.angle, -360.0..=360., "°");
                if item.shaft.is_some() || item.model.is_some() || item.kind == "block" {
                    let mut enabled = item.shaft.as_ref().is_some_and(|s| s.enabled);
                    if ui
                        .checkbox(&mut enabled, tr("Cut floors above"))
                        .on_hover_text(tr(
                            "Open each slab this piece reaches and the ceiling below it.",
                        ))
                        .changed()
                    {
                        set_cut(&self.scene, &mut item, enabled);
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
                section(ui, "Finish");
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
                    if item.price != target.price {
                        p.pricing.budget.forget_quote(id);
                    }
                    *target = item;
                    Ok(())
                })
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
            let mut local_paint = None;
            let lock = ui.checkbox(&mut w.locked, tr("Lock wall"));
            if focus && w.locked {
                lock.request_focus()
            }
            let mut length = w.length();
            ui.add_enabled_ui(!w.locked, |ui| {
                section(ui, "Dimensions");
                ui.label(sub("Measurements use the centreline."));
                if measured(ui, "Length", &mut length, 10.0..=1e6, imp, true) {
                    w.b = w.a + (w.b - w.a) * (length / w.length())
                }
                value(ui, "Thickness", &mut w.thickness, 5.0..=5000., imp);
                value(ui, "Start height", &mut w.height, 0.0..=50000., imp);
                value(ui, "End height", &mut w.end_height, 0.0..=50000., imp);
                number(ui, "Arc", &mut w.arc, -340.0..=340., "°");
                ui.collapsing(tr("Endpoints"), |ui| {
                    value(ui, "Start X", &mut w.a.x, -1e6..=1e6, imp);
                    value(ui, "Start Y", &mut w.a.y, -1e6..=1e6, imp);
                    value(ui, "End X", &mut w.b.x, -1e6..=1e6, imp);
                    value(ui, "End Y", &mut w.b.y, -1e6..=1e6, imp);
                });
                let part = paint::wall_target(
                    ui,
                    &mut self.tools.finish_part,
                    rooms.iter().map(|(id, name, _, _)| (*id, name.as_str())),
                );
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
            name_input(ui, "Room name", &mut r.name, false, focus);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(area_text(self.scene.through_cuts().room_area(l, &r), imp))
                        .font(bold(20.))
                        .color(BLUE),
                );
                ui.label(sub("Net area"));
            });
            let (a, b) = bounds(r.points.iter().copied()).unwrap();
            ui.label(sub(format!(
                "{} × {}  ·  {}",
                length_text(b.x - a.x, imp),
                length_text(b.y - a.y, imp),
                tr("Inside bounds")
            )));
            section(ui, "Floor and ceiling");
            ui.horizontal_wrapped(|ui| {
                let mut shown = !r.floor_hidden;
                if ui.checkbox(&mut shown, tr("Show floor")).changed() {
                    r.floor_hidden = !shown;
                }
                ui.checkbox(&mut r.outdoor, tr("Outdoor area"))
                    .on_hover_text(tr("Count this floor separately from indoor space."));
            });
            let mut top = r.ceiling.is_some();
            if ui
                .checkbox(&mut top, tr("Show ceiling on visits"))
                .changed()
            {
                r.ceiling = top.then(|| Surface::new(PLASTER, Finish::Matte))
            }
            if top {
                value(ui, "Ceiling rise", &mut r.slope, -2000.0..=10000., imp);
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
            let part = paint::room_target(ui, &mut self.tools.finish_part, top);
            let target = match (part, &mut r.ceiling) {
                (SurfacePart::Ceiling, Some(c)) => c,
                _ => &mut r.surface,
            };
            map_choice = architectural_finish(ui, target, imp, &mut self.cache).map(|c| (part, c));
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
            ui.label(sub(locale::with_value("Attached to wall {value}", parent)));
            if w.locked {
                ui.label(tr("Unlock this wall to edit the opening."));
                return;
            }
            section(ui, "Dimensions");
            measured(ui, "Centre", &mut o.offset, 0.0..=len, imp, true);
            value(ui, "Width", &mut o.width, 10.0..=len, imp);
            value(ui, "Height", &mut o.height, 10.0..=50000., imp);
            value(ui, "Sill", &mut o.sill, 0.0..=50000., imp);
            price_field(
                ui,
                &mut o.joinery.price,
                &self.project().pricing.budget.exchange,
            );
            map_choice = joinery(ui, &mut o, imp, &mut self.cache).map(|c| (SurfacePart::Main, c));
            surface = true;
            if o != before {
                self.modified(ui, "Change opening", move |p| {
                    if before.joinery.price != o.joinery.price {
                        p.pricing.budget.forget_quote(id);
                    }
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
            if let Some(link) = &mut n.connection {
                let path = original.path(l);
                let pins = (link.from, link.to);
                let length = path.windows(2).map(|s| s[0].distance(s[1])).sum();
                ui.label(
                    RichText::new(length_text(length, imp))
                        .font(bold(20.))
                        .color(BLUE),
                );
                super::project::name_field(ui, "Name", &mut n.text);
                egui::ComboBox::from_id_salt("network")
                    .selected_text(tr(link.system.label()))
                    .show_ui(ui, |ui| {
                        for system in Service::ALL {
                            ui.selectable_value(&mut link.system, system, tr(system.label()));
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label(tr("Line colour"));
                    let mut ink = link.ink();
                    if ui.color_edit_button_srgb(&mut ink).changed() {
                        link.color = Some(ink);
                    }
                    if link.color.is_some() && ui.small_button(tr("Reset")).clicked() {
                        link.color = None;
                    }
                });
                section(ui, "Endpoints");
                for (idx, pin) in [(0, &mut link.from), (path.len() - 1, &mut link.to)] {
                    ui.push_id(idx, |ui| {
                        let target = pin.and_then(|id| l.item(id));
                        if let Some(i) = target {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(&i.name);
                                if ui.button(tr("Detach")).clicked() {
                                    *pin = None;
                                }
                            });
                        } else {
                            let mut at = path[idx];
                            value(ui, "X", &mut at.x, -1e6..=1e6, imp);
                            value(ui, "Y", &mut at.y, -1e6..=1e6, imp);
                            if idx == 0 {
                                for v in &mut link.via {
                                    *v += n.pos - at;
                                }
                                n.pos = at;
                            } else {
                                n.end = Some(at);
                            }
                        }
                    });
                }
                if (link.from, link.to) != pins {
                    n.pos = path[0];
                    n.end = path.last().copied();
                    link.via = path[1..path.len() - 1].iter().map(|p| *p - n.pos).collect();
                }
                if !link.via.is_empty() {
                    section(ui, "Bends");
                    for (i, p) in link.via.iter_mut().enumerate() {
                        ui.push_id(("via", i), |ui| {
                            let mut at = *p + n.pos;
                            value(ui, "X", &mut at.x, -1e6..=1e6, imp);
                            value(ui, "Y", &mut at.y, -1e6..=1e6, imp);
                            *p = at - n.pos;
                        });
                    }
                }
            } else if let Some(e) = &mut n.end {
                ui.label(
                    RichText::new(length_text((*e - n.pos).length(), imp))
                        .font(bold(20.))
                        .color(BLUE),
                );
                section(ui, "Endpoints");
                measured(ui, "Start X", &mut n.pos.x, -1e6..=1e6, imp, true);
                value(ui, "Start Y", &mut n.pos.y, -1e6..=1e6, imp);
                value(ui, "End X", &mut e.x, -1e6..=1e6, imp);
                value(ui, "End Y", &mut e.y, -1e6..=1e6, imp);
            } else {
                if let Some(code) = &mut n.code {
                    ui.label(tr("Reference code"));
                    ui.add(egui::TextEdit::singleline(code).char_limit(6));
                }
                let start = self.plan.focus_label.take() == Some(id);
                lettering::edit(ui, &mut n.text, &mut n.style, start || focus);
                if n.style != original.style {
                    self.label_style = n.style.clone();
                }
                section(ui, "Position");
                value(ui, "X", &mut n.pos.x, -1e6..=1e6, imp);
                value(ui, "Y", &mut n.pos.y, -1e6..=1e6, imp);
            }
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
            let face = if self.floor().wall(id).is_some() || self.floor().room(id).is_some() {
                self.tools.finish_part
            } else {
                SurfacePart::Main
            };
            if self.finish_actions(ui, id, face, true) {
                map_choice = Some((face, MapChannel::Colour));
            }
            if let Some((part, channel)) = map_choice {
                self.file(FileOp::Texture(part, channel))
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
        if let Some(room) = self.floor().room(id) {
            let enclosed = !room.boundary.is_empty();
            section(ui, "Room tools");
            if action_row(ui, "Layers", "Room layouts")
                .on_hover_text(tr("Room layouts…    Ctrl+L"))
                .clicked()
            {
                self.open_layouts();
            }
            if action_row(ui, "Pencil", "Style room")
                .on_hover_text(tr("Style room…    Ctrl+Shift+L"))
                .clicked()
            {
                self.open_style();
            }
            if enclosed && action_row(ui, "Add", "Add adjoining room").clicked() {
                self.set_tool(Tool::Room);
                if self.layout == Layout::Model {
                    self.layout = Layout::Split;
                }
            }
            if action_row(ui, "Floor", "Cut floor…").clicked() {
                self.begin_cutout(id);
            }
        }
    }

    fn finish_actions(&mut self, ui: &mut Ui, id: Id, part: SurfacePart, same: bool) -> bool {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 5.;
            self.saved_finishes(ui, id, part, same);
            let texture = ui.button(tr("Texture…"));
            accessibility::field(&texture, "Load texture…", false);
            texture.on_hover_text(tr("Load texture…")).clicked()
        })
        .inner
    }
}

fn opening_slider(ui: &mut Ui, open: &mut u8) {
    ui.horizontal(|ui| {
        ui.label(tr("Open by"));
        ui.spacing_mut().slider_width = (ui.available_width() - 66.).clamp(56., 115.);
        let slider = ui.add(egui::Slider::new(open, 0..=100).suffix(" %"));
        accessibility::field(&slider, "Open by", false);
    });
}

fn door_style(ui: &mut Ui, style: DoorStyle, same: bool) -> Option<DoorStyle> {
    let current = if same {
        style_label(style)
    } else {
        tr("Mixed")
    };
    let mut edit = None;
    ui.horizontal(|ui| {
        ui.label(tr("Type"));
        let popup = egui::ComboBox::from_id_salt("leaf-style")
            .width(ui.available_width())
            .selected_text(current)
            .truncate()
            .show_ui(ui, |ui| {
                for choice in [
                    DoorStyle::Hinged,
                    DoorStyle::Double,
                    DoorStyle::Sliding,
                    DoorStyle::Folding,
                ] {
                    if ui
                        .selectable_label(same && choice == style, style_label(choice))
                        .clicked()
                    {
                        edit = Some(choice);
                        ui.close();
                    }
                }
            });
        accessibility::choice(&popup.response, "Type", current);
    });
    edit
}

fn set_imported(o: &mut Opening, original: bool) {
    let rest = o.mount().and_then(|m| m.rest);
    let j = &mut o.joinery;
    j.original = original;
    if original {
        j.open = rest.unwrap_or(100);
        j.plan_open = None;
    } else if o.kind != OpeningKind::Door {
        *j = Joinery {
            price: j.price,
            ..Default::default()
        };
    } else if rest.is_none() {
        j.open = 100;
    }
}

fn style_label(style: DoorStyle) -> &'static str {
    tr(match style {
        DoorStyle::Hinged => "Hinged",
        DoorStyle::Double => "Double doors",
        DoorStyle::Sliding => "Sliding",
        DoorStyle::Folding => "Folding",
    })
}

fn joinery(ui: &mut Ui, o: &mut Opening, imp: bool, cache: &mut Samples) -> Option<MapChannel> {
    section(ui, "Joinery");
    let visible_columns = o.columns();
    let original = o
        .mount()
        .filter(|m| m.kind == o.kind)
        .map(|m| (m.rest, m.closed));
    if let Some((rest, closed)) = original {
        let mut original = o.joinery.original;
        if ui
            .checkbox(&mut original, tr("Use imported model"))
            .changed()
        {
            set_imported(o, original);
        }
        let j = &mut o.joinery;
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
    let j = &mut o.joinery;
    if o.kind == OpeningKind::Door && !j.original {
        if let Some(style) = door_style(ui, j.style, true) {
            j.style = style;
        }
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
        let mut separate = j.plan_open.is_some();
        if ui
            .checkbox(&mut separate, tr("Separate plan symbol"))
            .on_hover_text(tr("Keep the drawn angle while changing the opening in 3D."))
            .changed()
        {
            j.plan_open = separate.then_some(j.open);
        }
        if let Some(symbol) = &mut j.plan_open {
            ui.horizontal(|ui| {
                ui.label(tr("Plan opening"));
                ui.spacing_mut().slider_width = (ui.available_width() - 66.).clamp(56., 115.);
                let slider = ui.add(egui::Slider::new(symbol, 0..=100).suffix(" %"));
                accessibility::field(&slider, "Plan opening", false);
            });
        }
    }
    if !j.original && (o.kind == OpeningKind::Window || j.glazed) {
        let mut shown = visible_columns as u8;
        if count_input(ui, "Panes across", &mut shown, 1..=8) {
            j.columns = shown;
        }
        let mut auto = j.columns == 0;
        if ui.checkbox(&mut auto, tr("Automatic pane count")).changed() {
            j.columns = if auto { 0 } else { shown }
        }
        count_input(ui, "Panes high", &mut j.rows, 1..=8);
    }
    if !j.original && o.kind == OpeningKind::Window {
        let options = [
            (WindowSash::Fixed, "Fixed pane"),
            (WindowSash::Casement, "Casement"),
            (WindowSash::TiltTurn, "Tilt and turn"),
        ];
        ui.horizontal(|ui| {
            ui.label(tr("Window"));
            egui::ComboBox::from_id_salt("sash")
                .selected_text(tr(options.iter().find(|(k, _)| *k == j.sash).unwrap().1))
                .show_ui(ui, |ui| {
                    for (value, label) in options {
                        if ui.selectable_value(&mut j.sash, value, tr(label)).clicked()
                            && value == WindowSash::Fixed
                        {
                            j.right = false;
                        }
                    }
                });
        });
        if j.sash != WindowSash::Fixed {
            ui.checkbox(&mut j.right, tr("Hinge on the right"));
            ui.checkbox(&mut o.flip, tr("Opposite face"));
        }
        if o.height >= 100. {
            let mut fixed = j.fixed_lower > 0.;
            if ui.checkbox(&mut fixed, tr("Fixed lower pane")).changed() {
                j.fixed_lower = if fixed {
                    750_f64.min(o.height * 0.5)
                } else {
                    0.
                };
            }
            if fixed {
                value(
                    ui,
                    "Lower pane height",
                    &mut j.fixed_lower,
                    50.0..=o.height - 50.,
                    imp,
                );
            }
        }
    }
    if !j.original && o.kind != OpeningKind::Passage {
        let options = [
            (Shutter::None, "None"),
            (Shutter::Manual, "Manual"),
            (Shutter::Motorized, "Motorized"),
            (Shutter::Remote, "Remote control"),
        ];
        ui.horizontal(|ui| {
            ui.label(tr("Roller shutter"));
            egui::ComboBox::from_id_salt("roller-shutter")
                .selected_text(tr(options.iter().find(|(k, _)| *k == j.shutter).unwrap().1))
                .show_ui(ui, |ui| {
                    for (value, label) in options {
                        ui.selectable_value(&mut j.shutter, value, tr(label));
                    }
                });
        });
    }
    ui.menu_button(tr("Convert opening"), |ui| {
        for kind in [OpeningKind::Door, OpeningKind::Window, OpeningKind::Passage] {
            if kind != o.kind && ui.button(tr(&format!("{kind:?}"))).clicked() {
                o.convert(kind);
                ui.close();
            }
        }
    });
    section(ui, "Finish");
    let mut surface = o.finish.clone().unwrap_or_else(|| o.default_surface());
    let previous = surface.clone();
    let load = architectural_finish(ui, &mut surface, imp, cache);
    if previous != surface {
        o.finish = Some(surface)
    }
    if o.finish.is_some() && ui.button(tr("Restore original finish")).clicked() {
        o.finish = None
    }
    load
}
