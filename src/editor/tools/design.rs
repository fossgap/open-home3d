use super::*;
mod comparison;
mod conversation;
pub(super) use conversation::Task;
mod saved;
mod scheme;
mod trace;
use home_model::assistant::{self, Proposal};
#[derive(Default)]
pub(super) struct Panel {
    pub review: bool,
    pub(super) live_view: Option<LiveView>,
    chat: conversation::Chat,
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
// A live tool result is display state, never an approved editor transaction.
pub(super) struct LiveView {
    draft: Option<Project>,
    plan: PlanState,
    selection: Vec<Id>,
    edits: usize,
    shown: Instant,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Source {
    #[default]
    Plugin,
    Trace,
    Agent,
    Suggestion,
    Commands,
    Chat,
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
        panel.proposal = command_text(&ready.commands, source);
        panel.commands = ready.commands;
        panel.problem.clear();
        panel.warnings = ready.warnings;
        self.draft = Some(ready.draft);
        self.plan.refit_preview();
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
    pub(super) fn command_list(&mut self) {
        self.set_tool(Tool::Select);
        self.sidebar = true;
        let panel = &mut self.tools.design;
        panel.review = true;
        panel.previous_fit = Some(std::mem::take(&mut self.plan));
        panel.proposal.clear();
        panel.commands.clear();
        panel.problem.clear();
        panel.warnings.clear();
        panel.source = Source::Commands;
    }
    fn enter_commands(&mut self, ui: &mut Ui) {
        ui.label(title("Review commands"));
        ui.label(sub(
            "Paste a JSON command list for this floor. It stays on this device.",
        ));
        ui.horizontal(|ui| {
            if primary(ui, "Preview changes").clicked() {
                let proposal =
                    serde_json::from_str(&self.tools.design.proposal).map_err(storage::err);
                self.show_proposal(proposal, Source::Commands);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                self.end_preview(false);
            }
        });
        if !self.tools.reviewing() || self.draft.is_some() {
            return;
        }
        let panel = &mut self.tools.design;
        if !panel.problem.is_empty() {
            ui.colored_label(RED, locale::notice(&panel.problem));
        }
        egui::ScrollArea::vertical()
            .id_salt("commands-input")
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut panel.proposal)
                        .char_limit(1024 * 1024)
                        .code_editor()
                        .desired_rows(12)
                        .desired_width(f32::INFINITY),
                );
            });
    }
    pub(in crate::editor) fn propose(&mut self, result: Result<Vec<Command>>) {
        self.show_proposal(result, Source::Plugin)
    }
    fn preview_chat_edits(&mut self, draft: crate::chat::Draft) {
        let ready = draft.ready;
        self.tools.design.comparison = draft.plan.and_then(|plan| {
            comparison::Comparison::start(
                self.history.project(),
                &ready.draft,
                self.level,
                &ready.commands,
                plan,
            )
        });
        self.show_ready(ready, Source::Chat);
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
        if apply {
            let Some(draft) = self.draft.take() else {
                return;
            };
            if let Err(message) = self.history.commit("Apply design proposal", draft) {
                // A history size limit can reject even valid geometry. Keep
                // the review and never report a failed commit as approved.
                panel.problem = message;
                self.draft = self
                    .history
                    .project()
                    .preview(self.level, &panel.commands)
                    .ok();
                self.refresh();
                return;
            }
        }
        if panel.source == Source::Chat {
            panel.chat.reviewed(apply, panel.commands.len());
        }
        panel.review = false;
        panel.trace = None;
        panel.comparison = None;
        panel.problem.clear();
        panel.proposal.clear();
        panel.commands.clear();
        if apply {
            panel.previous_fit = None;
            self.refresh();
            if saved > 0 {
                self.message(locale::with_value(
                    "Saved {value} layouts. Compare with Ctrl+L.",
                    saved,
                ));
            } else {
                self.message("Changes applied. Undo with Ctrl+Z.");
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
    // Only external processes need a bridge. The in-app assistant calls the
    // same editor directly and never opens a listening socket.
    pub(in crate::editor) fn external_tools_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(tr("External tools"), |ui| {
            ui.set_max_width(265.);
            ui.label(sub("Share unsaved geometry, names and prices with a trusted local client. Edits require your review."));
            if ui.add_enabled(!self.tools.waiting(), egui::Button::new(tr("Copy MCP connection settings"))).clicked() {
                ui.close();
                let panel = &mut self.tools.design;
                if panel.live.is_none() {
                    match crate::mcp::live::Session::start(self.history.project(), self.history.revision()) {
                        Ok(session) => panel.live = Some(session),
                        Err(error) => { self.fail(error); return; }
                    }
                }
                if let Some(session) = &panel.live {
                    let exe = std::env::current_exe().unwrap_or_else(|_| "open-home3d".into());
                    let config = serde_json::json!({"mcpServers":{"home":{"command":exe,"args":["mcp","--live",session.path]}}});
                    ui.ctx().copy_text(config.to_string());
                    self.message("Live MCP settings copied.");
                }
            }
            if self.tools.design.live.is_some() {
                ui.label(sub("Sharing this window’s edits. Changing homes disconnects the session."));
                if ui.button(tr("Disconnect")).clicked() {
                    ui.close();
                    self.tools.design.live = None;
                    self.tools.design.inbox = None;
                    self.poll_proposal();
                    self.message("Live MCP disconnected.");
                }
            }
        });
    }

    pub(in crate::editor) fn assistant(&mut self, ui: &mut Ui) {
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
        if !self.tools.reviewing() {
            self.chat_panel(ui, false);
        }
    }
    pub(in crate::editor) fn review_panel(&mut self, ui: &mut Ui) {
        if self.tools.live_chat() && !self.tools.design.review {
            self.chat_panel(ui, false);
            return;
        }
        if self.tools.design.scheme.is_some() {
            ui.add_enabled_ui(!self.style_file_open(), |ui| self.style_panel(ui));
            return;
        }
        if self.tools.design.saved.is_some() {
            self.saved_layouts(ui);
            return;
        }
        let source = self.tools.design.source;
        if source == Source::Commands && self.tools.design.commands.is_empty() {
            self.enter_commands(ui);
            return;
        }
        if source == Source::Chat {
            self.chat_panel(ui, true);
            return;
        }
        ui.label(title(match source {
            Source::Chat | Source::Suggestion => "Preview changes",
            Source::Commands => "Review commands",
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
                    Command::AddFront { .. } => 1,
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

// Chat displays a read-only inspection. All other command entry points
// keep the exact replayable JSON, including the original patch data.
fn command_text(commands: &[Command], source: Source) -> String {
    if source != Source::Chat
        || !commands.iter().any(|c| {
            matches!(
                c,
                Command::BuildFurniture { .. } | Command::Cover { .. } | Command::FitVanity { .. }
            )
        })
    {
        return serde_json::to_string_pretty(commands).unwrap();
    }
    fn summarize(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(o) => {
                for (key, value) in o {
                    if key == "swatch" && !value.is_null() {
                        *value = serde_json::Value::String(tr("Photo sample").to_owned());
                    } else {
                        summarize(value);
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(summarize),
            _ => (),
        }
    }
    let mut shown = serde_json::to_value(commands).unwrap();
    summarize(&mut shown);
    serde_json::to_string_pretty(&shown).unwrap()
}

#[test]
fn product_command_text_preserves_measurements_but_only_replay_contains_pixels() {
    let patch =
        home_model::furniture::Swatch::from_rgb_patch(&image::RgbaImage::new(128, 128)).unwrap();
    let commands = vec![Command::Cover {
        id: 21,
        part: SurfacePart::Main,
        material: Box::new(
            serde_json::from_value(serde_json::json!({
                "finish":"oak", "color":[0,0,0], "size_mm":[900,140], "swatch":patch,
                "product":{"name":"Graphite","sample":{"rgb":[0,0,0]}}
            }))
            .unwrap(),
        ),
    }];
    let details = command_text(&commands, Source::Chat);
    let replay = command_text(&commands, Source::Commands);
    assert!(details.contains("Graphite") && details.contains("900") && details.len() < 1024);
    assert!(replay.len() > 65536);
    let decoded: Vec<Command> = serde_json::from_str(&replay).unwrap();
    assert_eq!(
        serde_json::to_value(decoded).unwrap(),
        serde_json::to_value(commands).unwrap()
    );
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
        Command::BuildFurniture {
            id,
            design,
            catalogue,
            ..
        } => {
            let count = design.parts.iter().map(|p| p.count).sum::<usize>();
            let mut s = format!(
                "{} {}   ·   {}",
                tr(if id.is_some() {
                    "Revise furniture"
                } else {
                    "Build furniture"
                }),
                design.name,
                if count == 1 {
                    tr("1 part").to_owned()
                } else {
                    locale::with_value("{value} parts", count)
                }
            );
            if *catalogue {
                s.push_str(&format!("   ·   {}", tr("Add to library")));
            }
            s
        }
        Command::Place {
            kind, elevation, ..
        } => {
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
            let mut action = format!("{} {label}", tr("Place"));
            if let Some(height) = elevation {
                action.push_str(&format!("   ·   {} {}", tr("Elevation"), length(*height)));
            }
            action
        }
        Command::Position {
            id,
            at,
            angle,
            elevation,
        } => {
            let mut action = format!(
                "{} {}   ·   {}, {}",
                tr("Move"),
                name(*id),
                length(at.x),
                length(at.y)
            );
            if let Some(a) = angle {
                action.push_str(&format!("   ·   {a:.1}°"));
            }
            if let Some(z) = elevation {
                action.push_str(&format!("   ·   {} {}", tr("Elevation"), length(*z)));
            }
            action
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
        Command::SetOpening {
            id,
            offset,
            width,
            height,
            sill,
            ..
        } => format!(
            "{} {}   {} × {}   ·   {} {}   ·   {} {}",
            tr("Change opening"),
            name(*id),
            length(*width),
            length(*height),
            tr("Sill"),
            length(*sill),
            tr("Position"),
            length(*offset)
        ),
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
        Command::TileSize { id, size } => {
            format!("{} · {} × {}", name(*id), length(size.x), length(size.y))
        }
        Command::Cover { id, part, material } => {
            let mut line = match part {
                SurfacePart::Room(room) => format!("{} · {}", name(*room), name(*id)),
                SurfacePart::Main => name(*id),
                _ => format!("{} · {}", name(*id), tr(&format!("{part:?}"))),
            };
            line.push_str(&format!(" · {}", material.product.name));
            if let Some([a, b]) = material.size_mm {
                line.push_str(&format!(" · {} × {}", length(a), length(b)));
            }
            if let Some(sample) = &material.product.sample {
                let [r, g, b] = sample.rgb;
                line.push_str(&format!(
                    " · {} #{r:02X}{g:02X}{b:02X}",
                    tr("Sampled colour")
                ));
            } else {
                line.push_str(&format!(" · {}", tr("Estimated appearance")));
            }
            if material.product.provisional {
                line.push_str(&format!(" · {}", tr("Provisional")));
            }
            line
        }
        Command::FitVanity { id, spec } => {
            let [w, d, h] = spec.cabinet_mm;
            let mut line = format!(
                "{} → {} · {} × {} × {} · {} {}",
                name(*id),
                spec.product.name,
                length(w as f64),
                length(d as f64),
                length(h as f64),
                spec.drawer_rows as usize * spec.drawer_columns,
                tr("Drawers")
            );
            if let Some(sample) = &spec.product.sample {
                let [r, g, b] = sample.rgb;
                line.push_str(&format!(
                    " · {} #{r:02X}{g:02X}{b:02X}",
                    tr("Sampled colour")
                ));
            } else {
                line.push_str(&format!(" · {}", tr("Estimated appearance")));
            }
            if spec.product.provisional {
                line.push_str(&format!(" · {}", tr("Provisional")));
            }
            line
        }
        Command::Keynote { code, text, .. } => format!("{code} · {text}"),
        Command::Connect { name, .. } => format!("{}   {name}", tr("Connect fixtures")),
        Command::Reroute { id, .. } => format!("{}   {}", tr("Adjust service line"), name(*id)),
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
        Command::AddFront {
            a,
            b,
            height,
            settings,
            ..
        } => format!(
            "{}   {} × {}   ·   {} %",
            tr("Fitted front"),
            length(a.distance(*b)),
            length(*height),
            settings.open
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
        Command::SetFloorVisible { id, visible } => format!(
            "{} · {} · {}",
            name(*id),
            tr("Floor"),
            tr(if *visible { "Visible" } else { "Hidden" })
        ),
        Command::SetOutdoor { id, outdoor } => format!(
            "{} · {}",
            name(*id),
            tr(if *outdoor {
                "Outdoor area"
            } else {
                "Indoor area"
            })
        ),
        Command::SetCeiling {
            height,
            align_walls,
        } => {
            let mut label = format!("{} {}", tr("Ceiling height"), length(*height));
            if *align_walls {
                label.push_str(&format!(" · {} {}", tr("Walls"), length(*height)));
            }
            label
        }
        Command::PlanInfo {
            project,
            level_name,
            north,
        } => [
            Some(tr("Plan details").to_owned()),
            project.clone(),
            level_name.clone(),
            north.map(|n| format!("{} {n}°", tr("North"))),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · "),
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
