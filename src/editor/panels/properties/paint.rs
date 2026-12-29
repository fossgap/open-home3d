//! Collect the property that was set, never a copy of the first surface.
//! For example a colour change must preserve each object's own maps and grain.
use super::*;
use common::{Unit::Number, quantity};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Edit {
    Finish(Finish),
    Colour(Paint),
    Roughness(f32),
    Metallic(f32),
    Angle(f32),
    Offset(usize, f32),
    Repeat(usize, f32),
    Piece(usize, f64),
    ForgetProduct,
    Reset,
    Remove(MapChannel),
}
impl Edit {
    pub fn apply(self, s: &mut Surface) {
        match self {
            Self::Finish(finish) => *s = Surface::new(s.representative_color(), finish),
            Self::Colour(color) => {
                if color != s.color
                    && let Some(product) = s.product.as_mut()
                    && product.sample.is_some()
                {
                    product.provisional = true;
                }
                s.color = color;
            }
            Self::Roughness(v) => s.optics = Some(Optics::new(v, s.metallic())),
            Self::Metallic(v) => s.optics = Some(Optics::new(s.roughness(), v)),
            Self::Angle(_) | Self::Offset(_, _) => {
                let mut m = s.mapping.unwrap_or_default();
                if let Self::Angle(v) = self {
                    m.angle = v;
                } else if let Self::Offset(axis, v) = self {
                    m.offset[axis] = v;
                }
                s.mapping = (m != TextureMapping::default()).then_some(m);
            }
            Self::Repeat(axis, value) => s.repeat.get_or_insert([1000.; 2])[axis] = value,
            Self::Piece(axis, value) => {
                if let Some(mut size) = s.piece_size() {
                    size[axis] = value;
                    if s.set_piece_size(size).is_ok()
                        && let Some(product) = &mut s.product
                    {
                        product.provisional = true;
                    }
                }
            }
            Self::ForgetProduct => s.product = None,
            Self::Reset => {
                s.optics = None;
                s.mapping = None;
            }
            Self::Remove(channel) => remove_map(s, channel),
        }
    }
}

pub(super) fn wall_target<'a>(
    ui: &mut Ui,
    current: &mut SurfacePart,
    rooms: impl Iterator<Item = (Id, &'a str)>,
) -> SurfacePart {
    use SurfacePart::{Left, Main, Right, Room};
    section(ui, "Wall finish");
    let mut choices = vec![
        (Main, tr("Both sides").to_owned()),
        (Left, tr("Left side").to_owned()),
        (Right, tr("Right side").to_owned()),
    ];
    choices.extend(rooms.map(|(id, name)| (Room(id), format!("{} · {name}  #{id}", tr("Room")))));
    let (active, label) = choices
        .iter()
        .find(|(part, _)| part == current)
        .unwrap_or(&choices[0]);
    *current = *active;
    let popup = egui::ComboBox::from_id_salt("wall-side")
        .width(ui.available_width())
        .selected_text(label)
        .truncate()
        .show_ui(ui, |ui| {
            ui.set_max_width(320.);
            for (part, name) in &choices {
                if ui.selectable_value(current, *part, name).clicked() {
                    ui.close();
                }
            }
        });
    accessibility::choice(&popup.response, "Wall side", label);
    popup.response.on_hover_text(label);
    if matches!(*current, Left | Right) {
        ui.label(sub("Looking from start to end."));
    }
    *current
}

pub(super) fn room_target(ui: &mut Ui, current: &mut SurfacePart, ceiling: bool) -> SurfacePart {
    use SurfacePart::{Ceiling, Main};
    section(ui, "Finish");
    if !ceiling {
        *current = Main;
        return Main;
    }
    if *current != Ceiling {
        *current = Main;
    }
    ui.horizontal(|ui| {
        let w = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
        for (part, label) in [(Main, "Floor"), (Ceiling, "Ceiling")] {
            if ui
                .add_sized(
                    vec2(w, 29.),
                    egui::Button::selectable(*current == part, tr(label)),
                )
                .clicked()
            {
                *current = part;
            }
        }
    });
    *current
}

