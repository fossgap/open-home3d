use super::*;
mod coach;
mod comparison;
mod saved;
mod scheme;
mod trace;
use home_model::assistant::{self, Proposal};
#[derive(Default)]
pub(super) struct Panel {
    pub review: bool,
    coach: coach::Coach,
    pub inbox: Option<Proposal>,
    pub(super) live: Option<crate::mcp::live::Session>,
    issue: String,
    request: String,
    source: Source,
    comparison: Option<comparison::Comparison>,
    saved: Option<saved::Browser>,
    scheme: Option<scheme::Designer>,
    proposal: String,
    commands: Vec<Command>,
    problem: String,
    warnings: Vec<String>,
    previous_fit: Option<PlanState>,
    trace: Option<trace::Review>,
    tracing: Option<trace::Task>,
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
        let result = if let Some(live) = &self.tools.design.live {
            live.read()
        } else if let Some(path) = &self.path {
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
    fn show_ready(&mut self, ready: assistant::Suggestion, source: Source) {
        self.tools.design.coach = Default::default();
        if !self.tools.reviewing() {
            self.set_tool(Tool::Select);
        }
        self.sidebar = true;
        let panel = &mut self.tools.design;
        if !panel.review {
            panel.previous_fit = Some(std::mem::take(&mut self.plan));
        }
        panel.review = true;
        panel.source = source;
        panel.proposal = serde_json::to_string_pretty(&ready.commands).unwrap();
        panel.commands = ready.commands;
        panel.problem.clear();
        panel.warnings = ready.warnings;
        self.draft = Some(ready.draft);
        self.refresh()
    }
    fn show_proposal(&mut self, result: Result<Vec<Command>>, source: Source) {
        let home = self.history.project();
        match result.and_then(|commands| {
            let draft = home.preview(self.level, &commands)?;
            let warnings = assistant::warnings(home, &draft, self.level);
            Ok(assistant::Suggestion {
                draft,
                commands,
                warnings,
            })
        }) {
            Ok(ready) => self.show_ready(ready, source),
            Err(e) => {
                self.tools.design.problem = e.clone();
                self.fail(e)
            }
        }
    }
    pub(in crate::editor) fn propose(&mut self, result: Result<Vec<Command>>) {
        self.show_proposal(result, Source::Plugin)
    }
    fn receive_request(&mut self, ready: assistant::Suggestion, target: Option<Id>) {
        self.tools.design.comparison = comparison::Comparison::start(
            self.history.project(),
            &ready.draft,
            self.level,
            &self.tools.design.request,
            &ready.commands,
            target,
        );
        self.show_ready(ready, Source::Suggestion);
    }
    fn dismiss_agent(&mut self) -> Result<()> {
        let proposal = self
            .tools
            .design
            .inbox
            .as_ref()
            .ok_or("Proposal was removed.")?;
        if let Some(live) = &self.tools.design.live {
            live.dismiss(proposal)?;
        } else {
            proposal.dismiss(self.path.as_ref().ok_or("No active saved file.")?)?;
        }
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
                if self.tools.design.live.is_none() {
                    let disk = storage::load(self.path.as_ref().ok_or("Save first.")?)?;
                    q.preview(&disk)?;
                }
                q.preview(self.history.project())?;
                self.dismiss_agent()
            })();
            if let Err(e) = result {
                self.tools.design.problem = e;
                return;
            }
        }
        let mut saved = 0;
        if apply
            && let Some(compare) = &self.tools.design.comparison
            && let Some(draft) = &mut self.draft
        {
            match compare.preserve(self.level, draft) {
                Ok(n) => saved = n,
                Err(message) => {
                    self.tools.design.problem = message;
                    return;
                }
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
                if saved > 0 {
                    self.message(locale::with_value(
                        "Saved {value} layouts. Compare with Ctrl+L.",
                        saved,
                    ));
                } else {
                    self.message("Changes applied. Undo with Ctrl+Z.")
                }
            }
        } else {
            self.plan = panel.previous_fit.take().unwrap_or_default();
            self.draft = None;
            self.refresh();
            self.message("Preview closed. The design is unchanged.")
        }
    }
    pub(in crate::editor) fn sync_live(&mut self, ctx: &egui::Context) {
        let Some(live) = &self.tools.design.live else {
            return;
        };
        match live.sync(self.history.project(), self.history.revision()) {
            Ok(pending) if pending != self.tools.waiting() => self.poll_proposal(),
            Ok(_) => {}
            Err(e) => {
                self.tools.design.live = None;
                self.tools.design.inbox = None;
                self.fail(e);
                return;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(150));
    }
    fn connection_panel(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.label(title("Live MCP"));
        if let Some(session) = &self.tools.design.live {
            ui.label(sub(
                "Sharing this window’s edits. Changing homes disconnects the session.",
            ));
            let path = session.path.clone();
            ui.horizontal_wrapped(|ui|{
                if ui.button(tr("Copy settings")).clicked(){
                    let exe=std::env::current_exe().unwrap_or_else(|_|"open-home3d".into());
                    let config=serde_json::json!({"mcpServers":{"home":{"command":exe,"args":["mcp","--live",path]}}});
                    ui.ctx().copy_text(config.to_string());
                    self.message("Live MCP settings copied.");
                }
                if ui.button(tr("Disconnect")).clicked(){
                    self.tools.design.live=None;
                    self.tools.design.inbox=None;
                    self.poll_proposal();
                    self.message("Live MCP disconnected.");
                }
            });
            if let Some(live) = &self.tools.design.live {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(live.path.display().to_string())
                            .monospace()
                            .size(11.),
                    )
                    .selectable(true)
                    .wrap(),
                );
            }
        } else {
            ui.label(sub("Share unsaved geometry, names and prices with a trusted local client. Edits require your review."));
            if ui
                .add_enabled(
                    !self.tools.waiting(),
                    egui::Button::new(tr("Start live session")),
                )
                .clicked()
            {
                match crate::mcp::live::Session::start(
                    self.history.project(),
                    self.history.revision(),
                ) {
                    Ok(session) => self.tools.design.live = Some(session),
                    Err(e) => self.fail(e),
                }
            }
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
                    format!("{}\n{}", tr("Agent proposal"), q.message)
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
            ui.colored_label(RED, locale::notice(&self.tools.design.issue));
        }
        if self.tools.design.live.is_some() {
            self.connection_panel(ui);
        }
        ui.label(sub(
            "Describe an edit for this floor or paste a JSON command list.",
        ));
        if let Some(&id) = self.selection.first() {
            ui.label(sub(locale::with_value("Selected object   #{value}", id)));
        }
        let panel = &mut self.tools.design;
        let continuing = panel.coach.continuing(
            self.history.revision(),
            self.level,
            self.selection.first().copied(),
        );
        ui.add(
            egui::TextEdit::multiline(&mut panel.request)
                .hint_text(tr(if continuing {
                    "Ask a follow-up or describe a new edit"
                } else {
                    "Add a plant to the bedroom"
                }))
                .desired_rows(3)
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
        self.model_controls(ui);
        if !self.tools.design.problem.is_empty() {
            ui.colored_label(RED, locale::notice(&self.tools.design.problem));
        }
        ui.separator();
        ui.label(title("Try a request"));
        for &request in assistant::EXAMPLES {
            let s = tr(request);
            if ui.button(s).clicked() {
                self.tools.design.request = s.into();
                self.suggest()
            }
        }
        ui.separator();
        self.plugin_menu(ui);
        if self.tools.design.live.is_none() {
            self.connection_panel(ui);
        }
        if ui.button(tr("Style room…    Ctrl+Shift+L")).clicked() {
            self.open_style();
        }
        ui.separator();
        ui.label(sub(
            "Select a piece before using “it”. Each accepted proposal is a single undo step.",
        ));
    }
    pub(in crate::editor) fn review_panel(&mut self, ui: &mut Ui) {
        if self.tools.design.scheme.is_some() {
            ui.add_enabled_ui(!self.style_file_open(), |ui| self.style_panel(ui));
            return;
        }
        if self.tools.design.saved.is_some() {
            self.saved_layouts(ui);
            return;
        }
        let source = self.tools.design.source;
        ui.label(title(match source {
            Source::Suggestion => "Preview changes",
            Source::Agent => "Review agent edits",
            Source::Plugin => "Review plugin changes",
            Source::Trace => "Review traced walls",
        }));
        if self.tools.design.trace.is_some() && self.tools.design.tracing.is_some() {
            self.trace_controls(ui);
            return;
        }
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
            ui.colored_label(RED, tr("Refresh to check your corrections."));
        }
        ui.horizontal(|ui| {
            let wait = self
                .tools
                .design
                .comparison
                .as_ref()
                .is_some_and(|c| c.waiting_to_save());
            let apply = ui
                .add_enabled_ui(self.draft.is_some() && !wait, |ui| primary(ui, "Apply"))
                .inner
                .on_disabled_hover_text(if wait {
                    tr("Waiting for all layouts. Uncheck Keep layouts to apply this one now.")
                } else {
                    tr("Choose an option or refresh the preview.")
                })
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
                    ui.colored_label(RED, locale::notice(&panel.problem));
                }
                for warning in &panel.warnings {
                    ui.colored_label(RED, locale::notice(warning));
                }
                for cmd in panel.commands.iter().take(16) {
                    let label = description(cmd, self.history.project(), self.level);
                    ui.label(&label);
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

fn description(cmd: &Command, project: &Project, index: usize) -> String {
    let l = &project.levels[index];
    let length = |mm| length_text(mm, project.imperial);
    let name = |id: Id| {
        let text = if let Some(i) = l.item(id) {
            tr(&i.name).to_string()
        } else if let Some(r) = l.room(id) {
            r.name.clone()
        } else if let Some((_, o)) = l.opening(id) {
            tr(&format!("{:?}", o.kind)).to_string()
        } else if l.wall(id).is_some() {
            tr("Wall").to_string()
        } else if let Some(n) = l.notes.iter().find(|n| n.id == id) {
            n.text.clone()
        } else {
            String::new()
        };
        format!("{text} #{id}")
    };
    let paint = |color: &Paint| format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
    match cmd {
        Command::Place { kind, .. } => {
            let label = CATALOG
                .iter()
                .find(|q| q.key == kind)
                .map(|q| tr(q.name))
                .or_else(|| {
                    project
                        .custom
                        .iter()
                        .find(|i| i.library_key() == kind)
                        .map(|i| i.name.as_str())
                })
                .unwrap_or(kind);
            format!("{} {label}", tr("Place"))
        }
        Command::Move { id, delta } => {
            let mut label = format!("{} {}", tr("Move"), name(*id));
            for (shift, negative, positive) in [(delta.x, "Left", "Right"), (delta.y, "Up", "Down")]
            {
                if shift.abs() > 0.01 {
                    let distance = if project.imperial {
                        length(shift.abs())
                    } else {
                        format!("{:.0} mm", shift.abs())
                    };
                    label.push_str(&format!(
                        "   ·   {} {distance}",
                        tr(if shift > 0. { positive } else { negative })
                    ))
                }
            }
            label
        }
        Command::Paint { id, color } => format!("{} {}   {}", tr("Paint"), name(*id), paint(color)),
        Command::Finish {
            id,
            part,
            finish,
            color,
        } => {
            let surface = match part {
                SurfacePart::Main => name(*id),
                SurfacePart::Room(room) => format!("{} · {}", name(*id), name(*room)),
                _ => format!("{} · {}", name(*id), tr(&format!("{part:?}"))),
            };
            format!(
                "{surface}   ·   {}   {}",
                tr(finish.map_or("Paint", Finish::label)),
                paint(color)
            )
        }
        Command::PaintSide { id, side, color } => format!(
            "{} {} · {}   {}",
            tr("Paint"),
            name(*id),
            tr(&format!("{side:?}")),
            paint(color)
        ),
        Command::Rotate { id, degrees } => {
            format!("{} {}   {degrees:.0}°", tr("Rotate"), name(*id))
        }
        Command::Fit { id, settings, .. } => format!(
            "{} {}   ·   {} %",
            tr("Change opening"),
            name(*id),
            settings.open
        ),
        Command::Configure { id, settings } => match settings {
            Construction::Cabinet(c) => format!(
                "{} {}   ·   {} {}",
                tr("Configure"),
                name(*id),
                c.bays.len(),
                tr("Compartments")
            ),
            _ => format!("{} {}", tr("Configure"), name(*id)),
        },
        Command::Resize {
            id,
            width,
            depth,
            height,
        } => format!(
            "{} {}   {} × {} × {}",
            tr("Resize"),
            name(*id),
            length(*width),
            length(*depth),
            length(*height)
        ),
        Command::Delete { id } => format!("{} {}", tr("Delete"), name(*id)),
        Command::Note { text, .. } => format!("{}   {text}", tr("Add a note")),
        Command::SaveLayout { id, name: layout } => {
            format!("{} · {} · {layout}", tr("Save layout"), name(*id))
        }
        Command::RestoreLayout {
            id,
            name: layout,
            finishes,
        } => format!(
            "{} · {} · {layout} · {}",
            tr("Apply layout"),
            name(*id),
            tr(if *finishes {
                "With finishes"
            } else {
                "Furniture only"
            })
        ),
        Command::Rename { id, name: new_name } => {
            format!("{} {} → {new_name}", tr("Rename"), name(*id))
        }
        Command::AddRoom { .. } => tr("Draw a room").into(),
        Command::AddMeasuredRoom { clear, .. } => format!(
            "{}   {} × {}",
            tr("Draw a room"),
            length(clear.x.abs()),
            length(clear.y.abs())
        ),
        Command::AddWall {
            a,
            b,
            thickness,
            openings,
        } => format!(
            "{}   {} × {:.0} mm   ·   {} {}",
            tr("Wall"),
            length(a.distance(*b)),
            thickness.unwrap_or(THICKNESS),
            openings.len(),
            tr(if openings.len() == 1 {
                "opening"
            } else {
                "openings"
            })
        ),
        Command::CutFloor { id, .. } => format!("{}   {}", tr("Cut floor"), name(*id)),
        Command::AddFloor { name, .. } => format!("{}   {name}", tr("Draw a floor")),
        Command::Open {
            wall, kind, width, ..
        } => format!(
            "{} {}   {} · {}",
            tr("Add"),
            tr(&format!("{kind:?}")),
            length(*width),
            name(*wall)
        ),
    }
}
