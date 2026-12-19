//! Non-destructive style preview. Only chosen project surfaces and optional
//! named room alternatives persist. Source photographs stay outside the home.
use super::*;
use assistant::{Element, PhotoPalette, Scheme, Style};
use std::thread::JoinHandle;

pub(super) struct Designer {
    scheme: Scheme,
    room: Option<Id>,
    original: bool,
    keep: bool,
    palette: Option<PhotoPalette>,
    loading: Option<JoinHandle<Result<PhotoPalette>>>,
    problem: String,
    commands: Vec<Command>,
    protected: usize,
}

impl Designer {
    fn preview(&mut self, editor: &mut Editor) {
        let home = editor.history.project();
        let level = editor.level;
        self.problem.clear();
        self.commands.clear();
        self.protected = 0;
        editor.draft = None;
        let result = self
            .scheme
            .edits(&home.levels[level], self.room)
            .and_then(|edits| {
                self.protected = edits.protected;
                if !self.original && !edits.commands.is_empty() {
                    editor.draft = Some(edits.preview(home, level)?);
                }
                self.commands = edits.commands;
                Ok(())
            });
        if let Err(e) = result {
            self.problem = e;
        }
        editor.refresh();
    }

    fn keep_pair(&self, editor: &Editor) -> Result<Project> {
        let level = editor.level;
        let room = self.room.ok_or("Select a room first.")?;
        let mut next = editor.draft.clone().ok_or("Preview the changes first.")?;
        for (project, name) in [
            (editor.history.project(), tr("Original")),
            (
                editor.draft.as_ref().unwrap(),
                tr(self.scheme.style.label()),
            ),
        ] {
            let r = next.levels[level].room(room).unwrap();
            let layout =
                RoomLayout::capture(&project.levels[level], room, &r.free_layout_name(name))?;
            if !r.layouts.iter().any(|a| a.same_contents(&layout, r)) {
                next.store_layout(level, room, layout)?;
            }
        }
        Ok(next)
    }

    fn presets(&mut self, ui: &mut Ui) {
        let mut chosen = self.scheme.style;
        egui::ComboBox::from_id_salt("style-presets")
            .selected_text(tr(chosen.label()))
            .width(ui.available_width() - 5.)
            .truncate()
            .show_ui(ui, |ui| {
                for style in Style::ALL {
                    let scheme = style.scheme();
                    ui.horizontal(|ui| {
                        let (r, response) = ui.allocate_exact_size(vec2(91., 20.), Sense::click());
                        let p = ui.painter();
                        for (i, key) in Element::ALL.into_iter().enumerate() {
                            let rect = Rect::from_min_size(
                                r.min + vec2(i as f32 * 13., 0.),
                                vec2(13., 20.),
                            );
                            p.rect_filled(rect, 0, rgb(scheme.choice(key).color));
                        }
                        if ui
                            .selectable_label(chosen == style, tr(style.label()))
                            .clicked()
                            || response.clicked()
                        {
                            chosen = style;
                            ui.close();
                        }
                    });
                }
            });
        if chosen != self.scheme.style {
            self.scheme.reset(chosen);
            if let Some(photo) = &self.palette {
                photo.apply(&mut self.scheme);
            }
        }
    }