pub(super) fn picker(
    ui: &mut Ui,
    surfaces: &[&Surface],
    cache: &mut Samples,
    tint_only: bool,
) -> Option<Edit> {
    let s = surfaces[0];
    let mixed = surfaces.iter().any(|other| {
        other.finish != s.finish || other.texture != s.texture || other.maps != s.maps
    });
    let same_color = surfaces.iter().all(|other| other.color == s.color);
    let mut edit = None;
    if let Some(product) = &s.product
        && surfaces.iter().all(|other| other.product == s.product)
    {
        ui.add(egui::Label::new(egui::RichText::new(&product.name).strong()).wrap());
        if let Some(measurement) = &product.sample {
            ui.horizontal_wrapped(|ui| {
                let [r, g, b] = measurement.rgb;
                let (patch, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
                ui.painter().rect_filled(patch, 3, rgb(measurement.rgb));
                ui.label(sub(format!(
                    "{} · #{r:02X}{g:02X}{b:02X}",
                    tr("Sampled colour")
                )));
                if let Some(label) = &measurement.label {
                    ui.label(sub(label));
                }
                if let Some(page) = measurement.page {
                    ui.label(sub(format!("{} {page}", tr("Page"))));
                }
                if let Some(url) = &measurement.source
                    && Some(url) != product.source.as_ref()
                    && ui
                        .small_button(tr("Copy sample link"))
                        .on_hover_text(url)
                        .clicked()
                {
                    ui.ctx().copy_text(url.clone());
                }
            });
        } else {
            ui.label(sub("Estimated appearance"));
        }
        ui.horizontal_wrapped(|ui| {
            if product.provisional {
                ui.label(sub("Provisional"));
            }
            if let Some(mm) = product.thickness_mm {
                ui.label(sub(format!("{} · {mm} mm", tr("Thickness"))));
            }
            if let Some(url) = &product.source
                && ui
                    .small_button(tr("Copy product link"))
                    .on_hover_text(url)
                    .clicked()
            {
                ui.ctx().copy_text(url.clone());
            }
            if ui.small_button(tr("Clear reference")).clicked() {
                edit = Some(Edit::ForgetProduct);
            }
        });
    }
    ui.horizontal(|ui| {
        if tint_only {
            ui.label(tr("Tint"));
        } else {
            let current = tr(if mixed {
                "Mixed"
            } else if s.texture.is_some() {
                "Custom texture"
            } else {
                s.finish.label()
            });
            let popup = egui::ComboBox::from_id_salt("finish")
                .width(
                    ui.available_width()
                        - ui.spacing().interact_size.x
                        - ui.spacing().item_spacing.x,
                )
                .selected_text(current)
                .truncate()
                .show_ui(ui, |ui| {
                    ui.set_min_width(162.);
                    for entry in Finish::ALL {
                        ui.horizontal(|ui| {
                            let (r, response) =
                                ui.allocate_exact_size(vec2(38., 25.), Sense::click());
                            sample(ui, cache, r, entry, s.color);
                            if ui
                                .selectable_label(
                                    !mixed
                                        && s.finish == entry
                                        && s.texture.is_none()
                                        && s.maps.is_none(),
                                    tr(entry.label()),
                                )
                                .clicked()
                                || response.clicked()
                            {
                                edit = Some(Edit::Finish(entry));
                                ui.close();
                            }
                        });
                    }
                });
            accessibility::choice(&popup.response, "Material", current);
            popup
                .response
                .on_hover_text(format!("{} · {current}", tr("Material")));
        }
        if let Some(color) = common::colour(ui, "Tint", surfaces.iter().map(|s| s.color)) {
            edit = Some(Edit::Colour(color));
        }
    });
    let side = (ui.available_width() - 35.) / 8.;
    for row in PALETTE.chunks(8) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            for (name, c) in row {
                let (r, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
                ui.painter().rect_filled(r, 4, rgb(*c));
                let selected = same_color && s.color == *c;
                if selected {
                    let [red, green, blue] = c.map(u32::from);
                    let contrast = if 299 * red + 587 * green + 114 * blue > 149000 {
                        NAVY
                    } else {
                        WHITE
                    };
                    icon(ui.painter(), r.shrink(2.), "Check", contrast);
                }
                if response.hovered() || response.has_focus() || selected {
                    outline(ui.painter(), r.expand(1.5), 5, Stroke::new(1.8_f32, BLUE))
                }
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        ui.is_enabled(),
                        selected,
                        tr(name),
                    )
                });
                if response
                    .on_hover_text(tr(name))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    edit = Some(Edit::Colour(*c));
                }
            }
        });
    }
    edit
}

