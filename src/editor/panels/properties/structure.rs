use super::*;

fn choice<T: Copy + PartialEq>(ui: &mut Ui, label: &str, value: &mut T, choices: &[(T, &str)]) {
    let selected = choices.iter().find(|(v, _)| *v == *value).unwrap().1;
    ui.label(tr(label));
    egui::ComboBox::from_id_salt(label)
        .width(ui.available_width())
        .selected_text(tr(selected))
        .show_ui(ui, |ui| {
            for &(v, name) in choices {
                ui.selectable_value(value, v, tr(name));
            }
        });
}
fn railing(ui: &mut Ui, style: &mut Railing) {
    choice(
        ui,
        "Railing",
        style,
        &[
            (Railing::Spindles, "Vertical spindles"),
            (Railing::Horizontal, "Horizontal rails"),
            (Railing::Panels, "Solid panels"),
            (Railing::None, "None"),
        ],
    );
}
fn fraction(ui: &mut Ui, label: &str, v: &mut f64) {
    let mut percent = *v * 100.;
    if ui
        .add(
            egui::Slider::new(&mut percent, 10.0..=90.0)
                .integer()
                .suffix(" %")
                .text(tr(label)),
        )
        .changed()
    {
        *v = percent / 100.;
    }
}
fn stairs(editor: &Editor, ui: &mut Ui, i: &mut Item, imp: bool) {
    use StairLayout::*;
    let before = i.stair_options();
    let mut o = before;
    choice(
        ui,
        "Stair layout",
        &mut o.layout,
        &[
            (Straight, "Straight"),
            (QuarterRight, "Quarter turn right"),
            (QuarterLeft, "Quarter turn left"),
            (ReturnRight, "U-turn right"),
            (ReturnLeft, "U-turn left"),
        ],
    );
    if o.layout != before.layout {
        if o.layout != Straight && i.width < 1600. {
            i.width = if o.layout.quarter() { 2700. } else { 1800. };
        }
        if i.name == "Straight stairs" {
            i.name = "Stairs".into();
        }
    }
    if o.layout.returning() {
        i.depth = i.depth.max(i.width * 0.5 + 250.);
    }
    if o.layout.quarter() {
        let mut width = o.run_width(i.width, i.depth);
        if value(
            ui,
            "Flight width",
            &mut width,
            200.0..=(i.width.min(i.depth) * 0.75).max(200.),
            imp,
        ) {
            o.flight_width = width;
        }
    }
    let mut steps = o.count(i.height) as u8;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Risers"));
        if ui
            .add(egui::DragValue::new(&mut steps).range(3..=64))
            .changed()
        {
            o.risers = steps;
        }
        if ui.selectable_label(o.risers == 0, tr("Auto")).clicked() {
            o.risers = 0;
        }
    });
    let rise = i.height / o.count(i.height) as f64;
    let rise = if imp {
        format!("{:.2} in", rise / 25.4)
    } else {
        format!("{rise:.1} mm")
    };
    ui.label(sub(format!("{}  {rise}", tr("Rise per step"))));
    ui.checkbox(&mut o.open_risers, tr("Open risers"));
    railing(ui, &mut o.railing);
    if o != before {
        i.construction = Some(Box::new(Construction::Stairs(o)));
    }
    let y = editor.floor().elevation;
    if let Some(upper) = editor
        .project()
        .levels
        .iter()
        .filter(|l| l.elevation > y + 100.)
        .min_by(|a, b| a.elevation.total_cmp(&b.elevation))
    {
        let linked = editor.stairs.iter().any(|flight| flight.item == i.id);
        let height = upper.elevation - y;
        if height <= 50_000.
            && ((i.height - height).abs() > 0.1 || i.elevation > 0.)
            && ui.button(tr("Fit height to next floor")).clicked()
        {
            i.height = height;
            i.elevation = 0.;
        }
        if linked {
            ui.label(sub(format!("{}  {}", tr("Connected to"), upper.name)));
        } else {
            ui.label(sub(
                "Fit both flights inside rooms on each floor and match the next floor height.",
            ));
        }
    } else {
        ui.label(sub("Add a level above this floor to connect the stairs."));
    }
}
fn roof(ui: &mut Ui, i: &mut Item, imp: bool) {
    use RoofShape::*;
    let before = i.roof_options();
    let mut o = before;
    choice(
        ui,
        "Roof shape",
        &mut o.shape,
        &[
            (Gable, "Gable"),
            (Hip, "Hip"),
            (Shed, "Shed"),
            (Gambrel, "Gambrel"),
            (Mansard, "Mansard"),
            (Flat, "Flat with parapet"),
        ],
    );
    if before.shape != o.shape && i.name == "Gable roof" {
        i.name = "Roof".into();
    }
    value(ui, "Thickness", &mut o.thickness, 10.0..=1200., imp);
    if o.shape != Flat {
        if matches!(o.shape, Gable | Gambrel | Shed) {
            value(ui, "Eaves", &mut o.eave, 0.0..=5000., imp);
        }
        if o.shape != Shed {
            fraction(ui, "Ridge", &mut o.ridge);
        }
        if matches!(o.shape, Gambrel | Mansard) {
            fraction(ui, "Break", &mut o.break_height);
        }
        if matches!(o.shape, Gable | Shed | Hip) {
            let span = match o.shape {
                Shed => i.depth,
                Hip => i.depth.min(i.width) * (1. - o.ridge),
                _ => i.depth * (1. - o.ridge),
            };
            let t = o
                .thickness
                .min(i.height * 0.5)
                .min(i.width.min(i.depth) * 0.2);
            let mut degrees = ((i.height - t) / span).atan().to_degrees();
            let start = degrees;
            number(ui, "Pitch", &mut degrees, 0.1..=89.9, "°");
            if degrees != start {
                i.height = (span * degrees.to_radians().tan() + t).clamp(1., 50000.);
            }
        }
    }
    if before != o {
        i.construction = Some(Box::new(Construction::Roof(o)));
    }
}
fn balcony(ui: &mut Ui, i: &mut Item, imp: bool) {
    let before = i.balcony_options();
    let mut o = before;
    value(ui, "Slab", &mut o.slab, 5.0..=1000., imp);
    railing(ui, &mut o.railing);
    if o.railing != Railing::None {
        if o.railing == Railing::Spindles {
            value(ui, "Spacing", &mut o.spacing, 50.0..=5000., imp);
        }
        ui.horizontal_wrapped(|ui| {
            for (v, key) in o.sides.iter_mut().zip(["Left", "Front", "Right", "Back"]) {
                ui.checkbox(v, tr(key));
            }
        });
    }
    if before != o {
        i.construction = Some(Box::new(Construction::Balcony(o)));
    }
}
pub(super) fn controls(editor: &Editor, ui: &mut Ui, i: &mut Item, imp: bool) {
    if i.model.is_some() {
        return;
    }
    match i.kind.as_str() {
        "stairs" => stairs(editor, ui, i, imp),
        "roof" => roof(ui, i, imp),
        "balcony" => balcony(ui, i, imp),
        _ => {}
    }
}
