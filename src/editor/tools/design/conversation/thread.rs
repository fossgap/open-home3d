use super::*;
use egui::{Align, Frame, ScrollArea};

fn summary(ui: &mut Ui, editor: &Editor) {
    let changes = &editor.tools.design.commands;
    ui.add_space(6.);
    egui::Frame::new()
        .fill(PAPER)
        .inner_margin(9)
        .corner_radius(5)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr("Pending edits"))
                    .font(bold(14.))
                    .color(INK),
            );
            for change in changes.iter().take(4) {
                let text = description(change, editor.history.project(), editor.level);
                ui.label(RichText::new(text).size(13.5).color(
                    if matches!(change, Command::Delete { .. }) {
                        RED
                    } else {
                        INK
                    },
                ));
            }
            if changes.len() > 4 {
                ui.label(sub(locale::with_value(
                    "See all {value} edits in Details.",
                    changes.len(),
                )));
            }
        });
}

impl Chat {
    pub(super) fn draw(
        &mut self,
        editor: &mut Editor,
        ui: &mut Ui,
        settings: &mut Settings,
        review: bool,
    ) -> Action {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        if settings.editing() {
            settings.draw(ui);
            if let Some(name) = settings.forget_chats.take() {
                self.chats.retain(|scope, _| scope.0 != name);
            }
            return Action::None;
        }
        let profile = settings.profile();
        let scope = (
            profile.name.clone(),
            profile.base_url.clone(),
            profile.model.clone(),
            profile.tools,
        );
        self.active = Some(scope);
        if ui.is_enabled()
            && let Some(draft) = self.collect(editor, ui.ctx())
        {
            ui.ctx().request_repaint();
            return Action::Preview(Box::new(draft));
        }
        let busy = self.pending.is_some();
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if busy && escape {
            self.stop();
            return Action::None;
        }
        if review {
            let action = self.review_bar(editor, ui, busy);
            if !matches!(action, Action::None) {
                return action;
            }
            if escape {
                if self.details {
                    self.details = false;
                } else {
                    return Action::Discard;
                }
            }
            if self.details {
                self.review_detail(editor, ui);
                return Action::None;
            }
        } else {
            ui.add_enabled_ui(!busy, |ui| {
                settings.header(ui);
            });
            if settings.editing() {
                return Action::None;
            }
            // Switch the whole thread with the provider before painting or
            // accepting input. Never send text from the previous provider.
            let p = settings.profile();
            self.active = Some((p.name.clone(), p.base_url.clone(), p.model.clone(), p.tools));
            ui.add_enabled_ui(!busy, |ui| {
                self.session().header(ui);
            });
        }
        let original = review && editor.draft.is_none();
        let profile = settings.profile();
        let thread = self.session().current();
        ui.separator();
        let mut send = false;
        let mut stop = false;
        let w = ui.available_width();
        let bottom = if review { 114. } else { 136. };
        let h = (ui.available_height() - bottom).max(64.);
        ScrollArea::vertical()
            .id_salt(("chat-log", thread.id))
            .max_height(h)
            .auto_shrink([false, false])
            .stick_to_bottom(!thread.entries.is_empty())
            .show(ui, |ui| {
                ui.set_min_width((w - 16.).max(100.));
                if thread.entries.is_empty() {
                    thread.welcome(editor, ui, profile, h);
                } else {
                    send = thread.turns(ui, busy, review);
                    if review && !original {
                        summary(ui, editor);
                    }
                }
                if thread.jump {
                    ui.scroll_to_cursor(Some(Align::BOTTOM));
                    thread.jump = false;
                }
            });
        ui.separator();
        if !review {
            let floor = &editor.history.project().levels[editor.level];
            let context = if !profile.tools {
                tr("Chat only").to_owned()
            } else if let Some(&id) = editor.selection.first() {
                let name = floor
                    .items
                    .iter()
                    .find(|i| i.id == id)
                    .map(|i| i.name.as_str())
                    .or_else(|| floor.room(id).map(|r| r.name.as_str()))
                    .unwrap_or(tr("Selection"));
                let more = if editor.selection.len() > 1 {
                    format!("  +{}", editor.selection.len() - 1)
                } else {
                    String::new()
                };
                format!("{}   ·   {name} #{id}{more}", floor.name)
            } else {
                floor.name.clone()
            };
            ui.add(egui::Label::new(sub(&context)).truncate())
                .on_hover_text(context);
        }
        ui.add_enabled_ui(!original, |ui| {
            let (submit, interrupt) = thread.input(ui, profile, busy, review);
            send |= submit;
            stop = interrupt;
        });
        if stop {
            self.stop();
        } else if send && !busy && !original {
            self.send(editor, settings, review);
            ui.ctx().request_repaint();
        }
        Action::None
    }