pub(super) fn measured(s: &Surface) -> bool {
    s.is_plank_floor() || s.product.is_some() && s.piece_size().is_some()
}

pub(super) fn piece_size(ui: &mut Ui, surfaces: &[&Surface], imp: bool) -> Option<Edit> {
    let boards = surfaces[0].is_plank_floor();
    let mut edit = None;
    let labels = if boards {
        ["Plank length", "Plank width"]
    } else {
        ["Piece width", "Piece height"]
    };
    for (axis, label) in labels.into_iter().enumerate() {
        let axis_limit = surfaces
            .iter()
            .map(|s| {
                let [x, y] = s.finish.tiles().unwrap_or([1, 8]);
                100_000. / f64::from([x, y][axis])
            })
            .fold(100_000., f64::min);
        if let Some(value) = quantity(
            ui,
            label,
            surfaces
                .iter()
                .filter_map(|s| s.piece_size().map(|p| p[axis])),
            1.0..=axis_limit,
            common::Unit::Length(imp),
        ) {
            edit = Some(Edit::Piece(axis, value));
        }
    }
    edit
}

pub(super) fn settings(
    ui: &mut Ui,
    surfaces: &[&Surface],
    allow_mapping: bool,
) -> (Option<Edit>, Option<MapChannel>) {
    let mut load = None;
    let mut edit = None;
    ui.collapsing(tr("Surface settings"), |ui| {
        let percent = |n: f32| (f64::from(n) * 100.).round();
        if let Some(n) = quantity(ui,"Roughness",surfaces.iter().map(|s| percent(s.roughness())), 0.0..=100., Number(" %")) {
            edit = Some(Edit::Roughness(n as f32 * 0.01));
        }
        if let Some(n) = quantity(ui,"Metallic",surfaces.iter().map(|s| percent(s.metallic())), 0.0..=100., Number(" %")) {
            edit = Some(Edit::Metallic(n as f32 * 0.01));
        }
        if allow_mapping && surfaces.iter().all(|s| s.has_pattern()) {
            let mappings = || surfaces.iter().map(|s| s.mapping.unwrap_or_default());
            if let Some(n) = quantity(ui, "Pattern angle", mappings().map(|m| f64::from(m.angle)), -360.0..=360., Number("°")) {
                edit = Some(Edit::Angle(n as f32));
            }
            for (axis, label) in ["Offset X", "Offset Y"].into_iter().enumerate() {
                if let Some(n) = quantity(ui,label,mappings().map(|m| f64::from(m.offset[axis])*100.),-1000.0..=1000.,Number(" %")) {
                    edit = Some(Edit::Offset(axis, n as f32 * 0.01));
                }
            }
        }
        if surfaces.iter().any(|s| s.optics.is_some() || s.mapping.is_some())
            && ui.button(tr("Reset surface settings")).clicked()
        {
            edit = Some(Edit::Reset);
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
                    if surfaces.iter().any(|s| s.map(channel).is_some()) && ui.small_button(tr("Remove")).on_hover_text(tr(label)).clicked(){
                        edit = Some(Edit::Remove(channel));
                    }
                });
            }
        });
    });
    (edit, load)
}
