//! Only expose controls whose meaning is shared by the whole selection.
//! Each edit carries the one value to set. Placement, identity, grouping
//! and object-specific geometry stay with the original objects.
use super::*;
mod openings;
mod surfaces;
use common::{
    Unit::{Length, Number},
    quantity,
};

#[derive(Debug)]
enum Change {
    Lock(bool),
    Name(String),
    Width(f64),
    Depth(f64),
    Height(f64),
    Elevation(f64),
    Angle(f64),
    Price(f64),
    Sections(u8),
    Power(u16),
    Light(Paint),
    Cut(bool),
    Walk(bool),
    Move(Point),
    Thickness(f64),
    StartHeight(f64),
    EndHeight(f64),
    Sill(f64),
    Ceiling(bool),
    ShowFloor(bool),
    Paint(SurfacePart, paint::Edit),
    Opening(openings::Edit),
    Rise(f64),
    Label(lettering::Edit),
}

impl Change {
    fn item(&self, item: &mut Item, scene: &Scene) -> Result<()> {
        match *self {
            Self::Lock(lock) => item.locked = lock,
            Self::Name(ref name) => item.name.clone_from(name),
            Self::Width(v) => item.width = v,
            Self::Depth(v) => item.depth = v,
            Self::Height(v) => item.height = v,
            Self::Elevation(v) => item.elevation = v,
            Self::Angle(v) => item.angle = v,
            Self::Price(v) => item.price = v,
            Self::Sections(n) => item.sections = n,
            Self::Power(power) => item.lamp.get_or_insert_with(Default::default).power = power,
            Self::Light(color) => item.lamp.get_or_insert_with(Default::default).color = color,
            Self::Cut(enabled) => set_cut(scene, item, enabled),
            Self::Walk(enabled) => {
                item.shaft
                    .as_mut()
                    .and_then(|s| s.treads.as_mut())
                    .ok_or("Select furniture first.")?
                    .enabled = enabled;
            }
            Self::Paint(SurfacePart::Main, edit) => edit.apply(&mut item.surface),
            _ => return Err("Select furniture first.".into()),
        }
        Ok(())
    }

    fn apply(&self, p: &mut Project, level: usize, ids: &[Id], scene: &Scene) -> Result<()> {
        if let Self::Move(delta) = *self {
            return p.move_selection(level, ids, delta);
        }
        let floor = &mut p.levels[level];
        let selected = selection_filter(ids);
        let mut count = 0;
        let locking = matches!(self, Self::Lock(_));
        let check = |layer: usize, hidden: bool, locked: bool| -> Result<()> {
            let layer = &floor.layers[layer];
            if layer.locked || layer.hidden || hidden || locked && !locking {
                return Err("Unlock and show this object and layer first".into());
            }
            Ok(())
        };
        for item in &mut floor.items {
            if selected(item.id) {
                check(1, item.hidden, item.locked)?;
                self.item(item, scene)?;
                count += 1;
            }
        }
        if count == ids.len() {
            return Ok(());
        }
        for wall in &mut floor.walls {
            if selected(wall.id) {
                check(0, wall.hidden, wall.locked)?;
                match *self {
                    Self::Lock(lock) => wall.locked = lock,
                    Self::Thickness(t) => wall.thickness = t,
                    Self::StartHeight(h) => wall.height = h,
                    Self::EndHeight(h) => wall.end_height = h,
                    Self::Paint(
                        part @ (SurfacePart::Main | SurfacePart::Left | SurfacePart::Right),
                        edit,
                    ) => {
                        wall_finishes::edit_wall(wall, &mut floor.rooms, part, |surface| {
                            edit.apply(surface)
                        });
                    }
                    _ => return Err("Select a wall first.".into()),
                }
                count += 1;
            }
            for opening in &mut wall.openings {
                if selected(opening.id) {
                    check(0, wall.hidden || opening.hidden, wall.locked)?;
                    match *self {
                        Self::Width(v) => opening.width = v,
                        Self::Height(v) => opening.height = v,
                        Self::Price(v) => opening.joinery.price = v,
                        Self::Sill(v) => opening.sill = v,
                        Self::Paint(SurfacePart::Main, edit) => edit.apply(opening.finish_mut()),
                        Self::Opening(edit) => edit.apply(opening),
                        _ => return Err("Unknown opening".into()),
                    }
                    count += 1;
                }
            }
        }
        for room in &mut floor.rooms {
            if selected(room.id) {
                check(0, room.hidden, false)?;
                match *self {
                    Self::Name(ref name) => room.name.clone_from(name),
                    Self::Ceiling(true) => {
                        room.ceiling
                            .get_or_insert_with(|| Surface::new(PLASTER, Finish::Matte));
                    }
                    Self::Ceiling(false) => room.ceiling = None,
                    Self::ShowFloor(v) => room.floor_hidden = !v,
                    Self::Paint(SurfacePart::Main, edit) => edit.apply(&mut room.surface),
                    Self::Paint(SurfacePart::Ceiling, edit) => edit.apply(
                        room.ceiling
                            .as_mut()
                            .ok_or("Enable a ceiling in this room first.")?,
                    ),
                    Self::Rise(rise) => room.slope = rise,
                    _ => return Err("Missing room".into()),
                }
                count += 1;
            }
        }
        if let Self::Label(edit) = self {
            for note in &mut floor.notes {
                if selected(note.id) && note.end.is_none() {
                    check(2, note.hidden, false)?;
                    edit.apply(&mut note.style);
                    count += 1;
                }
            }
        }
        if count != ids.len() {
            return Err("Unknown object".into());
        }
        if matches!(self, Self::Thickness(_)) {
            p.detect_rooms(level)?;
        }
        Ok(())
    }
}

