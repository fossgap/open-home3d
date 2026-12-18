use super::*;
mod comparison;
mod trace;
use home_model::assistant::{self, Proposal};
#[derive(Default)]
pub(super) struct Panel {
    pub review: bool,
    pub inbox: Option<Proposal>,
    issue: String,
    request: String,
    source: Source,
    comparison: Option<comparison::Comparison>,
    proposal: String,
    commands: Vec<Command>,
    problem: String,
    warnings: Vec<String>,
    previous_fit: Option<PlanState>,
    trace: Option<trace::Review>,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Source {
    #[default]
    Plugin,
    Trace,
    Agent,
    Suggestion,
}
impl Editor {
    pub(in crate::editor) fn poll_proposal(&mut self) {
        if self.tools.reviewing() {
            return;
        }
        let result = if let Some(path) = &self.path {
            Proposal::read(path)
        } else {
            Ok(None)
        };
        match result {
            Ok(next) => {
                if next != self.tools.design.inbox || next.is_none() {
                    self.tools.design.issue.clear()
                }
                if next != self.tools.design.inbox {
                    self.tools.design.inbox = next;
                    if self.tools.waiting() {
                        self.message("An agent proposal is ready in Assistant.")
                    }
                }
            }
            Err(e) => {
                self.tools.design.inbox = None;
                if self.tools.design.issue != e {
                    self.tools.design.issue = e.clone();
                    self.fail(e)
                }
            }
        }
    }
    fn show_proposal(&mut self, result: Result<Vec<Command>>, source: Source) {
        match result.and_then(|commands| {
            Ok((
                self.history.project().preview(self.level, &commands)?,
                commands,
            ))
        }) {
            Ok((preview, commands)) => {
                if !self.tools.reviewing() {
                    self.set_tool(Tool::Select);
                }
                self.sidebar = true;
                let panel = &mut self.tools.design;
                if !panel.review {
                    panel.previous_fit = Some(std::mem::take(&mut self.plan))
                }
                panel.review = true;
                panel.source = source;
                panel.proposal = serde_json::to_string_pretty(&commands).unwrap();
                panel.commands = commands;
                panel.problem.clear();
                panel.warnings = assistant::warnings(self.history.project(), &preview, self.level);
                self.draft = Some(preview);
                self.refresh()
            }
            Err(e) => {
                self.tools.design.problem = e.clone();
                self.fail(e)
            }
        }
    }
    pub(in crate::editor) fn propose(&mut self, result: Result<Vec<Command>>) {
        self.show_proposal(result, Source::Plugin)
    }
    fn suggest(&mut self) {
        let target = self.selection.first().copied();
        let command = assistant::suggest(
            self.history.project(),
            self.level,
            &self.tools.design.request,
            0,
            target,
        );
        self.show_proposal(command, Source::Suggestion);
        if let Some(after) = &self.draft {
            self.tools.design.comparison = comparison::Comparison::start(
                self.history.project(),
                after,
                self.level,
                &self.tools.design.request,
                &self.tools.design.commands,
                target,
            );
        }
    }
    fn dismiss_agent(&mut self) -> Result<()> {
        let proposal = self
            .tools
            .design
            .inbox
            .as_ref()
            .ok_or("Proposal was removed.")?;
        proposal.dismiss(self.path.as_ref().ok_or("No active saved file.")?)?;
        self.tools.design.inbox = None;
        Ok(())
    }
    fn open_agent(&mut self) {
        let Some(q) = self.tools.design.inbox.clone() else {
            return;
        };
        match q.preview(self.history.project()) {
            Ok((idx, _)) => {
                if self.level != idx {
                    self.choose_level(idx)
                }
                self.show_proposal(Ok(q.commands), Source::Agent)
            }
            Err(e) => self.tools.design.issue = e,
        }
    }
    fn end_preview(&mut self, apply: bool) {
        if self.tools.design.source == Source::Agent && apply {
            let result = (|| {
                let q = self
                    .tools
                    .design
                    .inbox
                    .as_ref()
                    .ok_or("Proposal has expired.")?;
                let disk = storage::load(self.path.as_ref().ok_or("Save first.")?)?;
                q.preview(&disk)?;
                q.preview(self.history.project())?;
                self.dismiss_agent()
            })();
            if let Err(e) = result {
                self.tools.design.problem = e;
                return;
            }
        }
        let panel = &mut self.tools.design;
        panel.review = false;
        panel.trace = None;
        panel.comparison = None;
        panel.problem.clear();
        panel.proposal.clear();
        panel.commands.clear();
        if apply && let Some(p) = self.draft.take() {
            let r = self.history.commit("Apply design proposal", p);
            if self.edited(r).is_some() {
                self.message("Changes applied. Undo with Ctrl+Z.")
            }
        } else {
            self.plan = panel.previous_fit.take().unwrap_or_default();
            self.draft = None;
            self.refresh();
            self.message("Preview closed. The design is unchanged.")
        }
    }
    pub(in crate::editor) fn assistant(&mut self, ui: &mut Ui) {
        ui.label(title("Design assistant"));
        if let Some(q) = &self.tools.design.inbox {
            note_box(
                ui,
                if q.message.is_empty() {
                    "An agent proposed a change.".to_owned()
                } else {
                    format!("Agent proposal\n{}", q.message)
                },
            );
            ui.horizontal(|ui| {
                if primary(ui, "Review").clicked() {
                    self.open_agent()
                }
                if ui.button(tr("Decline")).clicked() {
                    if let Err(e) = self.dismiss_agent() {
                        self.fail(e)
                    } else {
                        self.message("Agent proposal declined.")
                    }
                }
            });
            ui.separator();
        }
        if !self.tools.design.issue.is_empty() {
            ui.colored_label(RED, &self.tools.design.issue);
        }
        ui.label(sub("Local suggestions for this floor. Describe an edit in English or paste a JSON command list."));
        if let Some(&id) = self.selection.first() {
            ui.label(sub(format!("Selected object   #{id}")));
        }
        let panel = &mut self.tools.design;
        ui.add(
            egui::TextEdit::multiline(&mut panel.request)
                .hint_text("Add a plant to the bedroom")
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        let enabled = !panel.request.trim().is_empty();
        let launch = ui
            .add_enabled_ui(enabled, |ui| primary(ui, "Preview changes"))
            .inner
            .clicked();
        if launch {
            self.suggest()
        }
        if !self.tools.design.problem.is_empty() {
            ui.colored_label(RED, &self.tools.design.problem);
        }
        ui.separator();
        ui.label(title("Try a request"));
        for &s in assistant::EXAMPLES {
            if ui.button(s).clicked() {
                self.tools.design.request = s.into();
                self.suggest()
            }
        }
        ui.separator();
        self.plugin_menu(ui);
        ui.separator();
        ui.label(sub(
            "Select a piece before using “it”. Each accepted proposal is a single undo step.",
        ));
        if self.path.is_none() {
            ui.label(sub(
                "Save this home to receive proposals from an MCP client.",
            ));
        }
    }
    pub(in crate::editor) fn review_panel(&mut self, ui: &mut Ui) {
        let source = self.tools.design.source;
        ui.label(title(match source {
            Source::Suggestion => "Preview changes",
            Source::Agent => "Review agent edits",
            Source::Plugin => "Review plugin changes",
            Source::Trace => "Review traced walls",
        }));
        if source == Source::Suggestion {
            ui.add(egui::Label::new(sub(&self.tools.design.request)).truncate());
        }
        let original = self
            .tools
            .design
            .comparison
            .as_ref()
            .is_some_and(|c| c.original());
        if source == Source::Agent
            && let Some(q) = &self.tools.design.inbox
        {
            ui.label(sub(&q.message));
        }
        let floor = self.floor();
        let previous = &self.history.project().levels[self.level];
        let count = self.tools.design.commands.len();
        let delta = floor.items.len() as i64 - previous.items.len() as i64;
        let extra = if source == Source::Trace {
            let cuts: usize = self
                .tools
                .design
                .commands
                .iter()
                .map(|cmd| match cmd {
                    Command::AddWall { openings, .. } => openings.len(),
                    _ => 0,
                })
                .sum();
            format!(
                "   ·   {cuts} {}",
                tr(if cuts == 1 { "opening" } else { "openings" })
            )
        } else if delta != 0 {
            format!("   ·   {delta:+} items")
        } else {
            String::new()
        };
        ui.label(format!(
            "{count} {}{extra}",
            tr(match (source, count) {
                (Source::Trace, 1) => "wall",
                (Source::Trace, _) => "walls",
                (_, 1) => "edit",
                _ => "edits",
            })
        ));
        if source == Source::Trace {
            ui.label(sub(
                "Hover over a wall to locate it. Clear its box to leave it out.",
            ));
        } else if original {
            ui.label(sub("Current layout. Choose an option to preview."));
        } else if self.draft.is_some() {
            ui.label(sub("The plan and model show your preview."));
        } else {
            ui.colored_label(RED, "Refresh to check your corrections.");
        }
        ui.horizontal(|ui| {
            let apply = ui
                .add_enabled_ui(self.draft.is_some(), |ui| primary(ui, "Apply"))
                .inner
                .clicked();
            if apply {
                self.end_preview(true)
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                self.end_preview(false)
            }
        });
        if !self.tools.reviewing() {
            return;
        }
        if self.tools.design.trace.is_some() {
            self.review_trace(ui);
            return;
        }
        if self.tools.design.comparison.is_none() && ui.button(tr("Refresh preview")).clicked() {
            self.show_proposal(
                serde_json::from_str(&self.tools.design.proposal).map_err(storage::err),
                source,
            )
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("proposal")
            .show(ui, |ui| {
                self.layout_options(ui);
                if self
                    .tools
                    .design
                    .comparison
                    .as_ref()
                    .is_some_and(|c| c.original())
                {
                    return;
                }
                let panel = &mut self.tools.design;
                if !panel.problem.is_empty() {
                    ui.colored_label(RED, &panel.problem);
                }
                for warning in &panel.warnings {
                    ui.colored_label(RED, warning);
                }
                for cmd in panel.commands.iter().take(16) {
                    let label = match cmd {
                        Command::Place { kind, .. } => format!("Place {kind}"),
                        Command::Move { id, delta } => {
                            format!("Move #{id}   {:.0}, {:.0} mm", delta.x, delta.y)
                        }
                        Command::Paint { id, color } => format!(
                            "Paint #{id}   #{:02x}{:02x}{:02x}",
                            color[0], color[1], color[2]
                        ),
                        Command::PaintSide { id, side, color } => format!(
                            "Paint wall #{id} · {side:?} · #{:02x}{:02x}{:02x}",
                            color[0], color[1], color[2]
                        ),
                        Command::Rotate { id, degrees } => format!("Rotate #{id}   {degrees:.0}°"),
                        Command::Resize { id, .. } => format!("Resize #{id}"),
                        Command::Delete { id } => format!("Delete #{id}"),
                        Command::Note { .. } => "Add a note".into(),
                        Command::Rename { id, name } => format!("Rename #{id} to {name}"),
                        Command::AddRoom { .. } | Command::AddMeasuredRoom { .. } => {
                            "Draw a room".into()
                        }
                        Command::AddWall { a, b, .. } => {
                            format!("Draw a {:.2} m wall", a.distance(*b) / 1000.)
                        }
                        Command::AddFloor { .. } => "Draw a floor".into(),
                        Command::Open { wall, kind, .. } => format!("Add {kind:?} to wall #{wall}"),
                    };
                    ui.label(tr(&label));
                }
                if panel.commands.len() > 16 {
                    ui.label(sub(format!("{} more edits", panel.commands.len() - 16)));
                }
                ui.separator();
                let edited = ui
                    .collapsing(tr("Edit commands"), |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut panel.proposal)
                                .code_editor()
                                .desired_width(255.)
                                .desired_rows(12),
                        )
                        .changed()
                    })
                    .body_returned
                    .unwrap_or(false);
                if edited && self.draft.take().is_some() {
                    panel.comparison = None;
                    self.refresh()
                }
            });
    }
}
