//! Saved alternatives use the same two views as an assistant proposal. The
//! browser owns pending name changes and deletions until Apply or Cancel.
use super::*;

pub(super) struct Browser {
    home: Project,
    level: usize,
    room: Id,
    index: usize,
    label: String,
    finishes: bool,
    changed: bool,
    error: String,
    warnings: Vec<String>,
}

impl Browser {
    fn room(&self) -> &Room {
        self.home.levels[self.level].room(self.room).unwrap()
    }
    fn current_name(&self) -> String {
        let r = self.room();
        r.free_layout_name(&format!("{} {}", tr("Layout"), r.layouts.len() + 1))
    }

    fn preview(&mut self, editor: &mut Editor, slot: usize) {
        self.index = slot;
        self.warnings.clear();
        self.error.clear();
        editor.draft = None;
        if slot == 0 {
            self.label = self.current_name();
        } else {
            self.label = self.room().layouts[slot - 1].name.clone();
            match self
                .home
                .with_layout(self.level, self.room, &self.label, self.finishes)
            {
                Ok(next) => {
                    self.warnings = assistant::warnings(&self.home, &next, self.level);
                    editor.draft = Some(next);
                }
                Err(message) => self.error = message,
            }
        }
        editor.refresh();
    }

    fn show_cards(&self, ui: &mut Ui, cache: &mut HashMap<String, egui::TextureHandle>) -> usize {
        let mut gallery = comparison::Gallery {
            p: &self.home,
            idx: self.level,
            cache,
        };
        let r = self.room();
        let mut room = r.clone();
        let mut selected = self.index;
        let w = ((ui.available_width() - 9.) / 2.).floor();
        let current = comparison::contents(&self.home.levels[self.level], r);
        for row in (0..=r.layouts.len()).step_by(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                for index in row..=(row + 1).min(r.layouts.len()) {
                    let layout = index.checked_sub(1).map(|i| &r.layouts[i]);
                    let active = self.index == index;
                    let label = layout.map_or(tr("Current"), |a| &a.name);
                    let mut placed;
                    let items = if let Some(layout) = layout {
                        placed = layout.placed(r);
                        placed.sort_by(|a, b| {
                            (a.elevation + a.height).total_cmp(&(b.elevation + b.height))
                        });
                        room.surface = if self.finishes {
                            layout.floor.clone()
                        } else {
                            r.surface.clone()
                        };
                        &placed
                    } else {
                        &current
                    };
                    if gallery.card(ui, w, &room, items, label, active) {
                        selected = index;
                    }
                }
            });
        }
        selected
    }

    fn edit(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let first = self.index == 0;
        let allowed = !self.home.levels[self.level].layers[0].locked;
        ui.add_enabled_ui(allowed, |ui| {
            ui.label(tr(if first {
                "Name the current layout"
            } else {
                "Layout name"
            }));
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.label)
                    .desired_width(f32::INFINITY)
                    .char_limit(80),
            );
            accessibility::field(&field, "Layout name", false);
            let submit = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if first {
                if ui.button(tr("Add current layout")).clicked() || submit {
                    match self.home.save_layout(self.level, self.room, &self.label) {
                        Ok(()) => {
                            self.changed = true;
                            self.preview(editor, 0);
                        }
                        Err(message) => self.error = message,
                    }
                }
            } else {
                let old = self.room().layouts[self.index - 1].name.clone();
                let mut rename = false;
                let mut remove = false;
                ui.horizontal_wrapped(|ui| {
                    rename = ui
                        .add_enabled(old != self.label, egui::Button::new(tr("Rename")))
                        .clicked();
                    remove = ui.button(tr("Remove layout")).clicked();
                });
                let r = self.home.levels[self.level]
                    .rooms
                    .iter_mut()
                    .find(|r| r.id == self.room)
                    .unwrap();
                if remove {
                    r.layouts.remove(self.index - 1);
                    self.changed = true;
                    self.preview(editor, 0);
                } else if rename || submit {
                    match r.rename_layout(&old, &self.label) {
                        Ok(()) => {
                            self.changed = true;
                            self.preview(editor, self.index);
                        }
                        Err(message) => self.error = message,
                    }
                }
            }
        });
    }

    fn summary(&self, editor: &Editor, ui: &mut Ui) {
        let r = self.room();
        let level = &self.home.levels[self.level];
        let current = level
            .items
            .iter()
            .filter(|i| r.contains(i.pos))
            .map(|i| i.price)
            .sum::<f64>();
        let mut count = 0;
        let mut total = 0.;
        for i in &editor.floor().items {
            if r.contains(i.pos) {
                count += 1;
                total += i.price;
            }
        }
        let money = &self.home.pricing.budget.exchange;
        let diff = if ((total - current) * money.factor()).abs() >= 0.005 {
            let sign = if total > current { "+" } else { "" };
            format!("   ({sign}{})", locale::price(money, total - current))
        } else {
            String::new()
        };
        ui.label(
            RichText::new(format!(
                "{count} {}   ·   {}{diff}",
                tr("items"),
                locale::price(money, total)
            ))
            .color(BLUE)
            .font(bold(14.)),
        );
    }
}