fn name(
    ui: &mut Ui,
    label: &str,
    mut names: impl Iterator<Item = impl AsRef<str>>,
    changes: &mut Vec<Change>,
) {
    let Some(first) = names.next() else { return };
    let mixed = names.any(|s| s.as_ref() != first.as_ref());
    let mut name = if mixed {
        String::new()
    } else {
        first.as_ref().to_string()
    };
    let hint = if mixed {
        format!("{} · {}", tr(label), tr("Mixed"))
    } else {
        tr(label).into()
    };
    let field = ui.add(
        egui::TextEdit::singleline(&mut name)
            .desired_width(f32::INFINITY)
            .hint_text(RichText::new(hint).color(MUTED)),
    );
    accessibility::field(&field, label, false);
    if field.changed() {
        changes.push(Change::Name(name));
    }
}

fn furniture(ui: &mut Ui, items: &[&Item], imp: bool, changes: &mut Vec<Change>) {
    name(ui, "Furniture name", items.iter().map(|i| &i.name), changes);
    if let Some(lamps) = items
        .iter()
        .map(|i| i.lighting())
        .collect::<Option<Vec<_>>>()
    {
        if let Some(power) = quantity(
            ui,
            "Light",
            lamps.iter().map(|i| f64::from(i.power)),
            0.0..=300.,
            Number(" %"),
        ) {
            changes.push(Change::Power(power.round() as u16));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Light colour"));
            if let Some(color) = common::colour(ui, "Light colour", lamps.iter().map(|i| i.color)) {
                changes.push(Change::Light(color));
            }
        });
    }
    ui.separator();
    changes.extend(
        quantity(
            ui,
            "Width",
            items.iter().map(|i| i.width),
            1.0..=100_000.,
            Length(imp),
        )
        .map(Change::Width),
    );
    changes.extend(
        quantity(
            ui,
            "Depth",
            items.iter().map(|i| i.depth),
            1.0..=100_000.,
            Length(imp),
        )
        .map(Change::Depth),
    );
    changes.extend(
        quantity(
            ui,
            "Height",
            items.iter().map(|i| i.height),
            1.0..=50_000.,
            Length(imp),
        )
        .map(Change::Height),
    );
    if items.iter().all(|i| {
        i.cabinet().is_none()
            && matches!(
                i.kind.as_str(),
                "bookcase" | "wardrobe" | "dresser" | "console"
            )
    }) && let Some(n) = quantity(
        ui,
        "Sections",
        items.iter().map(|i| f64::from(i.sections)),
        1.0..=20.,
        Number(""),
    ) {
        changes.push(Change::Sections(n.round() as u8));
    }
    ui.separator();
    let (a, b) = bounds(items.iter().flat_map(|i| i.points())).unwrap();
    let centre = (a + b) * 0.5;
    let mut to = centre;
    value(ui, "Centre X", &mut to.x, -1e6..=1e6, imp);
    value(ui, "Centre Y", &mut to.y, -1e6..=1e6, imp);
    if to != centre {
        changes.push(Change::Move(to - centre));
    }
    changes.extend(
        quantity(
            ui,
            "Elevation",
            items.iter().map(|i| i.elevation),
            0.0..=50_000.,
            Length(imp),
        )
        .map(Change::Elevation),
    );
    changes.extend(
        quantity(
            ui,
            "Angle",
            items.iter().map(|i| i.angle),
            -360.0..=360.,
            Number("°"),
        )
        .map(Change::Angle),
    );
    changes.extend(
        quantity(
            ui,
            "Price",
            items.iter().map(|i| i.price),
            0.0..=1e9,
            Number(" €"),
        )
        .map(Change::Price),
    );
    if items
        .iter()
        .all(|i| i.shaft.is_some() || i.model.is_some() || i.kind == "block")
    {
        changes.extend(
            common::check(
                ui,
                "Cut floors above",
                items
                    .iter()
                    .map(|i| i.shaft.as_ref().is_some_and(|s| s.enabled)),
                false,
            )
            .map(Change::Cut),
        );
        if let Some(scans) = items
            .iter()
            .map(|i| i.shaft.as_ref()?.treads.as_ref())
            .collect::<Option<Vec<_>>>()
        {
            changes.extend(
                common::check(ui, "Walk on treads", scans.iter().map(|s| s.enabled), false)
                    .map(Change::Walk),
            );
        }
    }
}

