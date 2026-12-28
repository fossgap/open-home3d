//! Selection identity and actions remain in reach as the inspector scrolls.
use super::*;

enum Action {
    Copy,
    Duplicate,
    Rotate(f64),
    Save,
    SaveFitting(Box<Item>),
    Delete,
}

impl Editor {
    pub(in crate::editor::panels) fn inspect_panel(&mut self, ui: &mut Ui) {
        let tool = matches!(self.tool, Tool::Room | Tool::Text);
        if !tool
            && let Some(&id) = self.selection.first()
            && self.selection_header(ui, id)
        {
            return;
        }
        let key = (
            "properties",
            self.floor().id,
            self.tool == Tool::Room,
            self.tool == Tool::Text,
            self.selection.first().copied(),
            self.selection.len(),
        );
        // Placement and type controls share the spacing of the keyboard
        // insertion form. Object property groups use the denser sidebar grid.
        if tool {
            ScrollArea::vertical()
                .id_salt(key)
                .show(ui, |ui| self.properties(ui));
        } else {
            sidebar_scroll(ui, key, |ui| self.properties(ui));
        }
    }

    fn selection_name(&self, id: Id) -> String {
        if self.selection.len() > 1 {
            return locale::with_value("{value} objects", self.selection.len());
        }
        let floor = self.floor();
        let kind = if let Some(i) = floor.item(id) {
            match i.kind.as_str() {
                "stairs" => "Stairs",
                "roof" => "Roof",
                "balcony" => "Balcony",
                _ => "Furniture",
            }
        } else if let Some(w) = floor.wall(id) {
            if w.fitted_front {
                "Fitted front"
            } else {
                "Wall"
            }
        } else if let Some(room) = floor.room(id) {
            if room.boundary.is_empty() {
                "Floor"
            } else {
                "Room"
            }
        } else if let Some((_, opening)) = floor.opening(id) {
            return format!("{} #{id}", tr(&opening.label()));
        } else if floor.notes.iter().any(|n| n.id == id && n.code.is_some()) {
            "Technical reference"
        } else if floor
            .notes
            .iter()
            .any(|n| n.id == id && n.connection.is_some())
        {
            "Service route"
        } else if floor.notes.iter().any(|n| n.id == id && n.end.is_some()) {
            "Dimension"
        } else {
            "Label"
        };
        format!("{} #{id}", tr(kind))
    }

    fn selection_header(&mut self, ui: &mut Ui, id: Id) -> bool {
        let mut hide = false;
        let mut action = None;
        let name = self.selection_name(id);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let menu_width = ui
                .painter()
                .layout_no_wrap(tr("Actions").into(), bold(14.), INK)
                .size()
                .x
                + 20.;
            let width = (ui.available_width() - menu_width - 38.).max(40.);
            ui.allocate_ui_with_layout(
                vec2(width, 31.),
                Flow::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(width);
                    let size = ui
                        .painter()
                        .layout_no_wrap(name.clone(), bold(17.), INK)
                        .size();
                    let heading = if size.x > width {
                        RichText::new(&name).font(bold(14.))
                    } else {
                        title(&name)
                    };
                    let heading = ui.add(egui::Label::new(heading).truncate());
                    accessibility::choice(&heading, "Inspect", &name);
                    heading.on_hover_text(&name);
                },
            );
            let visible = control(ui, "Show", "", false, false);
            accessibility::field(&visible, "Hide", false);
            hide = visible.on_hover_text(tr("Hide selection    H")).clicked();
            ui.menu_button(tr("Actions"), |ui| {
                action = self.selection_actions(ui);
                if action.is_some() {
                    ui.close();
                }
            });
        });
        if hide {
            self.hide_selection();
            return true;
        }
        let Some(action) = action else {
            return false;
        };
        match action {
            Action::Copy => self.copy(),
            Action::Duplicate => self.duplicate(),
            Action::Rotate(angle) => self.rotate(angle),
            Action::Save => self.save_selection_to_library(),
            Action::SaveFitting(mut item) => {
                item.angle = 0.;
                if self
                    .change("Save fitting to library", move |p| p.remember(&item))
                    .is_some()
                {
                    self.message("Saved to Library → Custom.")
                }
            }
            Action::Delete => self.remove_selection(),
        }
        true
    }

    fn selection_actions(&self, ui: &mut Ui) -> Option<Action> {
        let floor = self.floor();
        let selected = selection_filter(&self.selection);
        let all_items =
            floor.items.iter().filter(|i| selected(i.id)).count() == self.selection.len();
        let needs_wall = floor
            .walls
            .iter()
            .any(|wall| !selected(wall.id) && wall.openings.iter().any(|o| selected(o.id)));
        if ui
            .button(tr("Copy"))
            .on_hover_text(tr("Copy    Ctrl+C"))
            .clicked()
        {
            return Some(Action::Copy);
        }
        if ui
            .button(tr("Duplicate"))
            .on_hover_text(tr("Duplicate    Ctrl+D"))
            .clicked()
        {
            return Some(Action::Duplicate);
        }
        if self.selection.len() > 1 || !needs_wall {
            let (label, degrees) = if all_items {
                ("Rotate 90°", 90.)
            } else {
                ("Rotate 15°", 15.)
            };
            let rotate = ui.add_enabled(
                !needs_wall && floor.can_move_selection(&self.selection),
                egui::Button::new(tr(label)),
            );
            if needs_wall {
                rotate.on_disabled_hover_text(tr("Select a wall to rotate its openings."));
            } else if rotate.clicked() {
                return Some(Action::Rotate(degrees));
            }
        }
        if all_items && ui.button(tr("Save to custom library")).clicked() {
            return Some(Action::Save);
        }
        if self.selection.len() == 1
            && let Some((w, o)) = floor.opening(self.selection[0])
            && let Some(piece) = o.fitted_piece(w)
            && ui.button(tr("Save fitting to library")).clicked()
        {
            return Some(Action::SaveFitting(Box::new(piece)));
        }
        if self.selection.len() > 1
            || floor
                .room(self.selection[0])
                .is_none_or(|r| r.boundary.is_empty())
        {
            ui.separator();
            if ui
                .add_enabled(
                    floor.can_delete_selection(&self.selection),
                    egui::Button::new(RichText::new(tr("Delete selection")).color(RED)),
                )
                .clicked()
            {
                return Some(Action::Delete);
            }
        }
        None
    }

    fn save_selection_to_library(&mut self) {
        let level = self.level;
        let ids = self.selection.clone();
        if self
            .change("Save furnishing", move |p| {
                for id in ids {
                    let item = p.levels[level]
                        .item(id)
                        .ok_or("Select furniture first.")?
                        .clone();
                    p.remember(&item)?;
                }
                Ok(())
            })
            .is_some()
        {
            self.message("Saved to Library → Custom.");
        }
    }
}
