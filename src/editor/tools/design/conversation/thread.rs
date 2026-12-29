use super::*;
use egui::{Align, Frame, ScrollArea};

fn is_floor_build(changes: &[Command]) -> bool {
    changes.len() > 4
        && changes
            .iter()
            .any(|change| matches!(change, Command::AddRoom { .. } | Command::AddWall { .. }))
}

// A proposal can replace a temporary component created in an earlier batch.
// Warn about deletions from the user's project, not those intermediate objects.
fn deletes_existing(change: &Command, original: &Level) -> bool {
    matches!(change, Command::Delete { id } if original.layer(*id).is_some())
}

#[test]
fn deletion_notice_only_counts_objects_owned_by_the_original_floor() {
    let source = Project::example();
    let floor = &source.levels[0];
    assert!(deletes_existing(
        &Command::Delete {
            id: floor.items[0].id
        },
        floor
    ));
    assert!(deletes_existing(
        &Command::Delete {
            id: floor.walls[0].id
        },
        floor
    ));
    assert!(!deletes_existing(
        &Command::Delete { id: source.next_id },
        floor
    ));
}

fn floor_summary(ui: &mut Ui, editor: &Editor) {
    let floor = editor.floor();
    let imperial = editor.project().imperial;
    let rooms = floor
        .rooms
        .iter()
        .filter(|room| !room.floor_hidden && !room.outdoor)
        .count();
    let openings: usize = floor.walls.iter().map(|w| w.openings.len()).sum();
    let routes = floor
        .notes
        .iter()
        .filter(|n| n.connection.is_some())
        .count();
    let codes = floor.notes.iter().filter(|n| n.code.is_some()).count();
    let indoor = editor.scene.through_cuts().level_area(floor);
    let outdoor = floor.outdoor_area();
    ui.label(
        RichText::new(tr("Floor after edits"))
            .font(bold(14.))
            .color(INK),
    );
    let metric = |ui: &mut Ui, label: &'static str, value: String| {
        ui.label(
            RichText::new(format!("{}   {value}", tr(label)))
                .size(13.5)
                .color(INK),
        );
    };
    metric(ui, "Indoor area", area_text(indoor, imperial));
    if outdoor > 0. {
        metric(ui, "Outdoor area", area_text(outdoor, imperial));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.;
        metric(ui, "Rooms", rooms.to_string());
        metric(ui, "Openings", openings.to_string());
        metric(ui, "Placed items", floor.items.len().to_string());
    });
    if routes + codes > 0 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 14.;
            metric(ui, "Service lines", routes.to_string());
            metric(ui, "Legend entries", codes.to_string());
        });
    }
}