impl Editor {
    pub(super) fn batch_properties(&mut self, ui: &mut Ui) {
        let n = self.selection.len();
        if object_heading(ui, locale::with_value("{value} selected", n)) {
            self.hide_selection();
            return;
        }

        let p = self
            .draft
            .as_ref()
            .unwrap_or_else(|| self.history.project());
        let level = self.level;
        let l = &p.levels[level];
        let imp = p.imperial;
        let selected = selection_filter(&self.selection);
        let items: Vec<_> = l.items.iter().filter(|i| selected(i.id)).collect();
        let walls: Vec<_> = l.walls.iter().filter(|w| selected(w.id)).collect();
        let rooms: Vec<_> = l.rooms.iter().filter(|r| selected(r.id)).collect();
        let openings: Vec<_> = l
            .walls
            .iter()
            .flat_map(|w| w.openings.iter().map(move |o| (w, o)))
            .filter(|(_, o)| selected(o.id))
            .collect();
        let notes = n - (items.len() + walls.len() + rooms.len() + openings.len());
        let all_items = items.len() == n;
        let locked_layer = [items.len() + notes != n, !items.is_empty(), notes > 0]
            .iter()
            .zip(&l.layers)
            .any(|(used, layer)| *used && (layer.hidden || layer.locked));
        let locks = || {
            items
                .iter()
                .map(|i| i.locked)
                .chain(walls.iter().map(|w| w.locked))
        };
        let any_locked = locks().any(|locked| locked) || openings.iter().any(|(w, _)| w.locked);
        let editable = !locked_layer && !any_locked;
        let mut changes = vec![];
        let mut grouping = None;
        let mut alignment = None;
        let mut load = None;
        let mut lock = None;
        let tint_only = items.iter().any(|i| i.kind.starts_with("photo-"));
        let mut shared_surface = false;
        let mut same_finish = false;
        let mut part = SurfacePart::Main;
        if all_items {
            ui.add_enabled_ui(editable, |ui| {
                let size = vec2(
                    (ui.available_width() - ui.spacing().item_spacing.x) * 0.5,
                    29.,
                );
                ui.horizontal(|ui| {
                    if ui.add_sized(size, egui::Button::new(tr("Group"))).clicked() {
                        grouping = Some(true);
                    }
                    ui.add_enabled_ui(items.iter().any(|i| i.group.is_some()), |ui| {
                        if ui
                            .add_sized(size, egui::Button::new(tr("Ungroup")))
                            .clicked()
                        {
                            grouping = Some(false);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    for (label, column) in [("Align X", true), ("Align Y", false)] {
                        if ui.add_sized(size, egui::Button::new(tr(label))).clicked() {
                            alignment = Some(column);
                        }
                    }
                });
            });
        }
        if locked_layer {
            note_box(
                ui,
                "This layer is locked or hidden. Open Project to change it.",
            );
        } else if items.len() + walls.len() == n {
            lock = common::check(
                ui,
                "Lock position and finish",
                locks(),
                ui.input(|i| i.key_pressed(Key::F7)),
            );
            if any_locked && !locks().all(|v| v) && ui.small_button(tr("Unlock all")).clicked() {
                lock = Some(false);
            }
        } else if any_locked {
            note_box(ui, "Unlock and show this object and layer first");
        }
        ui.add_enabled_ui(editable, |ui| {
            if all_items {
                furniture(ui, &items, imp, &mut changes);
            } else if walls.len() == n {
                changes.extend(
                    quantity(
                        ui,
                        "Thickness",
                        walls.iter().map(|w| w.thickness),
                        5.0..=5000.,
                        Length(imp),
                    )
                    .map(Change::Thickness),
                );
                changes.extend(
                    quantity(
                        ui,
                        "Start height",
                        walls.iter().map(|w| w.height),
                        0.0..=50_000.,
                        Length(imp),
                    )
                    .map(Change::StartHeight),
                );
                changes.extend(
                    quantity(
                        ui,
                        "End height",
                        walls.iter().map(|w| w.end_height),
                        0.0..=50_000.,
                        Length(imp),
                    )
                    .map(Change::EndHeight),
                );
            } else if rooms.len() == n {
                name(ui, "Room name", rooms.iter().map(|r| &r.name), &mut changes);
                changes.extend(
                    common::check(
                        ui,
                        "Show ceiling on visits",
                        rooms.iter().map(|r| r.ceiling.is_some()),
                        false,
                    )
                    .map(Change::Ceiling),
                );
                changes.extend(
                    common::check(
                        ui,
                        "Show floor",
                        rooms.iter().map(|r| !r.floor_hidden),
                        false,
                    )
                    .map(Change::ShowFloor),
                );
                if rooms.iter().all(|r| r.ceiling.is_some()) {
                    changes.extend(
                        quantity(
                            ui,
                            "Ceiling rise",
                            rooms.iter().map(|r| r.slope),
                            -2000.0..=10000.,
                            Length(imp),
                        )
                        .map(Change::Rise),
                    );
                }
            } else if openings.len() == n {
                let max_width = openings.iter().map(|(w, _)| w.length()).fold(1e6, f64::min);
                changes.extend(
                    quantity(
                        ui,
                        "Width",
                        openings.iter().map(|(_, o)| o.width),
                        10.0..=max_width,
                        Length(imp),
                    )
                    .map(Change::Width),
                );
                changes.extend(
                    quantity(
                        ui,
                        "Height",
                        openings.iter().map(|(_, o)| o.height),
                        10.0..=50_000.,
                        Length(imp),
                    )
                    .map(Change::Height),
                );
                changes.extend(
                    quantity(
                        ui,
                        "Sill",
                        openings.iter().map(|(_, o)| o.sill),
                        0.0..=50_000.,
                        Length(imp),
                    )
                    .map(Change::Sill),
                );
                changes.extend(
                    quantity(
                        ui,
                        "Price",
                        openings.iter().map(|(_, o)| o.joinery.price),
                        0.0..=1e9,
                        Number(" €"),
                    )
                    .map(Change::Price),
                );
                changes.extend(openings::controls(ui, &openings).map(Change::Opening));
            }
            if notes == n {
                let styles: Vec<_> = l
                    .notes
                    .iter()
                    .filter(|note| selected(note.id) && note.end.is_none())
                    .map(|note| &note.style)
                    .collect();
                if styles.len() == n {
                    changes.extend(
                        lettering::controls(ui, &styles)
                            .into_iter()
                            .map(Change::Label),
                    );
                }
            }
            if notes == 0 {
                part = surfaces::target(
                    ui,
                    &mut self.tools.finish_part,
                    walls.len() == n,
                    rooms.len() == n && rooms.iter().all(|r| r.ceiling.is_some()),
                );
                let frames: Vec<_> = openings
                    .iter()
                    .map(|(_, o)| o.finish.clone().unwrap_or_else(|| o.default_surface()))
                    .collect();
                let mut surfaces: Vec<_> = items
                    .iter()
                    .map(|i| &i.surface)
                    .chain(rooms.iter().map(|r| {
                        if part == SurfacePart::Ceiling {
                            r.ceiling.as_ref().unwrap()
                        } else {
                            &r.surface
                        }
                    }))
                    .chain(&frames)
                    .collect();
                for wall in &walls {
                    wall_finishes::wall_faces(wall, &l.rooms, part, &mut surfaces);
                }
                shared_surface = !tint_only;
                same_finish = surfaces.iter().all(|s| *s == surfaces[0]);
                let paint = |edit| Change::Paint(part, edit);
                changes.extend(paint::picker(ui, &surfaces, &mut self.cache, tint_only).map(paint));
                if shared_surface {
                    let mapped = items
                        .iter()
                        .all(|i| i.model.is_none() || i.surface.repeat.is_some());
                    let (edit, channel) = paint::settings(ui, &surfaces, mapped);
                    changes.extend(edit.map(paint));
                    if items.is_empty() {
                        changes.extend(surfaces::tile_size(ui, &surfaces, imp).map(paint));
                    }
                    load = channel;
                }
            }
        });
        changes.extend(lock.map(Change::Lock));
        drop(selected);
        if !changes.is_empty() {
            let ids = self.selection.clone();
            let field = match &changes[0] {
                Change::Paint(part, edit) => {
                    let axis = match edit {
                        paint::Edit::Repeat(i, _) | paint::Edit::Offset(i, _) => *i,
                        _ => 0,
                    };
                    format!("paint-{part:?}-{:?}-{axis}", std::mem::discriminant(edit))
                }
                Change::Opening(edit) => format!("opening-{:?}", std::mem::discriminant(edit)),
                Change::Label(edit) => format!("label-{:?}", std::mem::discriminant(edit)),
                change => format!("batch-{:?}", std::mem::discriminant(change)),
            };
            self.modified_field(ui, "Edit selection", &field, move |p, scene| {
                for change in changes {
                    change.apply(p, level, &ids, scene)?;
                }
                Ok(())
            });
        } else if let Some(join) = grouping {
            self.group(join);
        } else if let Some(column) = alignment {
            let ids = self.selection.clone();
            self.change("Align", |p| p.align(level, &ids, column));
        }
        if shared_surface && editable {
            let first = self.selection[0];
            self.saved_finishes(ui, first, part, same_finish);
            if ui.button(tr("Load texture…")).clicked() {
                load = Some(MapChannel::Colour);
            }
            if let Some(channel) = load {
                self.file(FileOp::Texture(part, channel));
            }
        }
        if all_items && ui.button(tr("Save to custom library")).clicked() {
            let ids = self.selection.clone();
            if self
                .change("Save furnishing", move |p| {
                    for id in ids {
                        let item = p.levels[level]
                            .item(id)
                            .ok_or("Select furniture first.")?
                            .clone();
                        p.remember(&item)?;
                    }
                    Ok(())
                })
                .is_some()
            {
                self.message("Saved to Library → Custom.");
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Copy")).clicked() {
                self.copy();
            }
            if ui.button(tr("Duplicate")).clicked() {
                self.duplicate();
            }
            let (label, degrees) = if all_items {
                ("Rotate 90°", 90.)
            } else {
                ("Rotate 15°", 15.)
            };
            if ui
                .add_enabled(editable, egui::Button::new(tr(label)))
                .clicked()
            {
                self.rotate(degrees);
            }
        });
        if ui
            .add_enabled(
                editable,
                egui::Button::new(RichText::new(tr("Delete selection")).color(RED)),
            )
            .clicked()
        {
            self.remove_selection();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paint::Edit::*;

    fn apply(editor: &mut Editor, change: Change) -> Result<()> {
        let level = editor.level;
        editor.history.change("Edit selection", |p| {
            change.apply(p, level, &editor.selection, &editor.scene)
        })
    }

    fn furniture_editor() -> Editor {
        let mut p = Project::blank();
        let a = p.add_item(0, "sofa", pt(1300., 1600.)).unwrap();
        let b = p.add_item(0, "coffee", pt(2200., 3000.)).unwrap();
        p.add_item(0, "lamp", pt(400., 400.)).unwrap();
        p.group(0, &[a, b], true).unwrap();
        p.levels[0].items[1].angle = 37.;
        p.levels[0].items[1].surface.mapping = Some(TextureMapping {
            angle: 16.,
            offset: [0.35, 0.7],
            scale: 2.,
        });
        p.levels[0].items[1].surface.optics = Some(Optics::new(0.7, 0.4));
        let mut editor = Editor::from_project(p, None);
        editor.select(Some(a), false);
        assert_eq!(editor.selection, [a, b]);
        editor
    }

    #[test]
    fn multiple_labels_share_font_edits_without_copying_other_attributes_or_changing_dimensions() {
        use lettering::Edit as Label;
        let mut p = Project::blank();
        let mut ids = Vec::new();
        for (x, text, end) in [
            (0., "Table", None),
            (600., "Desk", None),
            (500., "", Some(pt(1000., 0.))),
        ] {
            let style = if x == 0. {
                LabelStyle {
                    background: None,
                    size: 23,
                    italic: true,
                    angle: -45.,
                    ..Default::default()
                }
            } else {
                LabelStyle::default()
            };
            ids.push(
                Command::Note {
                    text: text.into(),
                    at: pt(x, 0.),
                    style,
                    end,
                }
                .apply(&mut p, 0)
                .unwrap()
                .unwrap(),
            );
        }
        let mut e = Editor::from_project(p, None);
        let before = e.floor().notes.clone();
        let mut expected = before.clone();
        e.selection = ids[..2].to_vec();
        let family = LabelFont::System("DejaVu Serif".into());
        apply(&mut e, Change::Label(Label::Font(family.clone()))).unwrap();
        for note in &mut expected[..2] {
            note.style.font = family.clone();
        }
        assert_eq!(e.floor().notes, expected);
        e.history.undo();
        assert_eq!(e.floor().notes, before);
        e.history.redo();
        assert_eq!(e.floor().notes, expected);
        for change in [
            Label::Size(23),
            Label::Bold(false),
            Label::Italic(true),
            Label::Underline(true),
            Label::Colour([42, 34, 111]),
            Label::Opaque(true),
            Label::Fill([194, 237, 232]),
            Label::Align(LabelAlign::Left),
            Label::Angle(-45.),
        ] {
            apply(&mut e, Change::Label(change)).unwrap();
        }
        for note in &mut expected[..2] {
            note.style = LabelStyle {
                font: family.clone(),
                size: 23,
                bold: false,
                italic: true,
                underline: true,
                color: [42, 34, 111],
                background: Some([194, 237, 232]),
                align: LabelAlign::Left,
                angle: -45.,
            };
        }
        assert_eq!(e.floor().notes, expected);
        e.selection = ids;
        assert!(apply(&mut e, Change::Label(Label::Reset)).is_err());
        assert_eq!(e.floor().notes, expected);
        e.selection.pop();
        e.change("Lock layer", |p| {
            p.levels[0].layers[2].locked = true;
            Ok(())
        });
        assert!(apply(&mut e, Change::Label(Label::Reset)).is_err());
        assert_eq!(e.floor().notes, expected);
    }

    #[test]
    fn only_the_property_chosen_changes_across_different_items() {
        let mut e = furniture_editor();
        let original = e.floor().items.clone();
        let mut expected = original.clone();
        apply(&mut e, Change::Width(original[0].width)).unwrap();
        expected[1].width = original[0].width;
        assert_eq!(e.floor().items, expected);
        e.history.undo();
        assert_eq!(e.floor().items, original);
        e.history.redo();
        assert_eq!(e.floor().items, expected);
        for change in [
            Change::Depth(505.),
            Change::Height(710.),
            Change::Price(305.25),
            Change::Elevation(170.),
            Change::Angle(90.),
            Change::Name("Library set".into()),
            Change::Move(pt(100., 50.)),
            Change::Paint(SurfacePart::Main, Colour([10, 240, 54])),
            Change::Paint(SurfacePart::Main, Offset(0, 0.1)),
            Change::Paint(SurfacePart::Main, Roughness(0.8)),
        ] {
            apply(&mut e, change).unwrap();
        }
        for item in &mut expected[..2] {
            item.depth = 505.;
            item.height = 710.;
            item.price = 305.25;
            item.elevation = 170.;
            item.angle = 90.;
            item.name = "Library set".into();
            item.pos += pt(100., 50.);
            item.surface.color = [10, 240, 54];
            item.surface
                .mapping
                .get_or_insert_with(Default::default)
                .offset[0] = 0.1;
            item.surface.optics = Some(Optics::new(0.8, item.surface.metallic()));
        }
        assert_eq!(e.floor().items, expected);
        apply(
            &mut e,
            Change::Paint(SurfacePart::Main, Finish(home_model::Finish::Oak)),
        )
        .unwrap();
        for item in &mut expected[..2] {
            item.surface = Surface::new([10, 240, 54], home_model::Finish::Oak);
        }
        assert_eq!(e.floor().items, expected);
    }

    #[test]
    fn mixed_locks_layers_and_invalid_input_cannot_change_only_the_first_piece() {
        let mut e = furniture_editor();
        e.history
            .change("lock the second", |p| {
                p.levels[0].items[1].locked = true;
                Ok(())
            })
            .unwrap();
        let before = e.project().clone();
        assert!(apply(&mut e, Change::Paint(SurfacePart::Main, Colour([8, 1, 7]))).is_err());
        assert_eq!(e.project(), &before);
        apply(&mut e, Change::Lock(true)).unwrap();
        assert!(e.floor().items[..2].iter().all(|i| i.locked));
        assert!(!e.floor().items[2].locked);
        e.history.undo();
        assert_eq!(e.project(), &before);
        apply(&mut e, Change::Lock(false)).unwrap();
        let unlocked = e.project().clone();
        assert!(e.floor().items.iter().all(|i| !i.locked));
        assert!(apply(&mut e, Change::Height(1e8)).is_err());
        assert_eq!(e.project(), &unlocked);
        e.history
            .change("lock layer", |p| {
                p.levels[0].layers[1].locked = true;
                Ok(())
            })
            .unwrap();
        assert!(apply(&mut e, Change::Lock(true)).is_err());
        assert!(e.floor().items.iter().all(|i| !i.locked));
    }

    #[test]
    fn lights_keep_their_own_power_colour_and_models() {
        let mut p = Project::blank();
        let a = p.add_item(0, "lamp", Point::ZERO).unwrap();
        let b = p.add_item(0, "pendant", pt(1000., 0.)).unwrap();
        p.levels[0].items[1].lamp = Some(LampSettings {
            power: 120,
            color: [1, 2, 3],
        });
        let mut e = Editor::from_project(p, None);
        e.selection = vec![a, b];
        apply(&mut e, Change::Power(75)).unwrap();
        assert_eq!(e.floor().items[1].lighting().unwrap().color, [1, 2, 3]);
        assert_ne!(e.floor().items[0].lighting().unwrap().color, [1, 2, 3]);
        apply(&mut e, Change::Light([30, 140, 75])).unwrap();
        for item in &e.floor().items {
            assert_eq!(
                item.lighting(),
                Some(LampSettings {
                    power: 75,
                    color: [30, 140, 75]
                })
            );
        }
    }

    #[test]
    fn wall_side_edits_preserve_the_other_side_and_each_room_override() {
        let mut p = Project::prototype();
        let floor = &mut p.levels[0];
        let wall = floor.walls[6].id;
        let other = floor.walls[1].id;
        let right = Surface::new([2, 4, 6], home_model::Finish::Oak);
        floor.walls[6].right = Some(right.clone());
        for room in &mut floor.rooms {
            room.wall_finishes
                .insert(wall, Surface::new([7, 8, 9], home_model::Finish::Gloss));
        }
        let mut e = Editor::from_project(p, None);
        e.selection = vec![wall, other];
        let before = e.floor().clone();
        let color = [99, 101, 193];
        apply(&mut e, Change::Paint(SurfacePart::Left, Colour(color))).unwrap();
        for id in &e.selection {
            let w = e.floor().wall(*id).unwrap();
            let original = before.wall(*id).unwrap();
            assert_eq!(w.face(WallSide::Left).color, color);
            assert_eq!(w.surface, original.surface);
            assert_eq!(w.right, original.right);
        }
        for r in &e.floor().rooms {
            let w = e.floor().wall(wall).unwrap();
            let updated = w.room_side(r) == WallSide::Left;
            assert_eq!(
                r.wall_finishes[&wall].color,
                if updated { color } else { [7, 8, 9] }
            );
            assert_eq!(r.wall_finishes[&wall].finish, home_model::Finish::Gloss);
        }
        assert!(e.history.undo());
        assert_eq!(e.floor(), &before);
    }

    #[test]
    fn ceiling_edits_change_only_the_chosen_component_and_reject_missing_ceilings() {
        let mut p = Project::prototype();
        let mut ids = Vec::new();
        for (i, room) in p.levels[0].rooms.iter_mut().enumerate() {
            ids.push(room.id);
            let mut surface = Surface::new([20, 40, 60], home_model::Finish::Oak);
            surface.repeat = Some([500., 700. + i as f32 * 100.]);
            room.ceiling = Some(surface);
        }
        let mut e = Editor::from_project(p, None);
        e.selection = ids;
        let before = e.floor().rooms.clone();
        apply(&mut e, Change::Rise(120.)).unwrap();
        apply(&mut e, Change::Paint(SurfacePart::Ceiling, Repeat(0, 960.))).unwrap();
        for (now, old) in e.floor().rooms.iter().zip(&before) {
            assert_eq!(now.surface, old.surface);
            assert_eq!(now.slope, 120.);
            let mut expected = old.ceiling.clone().unwrap();
            expected.repeat.as_mut().unwrap()[0] = 960.;
            assert_eq!(now.ceiling.as_ref(), Some(&expected));
        }
        e.change("Remove ceiling", |p| {
            p.levels[0].rooms[1].ceiling = None;
            Ok(())
        });
        let before = e.floor().clone();
        assert!(
            apply(
                &mut e,
                Change::Paint(SurfacePart::Ceiling, Colour([1, 2, 3]))
            )
            .is_err()
        );
        assert_eq!(e.floor(), &before);
    }

    #[test]
    fn opening_edits_preserve_per_window_automatic_columns_and_each_lintel() {
        use openings::Edit as Fitting;
        let mut p = Project::prototype();
        let a = p.id();
        let b = p.id();
        for (i, id) in [a, b].into_iter().enumerate() {
            let mut o = Opening::new(id, OpeningKind::Window, 1600.);
            o.width = if i == 0 { 800. } else { 1450. };
            o.sill += i as f64 * 70.;
            p.levels[0].walls[i].openings.push(o);
        }
        let mut e = Editor::from_project(p, None);
        e.selection = vec![a, b];
        let original = e.floor().clone();
        apply(&mut e, Change::Opening(Fitting::Auto(false))).unwrap();
        assert_eq!(e.floor().opening(a).unwrap().1.joinery.columns, 1);
        assert_eq!(e.floor().opening(b).unwrap().1.joinery.columns, 2);
        apply(&mut e, Change::Opening(Fitting::Across(3))).unwrap();
        apply(&mut e, Change::Opening(Fitting::Rows(2))).unwrap();
        for id in [a, b] {
            let (_, o) = e.floor().opening(id).unwrap();
            assert_eq!((o.columns(), o.joinery.rows), (3, 2));
        }
        for edit in [
            Fitting::Convert(OpeningKind::Door),
            Fitting::Style(DoorStyle::Sliding),
            Fitting::Right(true),
            Fitting::Open(42),
        ] {
            apply(&mut e, Change::Opening(edit)).unwrap();
        }
        for id in [a, b] {
            let (_, before) = original.opening(id).unwrap();
            let (_, o) = e.floor().opening(id).unwrap();
            assert_eq!(o.width, before.width);
            assert_eq!(o.height, before.sill + before.height);
            assert_eq!(
                (o.kind, o.joinery.style, o.joinery.right, o.joinery.open),
                (OpeningKind::Door, DoorStyle::Sliding, true, 42)
            );
        }
        e.change("Lock a wall", |p| {
            p.levels[0].walls[1].locked = true;
            Ok(())
        });
        let before = e.floor().clone();
        assert!(apply(&mut e, Change::Opening(Fitting::Open(90))).is_err());
        assert_eq!(e.floor(), &before);
    }

    #[test]
    fn painting_a_mixed_selection_preserves_wall_sides_opening_and_room_finishes() {
        let mut p = Project::prototype();
        let id = p.add_item(0, "sofa", pt(2000., 1000.)).unwrap();
        let level = &mut p.levels[0];
        let room = level.rooms[0].id;
        let door = level.walls[6].openings[0].id;
        let wall = level.walls[6].id;
        level.walls[6].left = Some(Surface::new([3, 5, 1], home_model::Finish::Linen));
        level.rooms[0]
            .wall_finishes
            .insert(wall, Surface::new([10, 2, 2], home_model::Finish::Gloss));
        let mut e = Editor::from_project(p, None);
        e.selection = vec![id, room, door, wall];
        let color = [99, 100, 103];
        apply(&mut e, Change::Paint(SurfacePart::Main, Colour(color))).unwrap();
        for id in &e.selection {
            assert_eq!(e.floor().finish_at(*id, None).unwrap().color, color);
        }
        assert_eq!(
            e.floor().rooms[0].wall_finishes[&wall],
            Surface::new(color, home_model::Finish::Gloss)
        );
        assert_eq!(
            e.floor().walls[6].left,
            Some(Surface::new(color, home_model::Finish::Linen))
        );
        assert_ne!(e.floor().rooms[1].surface.color, color);
        e.selection = vec![wall, e.floor().walls[0].id];
        apply(&mut e, Change::Thickness(160.)).unwrap();
        for id in &e.selection {
            assert_eq!(e.floor().wall(*id).unwrap().thickness, 160.);
        }
    }
}
