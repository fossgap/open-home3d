use super::*;
use crate::editor::panels::value;

pub(super) struct Task {
    revision: u64,
    level: usize,
    options: exchange::TraceOptions,
    worker: std::thread::JoinHandle<Result<Vec<exchange::TraceCandidate>>>,
}

/// Preserve every candidate so an unchecked wall or cut can be restored.
struct Candidate {
    details: bool,
    enabled: bool,
    recognition: Option<exchange::Recognition>,
    a: Point,
    b: Point,
    thickness: f64,
    openings: Vec<(bool, WallCut)>,
}
pub(super) struct Review {
    candidates: Vec<Candidate>,
    highlight: Option<(Point, Point, usize)>,
    offer_openings: bool,
    corrected: bool,
}
impl Candidate {
    fn command(&self) -> Command {
        Command::AddWall {
            a: self.a,
            b: self.b,
            thickness: Some(self.thickness),
            openings: self
                .openings
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, cut)| {
                    let mut cut = cut.clone();
                    if cut.kind != OpeningKind::Door {
                        cut.swing = None;
                    }
                    cut
                })
                .collect(),
        }
    }
    fn row(&mut self, ui: &mut Ui, index: usize, imperial: bool) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            let label = format!(
                "{} {index}   ·   {}",
                tr("Wall"),
                length_text(self.a.distance(self.b), imperial)
            );
            let mut wall = ui.checkbox(&mut self.enabled, label);
            if let Some(info) = &self.recognition {
                wall = wall.on_hover_text(format!(
                    "{}   {:.0} / 100",
                    tr("Wall match"),
                    info.wall_score * 100.
                ));
            }
            changed |= wall.changed();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .selectable_label(self.details, "…")
                    .on_hover_text(tr("Adjust endpoints and openings"))
                    .clicked()
                {
                    self.details = !self.details;
                }
                let scale = if imperial { 25.4 } else { 1. };
                let mut value = self.thickness / scale;
                if ui
                    .add_enabled(
                        self.enabled,
                        egui::DragValue::new(&mut value)
                            .speed(1. / scale)
                            .range(5. / scale..=5000. / scale)
                            .max_decimals(if imperial { 2 } else { 1 })
                            .suffix(if imperial { " in" } else { " mm" }),
                    )
                    .on_hover_text(tr("Wall thickness"))
                    .changed()
                {
                    self.thickness = value * scale;
                    changed = true
                }
            });
        });
        if self.details {
            ui.add_enabled_ui(self.enabled, |ui| {
                ui.label(sub("Corners move together."));
                for (key, v) in [
                    ("Start X", &mut self.a.x),
                    ("Start Y", &mut self.a.y),
                    ("End X", &mut self.b.x),
                    ("End Y", &mut self.b.y),
                ] {
                    changed |= value(ui, key, v, -1e6..=1e6, imperial);
                }
            });
        }
        let length = self.a.distance(self.b).max(10.);
        if !self.enabled
            && let Some(info) = &self.recognition
        {
            match info.mark {
                exchange::ScanMark::Furniture => {
                    ui.label(sub("Possible furniture outline"));
                }
                exchange::ScanMark::Dimension => {
                    ui.label(sub("Possible dimension or border"));
                }
                exchange::ScanMark::Wall => (),
            }
        }
        for (i, (on, cut)) in self.openings.iter_mut().enumerate() {
            ui.add_enabled_ui(self.enabled, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(16.);
                    let mut cut_label = ui.checkbox(on, length_text(cut.width, imperial));
                    if let Some(score) = self
                        .recognition
                        .as_ref()
                        .and_then(|r| r.opening_scores.get(i))
                    {
                        cut_label = cut_label.on_hover_text(format!(
                            "{}   {:.0} / 100",
                            tr("Symbol match"),
                            score * 100.
                        ));
                    }
                    changed |= cut_label.changed();
                    ui.add_enabled_ui(*on, |ui| {
                        egui::ComboBox::from_id_salt(("opening", i))
                            .width(105.)
                            .selected_text(tr(&format!("{:?}", cut.kind)))
                            .show_ui(ui, |ui| {
                                for k in
                                    [OpeningKind::Door, OpeningKind::Window, OpeningKind::Passage]
                                {
                                    changed |= ui
                                        .selectable_value(&mut cut.kind, k, tr(&format!("{k:?}")))
                                        .changed();
                                }
                            });
                    });
                });
                if self.details {
                    ui.add_enabled_ui(*on, |ui| {
                        if cut.kind == OpeningKind::Door {
                            let mut motion = cut.swing.unwrap_or_default();
                            let edited = ui
                                .horizontal_wrapped(|ui| {
                                    let mut edit = ui
                                        .checkbox(&mut motion.flip, tr("Reverse swing"))
                                        .changed();
                                    edit |=
                                        ui.checkbox(&mut motion.right, tr("Right hinge")).changed();
                                    edit |= ui
                                        .checkbox(&mut motion.double, tr("Double door"))
                                        .changed();
                                    edit
                                })
                                .inner;
                            if edited {
                                cut.swing = Some(motion);
                                changed = true;
                            }
                        }
                        changed |= value(ui, "Centre", &mut cut.offset, 0.0..=length, imperial);
                        changed |= value(ui, "Width", &mut cut.width, 10.0..=length, imperial);
                    });
                }
            });
        }
        changed
    }
}
impl Editor {
    pub(in crate::editor) fn trace_highlight(&self) -> Option<(Point, Point, usize)> {
        self.tools.design.trace.as_ref()?.highlight
    }
    pub(in crate::editor) fn trace_controls(&mut self, ui: &mut Ui) {
        if let Some(task) = self.tools.design.tracing.take() {
            let retry = self.tools.design.trace.is_some();
            if task.revision != self.history.revision()
                || task.level != self.level
                || (!retry && task.options != self.tools.trace)
            {
                self.message(tr("Plan or settings changed. Preview the scan again."));
                return;
            }
            if retry && ui.input(|i| i.key_pressed(Key::Escape)) {
                return;
            }
            if task.worker.is_finished() {
                let found = task
                    .worker
                    .join()
                    .unwrap_or_else(|_| Err(tr("The scan stopped.").to_owned()));
                if found.is_ok() {
                    self.tools.trace = task.options;
                }
                self.propose_trace(found);
            } else {
                let mut cancel = false;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Reading walls…"));
                    cancel = ui.button(tr("Cancel")).clicked();
                });
                if !cancel {
                    self.tools.design.tracing = Some(task);
                    ui.ctx().request_repaint_after(Duration::from_millis(60));
                }
            }
        } else if ui.button(tr("Preview traced walls")).clicked() {
            self.start_trace(ui, self.tools.trace);
        }
    }
    fn start_trace(&mut self, ui: &Ui, options: exchange::TraceOptions) {
        let level = self.level;
        let revision = self.history.revision();
        let p = self.history.project().clone();
        match std::thread::Builder::new()
            .name("trace-plan".into())
            .spawn(move || exchange::trace_candidates(&p, level, options))
        {
            Ok(worker) => {
                self.tools.design.tracing = Some(Task {
                    revision,
                    level,
                    options,
                    worker,
                });
                ui.ctx().request_repaint();
            }
            Err(e) => self.fail(e.to_string()),
        }
    }
    fn propose_trace(&mut self, result: Result<Vec<exchange::TraceCandidate>>) {
        // A second pass replaces the first preview. Only walls already in
        // the committed home count as existing when filtering duplicates.
        let floor = &self.history.project().levels[self.level];
        let offer_openings = !self.tools.trace.openings
            && result
                .as_ref()
                .is_ok_and(|cmds| exchange::has_opening_gaps(cmds));
        let candidates = match result {
            Ok(cmds) => cmds
                .into_iter()
                .filter_map(|candidate| {
                    let Command::AddWall {
                        a,
                        b,
                        thickness,
                        openings,
                    } = candidate.command
                    else {
                        return None;
                    };
                    let covered = floor
                        .walls
                        .iter()
                        .any(|w| w.arc == 0. && w.project(a).1 < JOIN && w.project(b).1 < JOIN);
                    Some(Candidate {
                        details: false,
                        a,
                        b,
                        enabled: !covered && candidate.enabled,
                        recognition: candidate.recognition,
                        thickness: thickness.unwrap_or(THICKNESS),
                        openings: openings.into_iter().map(|o| (true, o)).collect(),
                    })
                })
                .collect(),
            Err(problem) => {
                self.fail(problem);
                return;
            }
        };
        self.set_tool(Tool::Select);
        self.sidebar = true;
        let panel = &mut self.tools.design;
        if panel.trace.is_none() {
            panel.previous_fit = Some(std::mem::take(&mut self.plan));
        }
        panel.trace = Some(Review {
            candidates,
            highlight: None,
            offer_openings,
            corrected: false,
        });
        panel.review = true;
        panel.source = Source::Trace;
        panel.warnings.clear();
        self.update_trace()
    }
    fn update_trace(&mut self) {
        let panel = &mut self.tools.design;
        let Some(review) = &panel.trace else { return };
        panel.commands = review
            .candidates
            .iter()
            .filter(|w| w.enabled)
            .map(Candidate::command)
            .collect();
        panel.proposal = serde_json::to_string_pretty(&panel.commands).unwrap();
        let draft = if panel.commands.is_empty() {
            Err(tr("Select at least one wall.").to_owned())
        } else {
            self.history.project().preview(self.level, &panel.commands)
        };
        match draft {
            Ok(p) => {
                self.draft = Some(p);
                panel.problem.clear()
            }
            Err(problem) => {
                self.draft = None;
                panel.problem = problem
            }
        }
        self.refresh()
    }
    pub(super) fn review_trace(&mut self, ui: &mut Ui) {
        let imperial = self.project().imperial;
        let panel = &mut self.tools.design;
        let Some(review) = &mut panel.trace else {
            return;
        };
        review.highlight = None;
        if review.offer_openings
            && ui.add_enabled(!review.corrected, egui::Button::new(tr("Find doors and windows")))
                .on_hover_text(tr("Look for gaps between aligned wall strokes. Check the opening types in the preview."))
                .on_disabled_hover_text(tr("Your edits are in this preview. Cancel to start a new scan."))
                .clicked()
        {
            self.start_trace(ui, exchange::TraceOptions { openings: true, ..self.tools.trace });
            return;
        }
        ui.separator();
        let mut changed = false;
        let mut advanced = false;
        egui::ScrollArea::vertical()
            .id_salt("traced walls")
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !panel.problem.is_empty() {
                    ui.colored_label(RED, locale::notice(&panel.problem));
                }
                let mut moved = vec![];
                for (i, w) in review.candidates.iter_mut().enumerate() {
                    let before = [w.a, w.b];
                    let row = ui.push_id(i, |ui| w.row(ui, i + 1, imperial));
                    moved.extend(
                        before
                            .into_iter()
                            .zip([w.a, w.b])
                            .filter(|(old, new)| old != new),
                    );
                    changed |= row.inner;
                    if row.response.contains_pointer() {
                        review.highlight = Some((w.a, w.b, i + 1));
                    }
                    ui.separator();
                }
                if !moved.is_empty() {
                    for w in &mut review.candidates {
                        for v in [&mut w.a, &mut w.b] {
                            if let Some((_, new)) =
                                moved.iter().find(|(old, _)| old.distance(*v) < JOIN)
                            {
                                *v = *new;
                            }
                        }
                    }
                }
                advanced = ui.button(tr("Edit as commands")).clicked();
                ui.label(sub(
                    "Use … on a wall for endpoints and exact opening sizes.",
                ));
            });
        if changed {
            // Never replace a hand-corrected proposal with a new scan.
            review.corrected = true;
            self.update_trace();
        }
        if advanced {
            self.tools.design.trace = None;
        }
    }
}