fn summary(ui: &mut Ui, editor: &Editor, materials: &mut finishes::Textures) {
    let changes = &editor.tools.design.commands;
    ui.add_space(6.);
    egui::Frame::new()
        .fill(PAPER)
        .inner_margin(9)
        .corner_radius(5)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if is_floor_build(changes) {
                floor_summary(ui, editor);
            } else {
                ui.label(
                    RichText::new(tr("Pending edits"))
                        .font(bold(14.))
                        .color(INK),
                );
                if !finishes::show(ui, materials, editor) {
                    let base = editor.history.project();
                    for change in changes.iter().take(4) {
                        let text = description(change, base, editor.level);
                        let color = if deletes_existing(change, &base.levels[editor.level]) {
                            RED
                        } else {
                            INK
                        };
                        ui.label(RichText::new(text).size(13.5).color(color));
                    }
                }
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
    pub(super) fn draw_settings(&mut self, ui: &mut Ui, settings: &mut Settings) {
        settings.draw(ui);
        if let Some((name, delete)) = settings.forget_chats.take()
            && self.forget(&name, delete).is_err()
        {
            settings.error = "Could not delete the saved chats.".into();
        }
    }

    pub(super) fn draw(
        &mut self,
        editor: &mut Editor,
        ui: &mut Ui,
        settings: &mut Settings,
        review: bool,
    ) -> Action {
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        if settings.editing() {
            self.draw_settings(ui, settings);
            return Action::None;
        }
        let profile = settings.profile();
        let scope = (
            profile.name.clone(),
            profile.base_url.clone(),
            profile.model.clone(),
            profile.tools,
        );
        self.activate(scope, editor.path.as_deref());
        let escape = ui.is_enabled() && ui.input(|i| i.key_pressed(Key::Escape));
        if self.pending.is_some() && escape {
            self.stop();
            return Action::None;
        }
        if ui.is_enabled()
            && let Some(draft) = self.collect(editor, ui.ctx())
        {
            ui.ctx().request_repaint();
            return Action::Preview(Box::new(draft));
        }
        let busy = self.pending.is_some();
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
            self.activate(
                (p.name.clone(), p.base_url.clone(), p.model.clone(), p.tools),
                editor.path.as_deref(),
            );
            ui.add_enabled_ui(!busy, |ui| {
                self.session().header(ui);
            });
            if !self.session().restore(ui) {
                return Action::None;
            }
        }
        self.session().show_warning(ui);
        let mut live = !self.hide_live;
        let original = review && editor.draft.is_none();
        let profile = settings.profile();
        let piece = &mut self.piece;
        let materials = &mut self.materials;
        let thread = self
            .chats
            .entry(self.active.clone().unwrap())
            .or_default()
            .current();
        thread.poll_image(ui.ctx());
        ui.separator();
        let mut send = false;
        let mut stop = false;
        let w = ui.available_width();
        let bottom = 149. + thread.image_height();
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
                    send = thread.turns(ui, busy, review, &mut self.image_view);
                    // A small assembly such as a drain should not displace
                    // the floor summary. Its close-up stays available in Details.
                    if !is_floor_build(&editor.tools.design.commands)
                        && let Some(piece) = piece::choose(piece, editor, ui)
                    {
                        piece.show(ui, false);
                    }
                    if let Some(view) = &editor.tools.design.live_view {
                        ui.label(
                            RichText::new(locale::with_value(
                                "Live preview   ·   {value} edits",
                                view.edits,
                            ))
                            .color(BLUE)
                            .font(bold(14.)),
                        );
                    } else if review && !original {
                        summary(ui, editor, materials);
                    }
                }
                if thread.jump {
                    ui.scroll_to_cursor(Some(Align::BOTTOM));
                    thread.jump = false;
                }
            });
        ui.separator();
        let context = if review {
            None
        } else {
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
                format!(
                    "{}   ·   {name} #{id}{more}",
                    locale::display_name(&floor.name)
                )
            } else {
                locale::display_name(&floor.name).to_string()
            };
            Some(context)
        };
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let label = RichText::new(tr("Web search")).size(13.5);
                let search = egui::Checkbox::new(&mut thread.web_search, label);
                ui.add_enabled(!busy && !original, search).on_hover_text(tr(
                    "Allow web searches and reading public product PDFs. Open Home 3D can fetch cited images and PDFs and send a raster to your model to match finishes. Fees may apply.",
                ));
                if let Some(context) = context {
                    ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(sub(&context)).truncate())
                            .on_hover_text(context);
                    });
                }
            });
        });
        ui.add_enabled_ui(!original, |ui| {
            thread.show_attachment(ui, &mut self.image_view);
            let (submit, interrupt, pick) = thread.input(ui, profile, busy, review, &mut live);
            if pick {
                editor.file(FileOp::ChatImage);
            }
            send |= submit;
            stop = interrupt;
        });
        self.hide_live = !live;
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
        let count = panel
            .live_view
            .as_ref()
            .map_or(panel.commands.len(), |view| view.edits);
        let original = editor.draft.is_none();
        let wait = panel
            .comparison
            .as_ref()
            .is_some_and(|c| c.waiting_to_save());
        let mut action = Action::None;
        ui.horizontal(|ui| {
            ui.label(title(if panel.live_view.is_some() {
                "Live preview"
            } else if self
                .session()
                .current()
                .entries
                .iter()
                .any(|t| t.incomplete && t.status == Status::PendingReview)
            {
                "Partial preview"
            } else {
                "Preview changes"
            }));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let label = if self.details {
                    tr("Chat").to_owned()
                } else {
                    format!("{} ({count})", tr("Details"))
                };
                if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                    self.details = !self.details;
                }
            });
        });
        let deletes = panel
            .commands
            .iter()
            .filter(|cmd| deletes_existing(cmd, &editor.history.project().levels[editor.level]))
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
            } else if !self.details
                && ui
                    .add_enabled(!busy, egui::Button::new(tr("Layouts")))
                    .clicked()
            {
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
                if let Some(piece) = piece::choose(&mut self.piece, editor, ui) {
                    piece.show(ui, true);
                    ui.separator();
                }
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
                        let label = item.title();
                        if ui.selectable_label(n == current, label).clicked() {
                            chosen = Some(n);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                ui.label(sub("Sent messages and images are saved on this device."));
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
                                chat::search::with_sources(&t.exchange.answer, &t.sources),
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
                    if thread.entries.is_empty()
                        && thread.saved.is_none()
                        && thread.text.is_empty()
                        && thread.images.is_empty()
                        && thread.loading.is_empty()
                    {
                        thread.focus = true;
                    } else {
                        self.new_chat();
                    }
                }
            });
        });
        if remove {
            self.remove();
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
        let privacy = "Your provider receives this chat, attached images and requested design details, including prices.";
        if profile.tools && height < 265. {
            ui.label(sub(privacy));
        } else {
            ui.label(sub(if profile.tools {
                "Ask about this floor or describe a change. You can refine a preview before applying it."
            } else {
                "Your provider receives your messages, attached images and preferences. Editor tools are off."
            }));
        }
        ui.add_space(5.);
        let example = if !editor.selection.is_empty() {
            "What can I change about this selection?"
        } else {
            "Which room has the most space?"
        };
        let examples = if !self.images.is_empty() && profile.tools && !self.read_only {
            [
                "Recreate this piece with its finishes.",
                "Build this floor plan.",
                "Describe this image.",
            ]
        } else if profile.tools {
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

    fn input(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        busy: bool,
        review: bool,
        live: &mut bool,
    ) -> (bool, bool, bool) {
        let mut submit = false;
        let mut interrupt = false;
        let mut pick = false;
        let hint = if !self.images.is_empty() {
            self.image_prompt(profile, review)
        } else if review {
            "Ask for a revision…"
        } else if profile.tools {
            "Ask about your home…"
        } else {
            "Message this model…"
        };
        let id = ui.make_persistent_id(("message", self.id));
        let focused = ui.memory(|m| m.has_focus(id));
        if focused && !busy && ui.is_enabled() {
            if ui.input(|i| {
                pressed_modifiers(i, Key::V).is_some_and(|mods| mods.command && !mods.alt)
                    && !i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))
            }) {
                self.load_image(chat::Attachment::paste);
            }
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
        let can_send = self.image_error.is_none()
            && self.loading.is_empty()
            && (!self.text.trim().is_empty() || !self.images.is_empty());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if review {
                ui.label(sub("Preview only"));
            } else if profile.tools {
                let label = RichText::new(tr("Read only")).size(13.5);
                ui.add_enabled(!busy, egui::Checkbox::new(&mut self.read_only, label))
                    .on_hover_text(tr("Ask for advice without allowing edits."));
            } else {
                ui.label(sub("Editor tools off"));
            }
            if profile.tools {
                let enabled = review || !self.read_only;
                let label = RichText::new(tr("Live")).size(13.5);
                let help = tr("Show edits in the plan and 3D view as the assistant works. Apply to keep them.");
                ui.add_enabled(enabled, egui::Checkbox::new(live, label)).on_hover_text(help);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if busy {
                    interrupt = ui.button(tr("Stop")).clicked();
                } else {
                    submit |= ui.add_enabled_ui(can_send, |ui| primary(ui, "Send")).inner.clicked();
                }
                let attach = ui.add_enabled_ui(!busy && self.can_attach(), |ui| {
                    control(ui, "Attach image", "", !self.images.is_empty(), false)
                });
                pick = attach.inner.on_hover_text(tr("Attach image   ·   Drop or paste a PNG, JPEG or WebP")).clicked();
            });
        });
        (submit, interrupt, pick)
    }

    fn turns(
        &mut self,
        ui: &mut Ui,
        busy: bool,
        review: bool,
        view: &mut Option<images::Preview>,
    ) -> bool {
        let mut retry = false;
        let mut resume = false;
        let mut edit = None;
        self.browser.poll();
        let len = self.entries.len();
        for (index, t) in self.entries.iter_mut().enumerate() {
            ui.push_id(index, |ui| {
                ui.add_space(5.);
                Frame::new()
                    .fill(LIGHT)
                    .inner_margin(10)
                    .corner_radius(6)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(tr("You")).font(bold(13.)).color(NAVY));
                        if !t.exchange.images.is_empty() {
                            if t.thumbnails.len() != t.exchange.images.len() {
                                t.thumbnails = t
                                    .exchange
                                    .images
                                    .iter()
                                    .map(|image| images::texture(ui.ctx(), image.thumbnail()))
                                    .collect();
                            }
                            ui.horizontal(|ui| {
                                let count = t.thumbnails.len() as f32;
                                let width = (ui.available_width()
                                    - ui.spacing().item_spacing.x * (count - 1.))
                                    / count;
                                for (image, texture) in t.exchange.images.iter().zip(&t.thumbnails)
                                {
                                    images::thumbnail(ui, image, texture, vec2(width, 106.), view);
                                }
                            });
                        }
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
                    let name = tool_name(&latest.0, latest.1.is_some());
                    let label = format!("{}  ·  {}", t.tools.len(), tr(name));
                    ui.collapsing(sub(label), |ui| {
                        for (name, error) in &t.tools {
                            ui.label(sub(tool_name(name, error.is_some())));
                            if let Some(e) = error {
                                ui.colored_label(RED, locale::notice(e));
                            }
                        }
                    });
                }
                // Make a failed search visible even with the activity list closed.
                if let Some((_, Some(error))) = t.tools.iter().rev().find(|(name, _)| {
                    matches!(
                        name.as_str(),
                        "web_search" | "read_product_sheet" | "inspect_product_image"
                    )
                }) {
                    ui.colored_label(RED, locale::notice(error));
                }
                if !t.exchange.answer.is_empty() {
                    citations::message(ui, &t.exchange.answer, &t.sources, &mut self.browser);
                }
                if t.status == Status::Running && t.searching {
                    ui.label(sub("Searching the web…"));
                }
                match &t.status {
                    Status::Failed(error) => {
                        ui.colored_label(RED, locale::notice(error));
                    }
                    Status::Running if t.exchange.answer.is_empty() && !t.searching => {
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
                        && review
                        && t.incomplete
                        && t.status == Status::PendingReview
                        && self.text.trim().is_empty()
                        && self.images.is_empty()
                        && self.loading.is_empty()
                        && self.image_error.is_none()
                        && ui.small_button(tr("Continue")).clicked()
                    {
                        resume = true;
                    }
                    if !busy
                        && self.images.is_empty()
                        && self.loading.is_empty()
                        && self.image_error.is_none()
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
                        edit = Some((t.exchange.question.clone(), t.exchange.images.clone()));
                    }
                    if !t.exchange.answer.is_empty() && ui.small_button(tr("Copy")).clicked() {
                        ui.ctx()
                            .copy_text(chat::search::with_sources(&t.exchange.answer, &t.sources));
                    }
                });
            });
        }
        if retry && let Some(previous) = self.entries.pop() {
            edit = Some((previous.exchange.question, previous.exchange.images));
            self.read_only = previous.read_only;
        }
        if let Some((prompt, images)) = edit {
            self.text = prompt;
            self.loading.clear();
            self.image_error = None;
            self.images = images
                .into_iter()
                .map(|image| Picture {
                    texture: images::texture(ui.ctx(), image.thumbnail()),
                    image,
                })
                .collect();
            self.focus = true;
        }
        if resume {
            self.text = tr(
                "Continue the original request from this preview and finish the remaining edits.",
            )
            .into();
        }
        retry || resume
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

