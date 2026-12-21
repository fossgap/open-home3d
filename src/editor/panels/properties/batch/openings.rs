//! Opening attributes are shared only where the fittings have the same
//! capability. An automatic pane count is evaluated on each frame's width.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Edit {
    Original(bool),
    Style(DoorStyle),
    Open(u8),
    Right(bool),
    Flip(bool),
    Glazed(bool),
    Across(u8),
    Auto(bool),
    Rows(u8),
    RestoreFinish,
    Convert(OpeningKind),
}

impl Edit {
    pub fn apply(self, opening: &mut Opening) {
        match self {
            Self::Original(enabled) if enabled != opening.joinery.original => {
                set_imported(opening, enabled)
            }
            Self::Original(_) => (),
            Self::Style(style) => opening.joinery.style = style,
            Self::Open(v) => opening.joinery.open = v,
            Self::Right(v) => opening.joinery.right = v,
            Self::Flip(v) => opening.flip = v,
            Self::Glazed(v) => opening.joinery.glazed = v,
            Self::Across(n) => opening.joinery.columns = n,
            Self::Auto(v) => opening.joinery.columns = if v { 0 } else { opening.columns() as u8 },
            Self::Rows(n) => opening.joinery.rows = n,
            Self::RestoreFinish => opening.finish = None,
            Self::Convert(kind) => opening.convert(kind),
        }
    }
}

pub(super) fn controls(ui: &mut Ui, list: &[(&Wall, &Opening)]) -> Option<Edit> {
    let fittings = || list.iter().map(|(_, o)| *o);
    let first = fittings().next()?;
    let mut edit = None;
    let check = |ui: &mut Ui, label, value: fn(&Opening) -> bool| {
        common::check(ui, label, fittings().map(value), false)
    };
    if fittings().all(|o| o.mount().is_some_and(|m| m.kind == o.kind)) {
        edit = check(ui, "Use imported model", |o| o.joinery.original).map(Edit::Original);
    }
    let door = |o: &Opening| !o.joinery.original && o.kind == OpeningKind::Door;
    let standard_doors = fittings().all(door);
    if standard_doors {
        let style = first.joinery.style;
        let same = fittings().all(|o| o.joinery.style == style);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Type"));
            let current = if same {
                style_label(style)
            } else {
                tr("Mixed")
            };
            let popup = egui::ComboBox::from_id_salt("leaf-style")
                .selected_text(current)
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
                            edit = Some(Edit::Style(choice));
                        }
                    }
                });
            accessibility::choice(&popup.response, "Type", current);
        });
        if same {
            if style != DoorStyle::Double {
                let label = if style == DoorStyle::Sliding {
                    "Slide to the right"
                } else {
                    "Hinge on the right"
                };
                if let Some(v) = check(ui, label, |o| o.joinery.right) {
                    edit = Some(Edit::Right(v));
                }
            }
            let label = if style == DoorStyle::Sliding {
                "Opposite face"
            } else {
                "Reverse swing"
            };
            if let Some(v) = check(ui, label, |o| o.flip) {
                edit = Some(Edit::Flip(v));
            }
        }
        if let Some(v) = check(ui, "Glazed panels", |o| o.joinery.glazed) {
            edit = Some(Edit::Glazed(v));
        }
    }
    if fittings().all(|o| o.joinery.original) {
        if let Some(v) = check(ui, "Mirror across width", |o| o.joinery.right) {
            edit = Some(Edit::Right(v));
        }
        if let Some(v) = check(ui, "Opposite face", |o| o.flip) {
            edit = Some(Edit::Flip(v));
        }
    }
    if fittings().all(|o| door(o) || o.original().is_some_and(|m| m.rest.is_some()))
        && let Some(n) = quantity(
            ui,
            "Open by",
            fittings().map(|o| f64::from(o.joinery.open)),
            0.0..=100.,
            Number(" %"),
        )
    {
        edit = Some(Edit::Open(n.round() as u8));
    }
    if fittings()
        .all(|o| !o.joinery.original && (o.kind == OpeningKind::Window || o.joinery.glazed))
    {
        let label = format!("{} · {}", tr("Panes across"), tr("Auto"));
        if let Some(v) = check(ui, &label, |o| o.joinery.columns == 0) {
            edit = Some(Edit::Auto(v));
        }
        if let Some(n) = quantity(
            ui,
            "Panes across",
            fittings().map(|o| o.columns() as f64),
            1.0..=8.,
            Number(""),
        ) {
            edit = Some(Edit::Across(n.round() as u8));
        }
        if let Some(n) = quantity(
            ui,
            "Panes high",
            fittings().map(|o| f64::from(o.joinery.rows)),
            1.0..=8.,
            Number(""),
        ) {
            edit = Some(Edit::Rows(n.round() as u8));
        }
    }
    if fittings().any(|o| o.finish.is_some()) && ui.button(tr("Restore original finish")).clicked()
    {
        edit = Some(Edit::RestoreFinish);
    }
    ui.menu_button(tr("Convert opening"), |ui| {
        for kind in [OpeningKind::Door, OpeningKind::Window, OpeningKind::Passage] {
            if fittings().any(|o| o.kind != kind) && ui.button(tr(&format!("{kind:?}"))).clicked() {
                edit = Some(Edit::Convert(kind));
                ui.close();
            }
        }
    });
    edit
}
