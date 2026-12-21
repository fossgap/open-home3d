use super::*;

/// A report describes the source at the time of conversion, even if a
/// template or catalogue import only copies part of that home.
pub(super) struct Report {
    source: String,
    counts: [usize; 5],
    library: [usize; 2],
    notices: Vec<String>,
    pub(super) open: bool,
}
impl Report {
    fn new(path: &Path, p: &Project, notices: Vec<String>) -> Self {
        let mut counts = [p.levels.len(), 0, 0, 0, 0];
        for level in &p.levels {
            counts[1] += level.rooms.len();
            counts[2] += level.walls.len();
            counts[3] += level.walls.iter().map(|w| w.openings.len()).sum::<usize>();
            counts[4] += level.items.len();
        }
        Self {
            source: exchange::asset_name(path),
            counts,
            library: [p.custom.len(), p.swatches.len()],
            open: !notices.is_empty(),
            notices,
        }
    }
    fn draw(&self, ui: &mut Ui) {
        ui.set_width(465.);
        ui.add(egui::Label::new(title(&self.source)).truncate())
            .on_hover_text(&self.source);
        ui.label(sub(
            "Converted from Sweet Home 3D. The original file is unchanged.",
        ));
        ui.add_space(4.);
        let labels = ["Levels", "Rooms", "Walls", "Openings", "Furniture"];
        ui.columns(labels.len(), |cols| {
            for ((ui, name), value) in cols.iter_mut().zip(labels).zip(self.counts) {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.label(sub(name));
                ui.label(title(value.to_string()));
            }
        });
        ui.separator();
        if self.library != [0, 0] {
            ui.label(format!(
                "{} {} · {} {}",
                self.library[0],
                tr("pieces"),
                self.library[1],
                tr("finishes")
            ));
        }
        if self.notices.is_empty() {
            ui.label(tr("No substitutions reported."));
        } else {
            ui.label(title(format!(
                "{} ({})",
                tr("Conversion notes"),
                self.notices.len()
            )));
            egui::ScrollArea::vertical()
                .max_height(207.)
                .show(ui, |ui| {
                    for note in self.notices.iter().take(100) {
                        ui.label(note);
                    }
                    if self.notices.len() > 100 {
                        ui.label(sub("Showing the first 100 notes."));
                    }
                });
        }
        let hint = "Check openings, furniture and materials against the original. Use Ctrl+F to find a named item.";
        ui.label(sub(hint));
    }
}
impl Editor {
    pub(crate) fn imported(&mut self, source: &Path, mut notices: Vec<String>) {
        self.remember_project(source);
        self.history.mark_unsaved();
        self.files.dir = storage::parent(source).to_owned();
        notices.extend(self.scene.warnings.iter().cloned());
        self.files.report = Some(Report::new(source, self.project(), notices));
        self.message(tr("Imported a copy. Save as an Open Home project."));
    }
    pub(super) fn record_import(&mut self, path: &Path, home: &crate::Loaded) {
        if let Some(notes) = &home.conversion {
            self.files.report = Some(Report::new(path, &home.project, notes.clone()));
        }
    }
    pub(in crate::editor) fn has_import_report(&self) -> bool {
        self.files.report.is_some()
    }
    pub(in crate::editor) fn show_import_report(&mut self) {
        if let Some(report) = &mut self.files.report {
            report.open = true;
        }
    }
    pub(super) fn import_report(&mut self, ctx: &egui::Context) {
        let Some(r) = self.files.report.as_mut().filter(|r| r.open) else {
            return;
        };
        let mut open = true;
        let mut done = false;
        dialog(ctx, "Import report", 512.)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                r.draw(ui);
                done = primary(ui, "Close").clicked();
            });
        r.open = open && !done && !ctx.input(|i| i.key_pressed(Key::Escape));
    }
}
