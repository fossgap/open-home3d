//! The part displayed in the inspector is also the destination for swatches
//! and the asynchronous image picker. Keep room-specific wall overrides.
use super::*;

pub(super) fn target(
    ui: &mut Ui,
    current: &mut SurfacePart,
    walls: bool,
    ceilings: bool,
) -> SurfacePart {
    use SurfacePart::{Ceiling, Left, Main, Right};
    let parts: &[_] = if walls {
        &[(Main, "Both"), (Left, "Left"), (Right, "Right")]
    } else if ceilings {
        &[(Main, "Floor"), (Ceiling, "Ceiling")]
    } else {
        *current = Main;
        return Main;
    };
    if !parts.iter().any(|(part, _)| part == current) {
        *current = Main;
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for &(part, label) in parts {
            ui.selectable_value(current, part, tr(label));
        }
    });
    if walls && *current != Main {
        ui.label(sub("Looking from start to end."));
    }
    *current
}

pub(super) fn tile_size(ui: &mut Ui, surfaces: &[&Surface], imp: bool) -> Option<paint::Edit> {
    if !surfaces.iter().all(|s| s.has_pattern()) {
        return None;
    }
    let mut edit = None;
    ui.collapsing(tr("Pattern size"), |ui| {
        for (axis, label) in ["Tile width", "Tile height"].into_iter().enumerate() {
            if let Some(n) = quantity(
                ui,
                label,
                surfaces
                    .iter()
                    .map(|s| f64::from(s.repeat.unwrap_or([1000.; 2])[axis])),
                1.0..=100_000.,
                Length(imp),
            ) {
                edit = Some(paint::Edit::Repeat(axis, n as f32));
            }
        }
    });
    edit
}