impl Editor {
    pub(in crate::editor) fn open_layouts(&mut self) {
        let l = self.floor();
        if l.layers[0].hidden || l.layers[1].hidden {
            self.fail("Show the structure and furniture layers first.");
            return;
        }
        let Some(room) = self
            .selection
            .first()
            .and_then(|&id| {
                l.room(id).or_else(|| {
                    let item = l.item(id)?;
                    l.rooms.iter().find(|r| r.contains(item.pos))
                })
            })
            .or_else(|| l.rooms.iter().find(|r| !r.layouts.is_empty()))
            .or_else(|| l.rooms.first())
        else {
            self.fail("Draw a room before saving a layout.");
            return;
        };
        let mut browser = Browser {
            home: self.history.project().clone(),
            level: self.level,
            room: room.id,
            index: 0,
            label: String::new(),
            finishes: !l.layers[0].locked,
            changed: false,
            error: String::new(),
            warnings: vec![],
        };
        browser.label = browser.current_name();
        self.set_tool(Tool::Select);
        self.sidebar = true;
        let panel = &mut self.tools.design;
        panel.review = true;
        panel.saved = Some(browser);
        panel.previous_fit = Some(std::mem::take(&mut self.plan));
    }

    pub(super) fn saved_layouts(&mut self, ui: &mut Ui) {
        let mut b = self.tools.design.saved.take().unwrap();
        ui.label(title("Room layouts"));
        let mut room = b.room;
        let level = &b.home.levels[b.level];
        let editable = !level.layers[0].locked;
        egui::ComboBox::from_id_salt("saved-room")
            .width(ui.available_width() - 6.)
            .selected_text(format!(
                "{}   ·   {}",
                b.room().name,
                area_text(b.room().area(), b.home.imperial)
            ))
            .show_ui(ui, |ui| {
                for r in &level.rooms {
                    ui.selectable_value(
                        &mut room,
                        r.id,
                        format!("{}   ({})", r.name, r.layouts.len()),
                    );
                }
            });
        if room != b.room {
            b.room = room;
            b.preview(self, 0);
        }
        let (mut apply, mut close) = (false, false);
        ui.horizontal_wrapped(|ui| {
            let ready = if b.index == 0 {
                b.changed
            } else {
                self.draft.is_some()
            };
            apply = ui
                .add_enabled_ui(ready, |ui| {
                    primary(
                        ui,
                        if b.index == 0 {
                            "Save changes"
                        } else {
                            "Apply layout"
                        },
                    )
                })
                .inner
                .clicked();
            close = ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
        });
        if apply {
            let next = self.draft.take().unwrap_or(b.home);
            let panel = &mut self.tools.design;
            panel.review = false;
            self.plan = panel.previous_fit.take().unwrap_or_default();
            let result = self.history.commit(
                if b.index == 0 {
                    "Manage layouts"
                } else {
                    "Apply layout"
                },
                next,
            );
            if self.edited(result).is_some() {
                self.select(Some(room), false);
                self.message("Changes applied. Undo with Ctrl+Z.");
            }
            return;
        }
        if close {
            let panel = &mut self.tools.design;
            panel.review = false;
            self.plan = panel.previous_fit.take().unwrap_or_default();
            self.draft = None;
            self.refresh();
            return;
        }
        ui.separator();
        egui::ScrollArea::vertical().id_salt("saved-layouts").show(ui,|ui|{
            b.summary(self,ui);
            if ui.add_enabled(editable,egui::Checkbox::new(&mut b.finishes,tr("Include room finishes"))).changed(){
                b.preview(self,b.index);
            }
            if !b.room().layouts.is_empty(){
                let selected=b.show_cards(ui,&mut self.cache);
                if selected!=b.index{b.preview(self,selected);}
            }
            if !b.error.is_empty(){ui.colored_label(RED,locale::notice(&b.error));}
            for warning in &b.warnings{ui.colored_label(RED,locale::notice(warning));}
            ui.separator();
            b.edit(self,ui);
            if !editable{
                ui.label(sub("Unlock the structure layer to manage layouts."));
            }else if b.changed{
                ui.label(sub("Apply or save to keep your changes. Cancel discards them."));
            }else{
                ui.label(sub("Choose a layout to preview it in both views. Locked pieces and other rooms stay in place."));
            }
        });
        self.tools.design.saved = Some(b);
    }
}