    fn row(&mut self, editor: &mut Editor, ui: &mut Ui, role: Element) {
        let tint = self.scheme.colors_only;
        let choice = self.scheme.choice_mut(role);
        let sample = crate::editor::panels::sample;
        ui.push_id(role as u8, |ui| {
            let width = ui.available_width();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let label = (width - 171.).max(95.);
                ui.allocate_ui_with_layout(
                    vec2(label, 30.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(label);
                        ui.checkbox(&mut choice.enabled, tr(role.label()));
                    },
                );
                ui.add_enabled_ui(choice.enabled, |ui| {
                    let response = ui
                        .color_edit_button_srgb(&mut choice.color)
                        .on_hover_text(tr(role.label()));
                    if !tint {
                        sample(
                            ui,
                            &mut editor.cache,
                            response.rect.shrink(2.),
                            choice.finish,
                            choice.color,
                        );
                    }
                    if tint {
                        ui.label(sub(format!(
                            "#{:02X}{:02X}{:02X}",
                            choice.color[0], choice.color[1], choice.color[2]
                        )));
                    } else {
                        egui::ComboBox::from_id_salt("finish")
                            .width(111.)
                            .truncate()
                            .selected_text(tr(choice.finish.label()))
                            .show_ui(ui, |ui| {
                                for f in Finish::ALL {
                                    ui.horizontal(|ui| {
                                        let (r, response) =
                                            ui.allocate_exact_size(vec2(32., 22.), Sense::click());
                                        sample(ui, &mut editor.cache, r, f, choice.color);
                                        if ui
                                            .selectable_label(choice.finish == f, tr(f.label()))
                                            .clicked()
                                            || response.clicked()
                                        {
                                            choice.finish = f;
                                            ui.close()
                                        }
                                    });
                                }
                            });
                    }
                });
            });
        });
    }

    fn controls(&mut self, editor: &mut Editor, ui: &mut Ui) -> bool {
        self.presets(ui);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Colours from photo…")).clicked() {
                editor.file(FileOp::Scheme)
            }
            if ui.button(tr("Reset")).clicked() {
                self.palette = None;
                self.problem.clear();
                self.scheme = self.scheme.style.scheme();
            }
        });
        if let Some(photo) = &self.palette {
            ui.horizontal(|ui| {
                for &color in &photo.colors {
                    let (r, _) = ui.allocate_exact_size(vec2(29., 16.), Sense::hover());
                    ui.painter().rect_filled(r, 2, rgb(color));
                }
            });
            ui.label(sub(
                "Only colours are used. The photo stays outside the project.",
            ));
        }
        ui.checkbox(&mut self.scheme.colors_only, tr("Colours only"));
        ui.separator();
        for role in Element::ALL {
            self.row(editor, ui, role)
        }
        ui.separator();
        if self.room.is_some() {
            ui.checkbox(&mut self.keep, tr("Keep both layouts"))
                .on_hover_text(tr(
                    "Save the current room and this style for comparison with Ctrl+L.",
                ));
        }
        if self.protected > 0 {
            ui.label(sub(locale::with_value(
                "Protected surfaces left unchanged   {value}",
                self.protected,
            )));
        }
        !self.commands.is_empty()
            && self.commands.len() <= 512
            && !self.keep
            && !self.original
            && ui.button(tr("Review individual edits")).clicked()
    }
}

impl Editor {
    pub(in crate::editor) fn choose_style_photo(&mut self, path: PathBuf) -> Result<()> {
        let d = self
            .tools
            .design
            .scheme
            .as_mut()
            .ok_or("Open the style panel first.")?;
        d.problem.clear();
        d.loading = Some(
            std::thread::Builder::new()
                .name("photo-palette".into())
                .spawn(move || PhotoPalette::from_path(&path))
                .map_err(storage::err)?,
        );
        Ok(())
    }

    pub(in crate::editor) fn open_style(&mut self) {
        let l = self.floor();
        let room = self
            .selection
            .first()
            .and_then(|&id| {
                l.room(id).or_else(|| {
                    let item = l.item(id)?;
                    l.rooms.iter().find(|r| inside(item.pos, &r.points))
                })
            })
            .map(|r| r.id);
        let mut d = Designer {
            scheme: Style::Scandinavian.scheme(),
            room,
            original: false,
            keep: false,
            palette: None,
            loading: None,
            problem: String::new(),
            commands: vec![],
            protected: 0,
        };
        self.set_tool(Tool::Select);
        self.sidebar = true;
        self.tools.design.coach = Default::default();
        self.tools.design.review = true;
        self.tools.design.previous_fit = Some(std::mem::take(&mut self.plan));
        d.preview(self);
        self.tools.design.scheme = Some(d);
    }

