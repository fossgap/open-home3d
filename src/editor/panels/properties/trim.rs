use super::*;

pub(super) fn edit(
    ui: &mut Ui,
    w: &mut Wall,
    imp: bool,
    cache: &mut Samples,
) -> Option<(SurfacePart, MapChannel)> {
    let mut load = None;
    ui.collapsing(tr("Baseboards"), |ui| {
        ui.label(sub("Looking from start to end."));
        for (face, title) in [(WallSide::Left, "Left"), (WallSide::Right, "Right")] {
            let mut board = w.baseboards.side(face).cloned();
            let mut enabled = board.is_some();
            ui.push_id(title, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut enabled, tr(title)).changed() {
                        board = enabled.then(Baseboard::default);
                    }
                    if let Some(trim) = &board {
                        ui.label(sub(if imp {
                            format!(
                                "{} × {}",
                                length_text(trim.thickness, true),
                                length_text(trim.height, true)
                            )
                        } else {
                            format!("{:.1} × {:.1} mm", trim.thickness, trim.height)
                        }));
                    }
                });
                if let Some(b) = &mut board {
                    value(ui, "Height", &mut b.height, 0.1..=50000., imp);
                    value(ui, "Thickness", &mut b.thickness, 0.1..=500., imp);
                    let mut inherit = b.surface.is_none();
                    if ui.checkbox(&mut inherit, tr("Match wall")).changed() {
                        b.surface = (!inherit).then(|| w.face(face).clone());
                    }
                    if let Some(s) = &mut b.surface {
                        ui.collapsing(tr("Trim finish"), |ui| {
                            if let Some(channel) = architectural_finish(ui, s, imp, cache) {
                                let part = if face == WallSide::Left {
                                    SurfacePart::LeftTrim
                                } else {
                                    SurfacePart::RightTrim
                                };
                                load = Some((part, channel));
                            }
                        });
                    }
                }
            });
            w.baseboards.set(face, board);
            ui.separator();
        }
        if ui.button(tr("Copy left to right")).clicked() {
            w.baseboards.right = w.baseboards.left.clone();
        }
        if ui.button(tr("Restore standard trim")).clicked() {
            *w.baseboards = Baseboards::default();
        }
    });
    load
}