fn tool_name(name: &str, failed: bool) -> &'static str {
    match name {
        "web_search" if failed => "Search failed",
        "web_search" => "Searched the web",
        "inspect_product_image" if failed => "Product image unavailable",
        "inspect_product_image" => "Sampled product image",
        "read_product_sheet" if failed => "Product sheet unavailable",
        "read_product_sheet" => "Read the product sheet",
        "get_project" => "Read floor plan",
        "inspect_objects" => "Inspected objects",
        "get_estimate" => "Checked estimate",
        "list_catalog" => "Searched library",
        "plan_layout" => "Planned layout",
        "create_apartment" => "Designed apartment",
        "draw_plan" | "draw_measured_plan" => "Drew floor plan",
        "draw_outdoor" => "Drew outdoor area",
        "install_fixtures" => "Placed fixtures",
        "draw_connections" => "Connected fixtures",
        "adjust_openings" | "correct_drawing" => "Corrected drawing",
        "review_drawing" => "Checked drawing",
        "inspect_sheet" => "Measured reference",
        "trace_plan" => "Traced image",
        "build_furniture" => "Built furniture",
        "apply_finishes" => "Specified finishes",
        "fit_vanity" => "Fitted vanity",
        "inspect_furniture" => "Inspected furniture parts",
        "sample_material" => "Sampled material",
        "describe_edit" => "Checked editing options",
        "propose_edits" => "Checked proposed changes",
        _ => "Unavailable tool",
    }
}