    fn review_bar(&mut self, editor: &mut Editor, ui: &mut Ui, busy: bool) -> Action {
        let panel = &editor.tools.design;
        let count = panel.commands.len();
        let original = editor.draft.is_none();
        let wait = panel
            .comparison
            .as_ref()
            .is_some_and(|c| c.waiting_to_save());
        let mut action = Action::None;
        ui.horizontal(|ui| {
            ui.label(title("Preview changes"));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let label = if self.details {
                    tr("Chat").to_owned()
                } else {
                    format!("{} ({count})", tr("Details"))
                };
                if ui.button(label).clicked() {
                    self.details = !self.details;
                }
            });
        });
        let deletes = panel
            .commands
            .iter()
            .filter(|cmd| matches!(cmd, Command::Delete { .. }))
            .count();
        if deletes > 0 {
            ui.colored_label(
                RED,
                locale::with_value("Marked for deletion   {value}", deletes),
            );
        }
        if !panel.problem.is_empty() {
            ui.colored_label(RED, locale::notice(&panel.problem));
        }
        if !panel.warnings.is_empty() && !self.details {
            ui.colored_label(RED, tr("Check the warnings in Details before applying."));
        }
        if wait {
            ui.label(sub("Finding other layouts…"));
            // Collect the alternatives even while the user is reading chat.
            if let Some(c) = &mut editor.tools.design.comparison
                && c.collect()
            {
                ui.ctx().request_repaint_after(Duration::from_millis(32));
            }
        } else if original && panel.comparison.is_some() {
            ui.label(sub("Current layout. Choose an option to preview."));
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled_ui(!original && !wait && !busy, |ui| primary(ui, "Apply"))
                .inner
                .clicked()
            {
                action = Action::Apply;
            }
            if ui
                .add_enabled(!busy, egui::Button::new(tr("Discard")))
                .clicked()
            {
                action = Action::Discard;
            }
            if editor.tools.design.comparison.is_none() {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(tr(if original {
                            "Show preview"
                        } else {
                            "Show original"
                        })),
                    )
                    .clicked()
                {
                    std::mem::swap(&mut self.original, &mut editor.draft);
                    editor.refresh();
                }
            } else if !self.details && ui.button(tr("Layouts")).clicked() {
                self.details = true;
            }
        });
        action
    }

    fn review_detail(&mut self, editor: &mut Editor, ui: &mut Ui) {
        ui.separator();
        ScrollArea::vertical()
            .id_salt("chat-review")
            .show(ui, |ui| {
                ui.add_enabled_ui(self.pending.is_none(), |ui| editor.layout_options(ui));
                let panel = &editor.tools.design;
                for warning in &panel.warnings {
                    ui.colored_label(RED, locale::notice(warning));
                }
                if panel.commands.is_empty() {
                    return;
                }
                for (index, cmd) in panel.commands.iter().enumerate() {
                    let label = description(cmd, editor.history.project(), editor.level);
                    ui.label(format!("{}. {label}", index + 1));
                }
                ui.collapsing(tr("Commands"), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(&panel.proposal).monospace().size(12.))
                            .wrap()
                            .selectable(true),
                    );
                });
            });
    }
}