    pub(super) fn style_panel(&mut self, ui: &mut Ui) {
        let mut d = self.tools.design.scheme.take().unwrap();
        ui.label(title("Style room"));
        if d.loading.as_ref().is_some_and(JoinHandle::is_finished) {
            match d
                .loading
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Could not read the photo.".into()))
            {
                Ok(palette) => {
                    palette.apply(&mut d.scheme);
                    d.palette = Some(palette);
                    d.original = false;
                    d.preview(self);
                }
                Err(message) => d.problem = message,
            }
        }
        let busy = d.loading.is_some();
        let old_room = d.room;
        let old_scheme = d.scheme.clone();
        let original = d.original;
        let l = &self.history.project().levels[self.level];
        let name = |r: Option<&Room>| {
            r.map_or_else(
                || tr("Entire floor").to_owned(),
                |r| {
                    format!(
                        "{}   ·   {}",
                        r.name,
                        area_text(r.area(), self.history.project().imperial)
                    )
                },
            )
        };
        egui::ComboBox::from_id_salt("style-room")
            .selected_text(name(d.room.and_then(|id| l.room(id))))
            .width(ui.available_width() - 5.)
            .truncate()
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.room, None, name(None));
                for r in &l.rooms {
                    ui.selectable_value(&mut d.room, Some(r.id), name(Some(r)));
                }
            });
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut d.original, true, tr("Current"));
            ui.selectable_value(&mut d.original, false, tr("Preview"));
            if busy {
                ui.spinner();
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            } else {
                ui.label(sub(locale::with_value("{value} edits", d.commands.len())));
            }
        });
        let (mut apply, mut cancel) = (false, false);
        ui.horizontal_wrapped(|ui| {
            apply = ui
                .add_enabled_ui(
                    !busy && !d.original && self.draft.is_some() && d.room == old_room,
                    |ui| primary(ui, "Apply style"),
                )
                .inner
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked()
                || (!self.style_file_open() && ui.input(|i| i.key_pressed(Key::Escape)));
        });
        if apply {
            let result = if d.keep {
                d.keep_pair(self)
            } else {
                self.draft
                    .clone()
                    .ok_or("Preview the changes first.".into())
            };
            match result.and_then(|p| self.history.commit("Apply style", p)) {
                Err(e) => d.problem = e,
                Ok(_) => {
                    self.draft = None;
                    self.tools.design.review = false;
                    self.plan = self.tools.design.previous_fit.take().unwrap_or_default();
                    self.refresh();
                    self.message("Changes applied. Undo with Ctrl+Z.");
                    return;
                }
            }
        } else if cancel {
            self.tools.design.review = false;
            self.plan = self.tools.design.previous_fit.take().unwrap_or_default();
            self.draft = None;
            self.refresh();
            return;
        }
        if !d.problem.is_empty() {
            ui.colored_label(RED, locale::notice(&d.problem));
        } else if d.commands.is_empty() {
            ui.label(sub("No matching finishes to change."));
        }
        ui.separator();
        let review = egui::ScrollArea::vertical()
            .id_salt("scheme-controls")
            .show(ui, |ui| {
                ui.add_enabled_ui(!busy, |ui| d.controls(self, ui)).inner
            })
            .inner;
        if old_room != d.room || d.scheme != old_scheme {
            d.original = false;
            if old_room != d.room {
                d.keep = false;
            }
            d.preview(self);
        } else if d.original != original {
            d.preview(self);
        }
        if review && self.draft.is_some() && !d.commands.is_empty() && d.commands.len() <= 512 {
            self.tools.design.request = tr(d.scheme.style.label()).into();
            self.show_proposal(Ok(d.commands), Source::Suggestion);
            return;
        }
        self.tools.design.scheme = Some(d);
    }
}
