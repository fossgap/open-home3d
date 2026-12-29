use super::*;

pub(super) fn tile_size(ui: &mut Ui, surfaces: &[&Surface], imp: bool) -> Option<paint::Edit> {
    if !surfaces.iter().all(|s| s.has_pattern()) {
        return None;
    }
    if surfaces
        .iter()
        .all(|s| paint::measured(s) && s.is_plank_floor() == surfaces[0].is_plank_floor())
    {
        return paint::piece_size(ui, surfaces, imp);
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