impl Sessions {
    fn header(&mut self, ui: &mut Ui) {
        self.current();
        let mut chosen = None;
        let mut remove = false;
        ui.horizontal(|ui| {
            let current = self.threads.len() - 1;
            ui.menu_button(tr("Chats"), |ui| {
                ui.set_max_width(268.);
                ScrollArea::vertical().max_height(232.).show(ui, |ui| {
                    for (n, item) in self.threads.iter().enumerate().rev() {
                        let label = item.entries.first().map_or_else(
                            || tr("New chat").to_owned(),
                            |t| {
                                t.exchange
                                    .question
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .chars()
                                    .take(42)
                                    .collect()
                            },
                        );
                        if ui.selectable_label(n == current, label).clicked() {
                            chosen = Some(n);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                ui.label(sub("Chats stay in memory for this home."));
                if ui
                    .add_enabled(
                        !self.current().entries.is_empty(),
                        egui::Button::new(tr("Copy chat")),
                    )
                    .clicked()
                {
                    let text = self
                        .current()
                        .entries
                        .iter()
                        .map(|t| {
                            format!(
                                "{}\n{}\n\n{}\n{}\n{}",
                                tr("You"),
                                t.exchange.question,
                                tr("Assistant"),
                                t.exchange.answer,
                                t.status.label()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    ui.ctx().copy_text(text);
                    ui.close();
                }
                if ui.button(tr("Delete chat")).clicked() {
                    remove = true;
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr("New chat")).clicked() {
                    let thread = self.current();
                    if thread.entries.is_empty() && thread.text.is_empty() {
                        thread.focus = true;
                    } else {
                        self.new_chat();
                    }
                }
            });
        });
        if remove {
            self.threads.pop();
        }
        if let Some(index) = chosen {
            let mut selected = self.threads.remove(index);
            selected.focus = true;
            self.threads.push(selected);
        }
    }
}

impl Thread {
    fn welcome(&mut self, editor: &Editor, ui: &mut Ui, profile: &Profile, height: f32) {
        ui.add_space(6.);
        ui.label(title(if profile.tools {
            "What would you like to change?"
        } else {
            "Ask a design question"
        }));
        let privacy =
            "Sending shares this chat and the design details the model requests, including prices.";
        if profile.tools && height < 265. {
            ui.label(sub(privacy));
        } else {
            ui.label(sub(if profile.tools {
                "Ask about this floor or describe a change. You can refine a preview before applying it."
            } else {
                "Only your chat and preferences are shared. The model cannot see the design."
            }));
        }
        ui.add_space(5.);
        let example = if !editor.selection.is_empty() {
            "What can I change about this selection?"
        } else {
            "Which room has the most space?"
        };
        let examples = if profile.tools {
            [
                example,
                "Add a plant to the bedroom",
                "Suggest a new living room layout",
            ]
        } else {
            [
                "How can I make a room feel larger?",
                "Suggest a palette for a sunny room",
                "How much space does a dining table need?",
            ]
        };
        let count = if height < 175. {
            1
        } else if height < 235. {
            2
        } else {
            3
        };
        for request in examples.into_iter().take(count) {
            if ui.button(tr(request)).clicked() {
                self.text = tr(request).into();
                self.focus = true;
            }
        }
        ui.add_space(9.);
        if profile.tools && height >= 265. {
            ui.label(sub(privacy));
        }
    }

    fn input(&mut self, ui: &mut Ui, profile: &Profile, busy: bool, review: bool) -> (bool, bool) {
        let mut submit = false;
        let mut interrupt = false;
        let hint = if review {
            "Ask for a revision…"
        } else if profile.tools {
            "Ask about your home…"
        } else {
            "Message this model…"
        };
        let id = ui.make_persistent_id(("message", self.id));
        let focused = ui.memory(|m| m.has_focus(id));
        if focused && !busy && ui.is_enabled() {
            submit = ui.input_mut(|i| {
                i.modifiers.is_none() && i.consume_key(egui::Modifiers::NONE, Key::Enter)
            });
        }
        ScrollArea::vertical()
            .id_salt("chat-input")
            .auto_shrink([false, false])
            .max_height(60.)
            .min_scrolled_height(48.)
            .show(ui, |ui| {
                let edit = egui::TextEdit::multiline(&mut self.text)
                    .id(id)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .char_limit(16 * 1024)
                    .hint_text(RichText::new(tr(hint)).color(MUTED))
                    .return_key(egui::KeyboardShortcut::new(
                        egui::Modifiers::SHIFT,
                        Key::Enter,
                    ));
                let response = ui
                    .add(edit)
                    .on_hover_text(tr("Enter to send. Shift+Enter for a new line."));
                if self.focus && ui.is_enabled() {
                    response.request_focus();
                    self.focus = false;
                }
            });
        ui.horizontal(|ui| {
            if review {
                ui.label(sub("Preview only"));
            } else if profile.tools {
                ui.checkbox(&mut self.read_only, tr("Read only"))
                    .on_hover_text(tr("Ask for advice without allowing edits."));
            } else {
                ui.label(sub("Editor tools off"));
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if busy {
                    interrupt = ui.button(tr("Stop")).clicked();
                } else {
                    submit |= ui
                        .add_enabled_ui(!self.text.trim().is_empty(), |ui| primary(ui, "Send"))
                        .inner
                        .clicked();
                }
            });
        });
        (submit, interrupt)
    }

    fn turns(&mut self, ui: &mut Ui, busy: bool, review: bool) -> bool {
        let mut retry = false;
        let mut edit = None;
        let len = self.entries.len();
        for (index, t) in self.entries.iter().enumerate() {
            ui.push_id(index, |ui| {
                ui.add_space(5.);
                Frame::new()
                    .fill(LIGHT)
                    .inner_margin(10)
                    .corner_radius(6)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(tr("You")).font(bold(13.)).color(NAVY));
                        ui.add(
                            egui::Label::new(RichText::new(&t.exchange.question).color(INK))
                                .wrap()
                                .selectable(true),
                        );
                    });
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Assistant")).font(bold(14.)).color(INK));
                    if t.status == Status::Running {
                        ui.spinner();
                    }
                    if t.tokens > 0 {
                        ui.label(sub(locale::with_value("{value} tokens", t.tokens)));
                    }
                });
                if !t.tools.is_empty() {
                    let latest = t.tools.last().unwrap();
                    let name = tool_name(&latest.0);
                    let label = format!("{}  ·  {}", t.tools.len(), tr(name));
                    ui.collapsing(sub(label), |ui| {
                        for (name, error) in &t.tools {
                            ui.label(sub(tool_name(name)));
                            if let Some(e) = error {
                                ui.colored_label(RED, locale::notice(e));
                            }
                        }
                    });
                }
                if !t.exchange.answer.is_empty() {
                    message(ui, &t.exchange.answer);
                }
                match &t.status {
                    Status::Failed(error) => {
                        ui.colored_label(RED, locale::notice(error));
                    }
                    Status::Running if t.exchange.answer.is_empty() => {
                        ui.label(sub("Waiting for the model…"));
                    }
                    Status::Running => {}
                    Status::Answered if t.read_only => {}
                    other => {
                        ui.label(sub(other.label()));
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().button_padding = vec2(6., 3.);
                    ui.spacing_mut().interact_size.y = 23.;
                    if !busy
                        && self.text.is_empty()
                        && index + 1 == len
                        && matches!(
                            t.status,
                            Status::Stopped | Status::Failed(_) | Status::Answered
                        )
                        && (!review || t.status != Status::Answered)
                        && ui.small_button(tr("Retry")).clicked()
                    {
                        retry = true;
                    }
                    if !busy && ui.small_button(tr("Edit prompt")).clicked() {
                        edit = Some(t.exchange.question.clone());
                    }
                    if !t.exchange.answer.is_empty() && ui.small_button(tr("Copy")).clicked() {
                        ui.ctx().copy_text(t.exchange.answer.clone());
                    }
                });
            });
        }
        if let Some(prompt) = edit {
            self.text = prompt;
            self.focus = true;
        }
        if retry && let Some(previous) = self.entries.pop() {
            self.text = previous.exchange.question;
            self.read_only = previous.read_only;
        }
        retry
    }
}

impl Status {
    fn label(&self) -> &'static str {
        tr(match self {
            Self::Running => "Waiting for the model…",
            Self::Failed(_) => "Request failed",
            Self::Stopped => "Stopped. No edits were applied.",
            Self::PendingReview => "Waiting for your approval",
            Self::Superseded => "Revised in a later preview",
            Self::Applied => "Changes applied",
            Self::Declined => "Preview discarded",
            Self::Answered => "No changes proposed",
        })
    }
}

fn tool_name(name: &str) -> &'static str {
    match name {
        "get_project" => "Read floor plan",
        "inspect_objects" => "Inspected objects",
        "get_estimate" => "Checked estimate",
        "list_catalog" => "Searched library",
        "plan_layout" => "Planned layout",
        "describe_edit" => "Checked editing options",
        "propose_edits" => "Checked proposed changes",
        _ => "Unavailable tool",
    }
}

// Render common Markdown directly as selectable text. Never resolve a
// provider's images, URLs or HTML, even when the response arrives in pieces.
fn message(ui: &mut Ui, text: &str) {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    let mut code = false;
    for (n, line) in text.lines().enumerate() {
        if line.starts_with("```") {
            code = !code;
            continue;
        }
        if n > 0 && !job.text.is_empty() {
            job.append("\n", 0., TextFormat::default());
        }
        let mut line = line;
        let heading = line.starts_with('#') && line.trim_start_matches('#').starts_with(' ');
        if heading {
            line = line.trim_start_matches('#').trim_start();
        }
        let mut strong = false;
        let mut inline = false;
        while !line.is_empty() {
            if !code && line.starts_with("**") {
                strong = !strong;
                line = &line[2..];
                continue;
            }
            if !code && line.starts_with('`') {
                inline = !inline;
                line = &line[1..];
                continue;
            }
            let end = if code {
                line.len()
            } else {
                line.find(['*', '`']).unwrap_or(line.len()).max(1)
            };
            let format = TextFormat {
                font_id: if code || inline {
                    FontId::monospace(13.)
                } else if heading || strong {
                    bold(15.)
                } else {
                    FontId::proportional(15.)
                },
                color: INK,
                background: if code || inline {
                    PAPER
                } else {
                    Color::TRANSPARENT
                },
                ..Default::default()
            };
            job.append(&line[..end], 0., format);
            line = &line[end..];
        }
    }
    ui.add(egui::Label::new(job).wrap().selectable(true));
}
