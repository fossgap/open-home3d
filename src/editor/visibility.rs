use super::*;

impl Editor {
    fn set_hidden(&mut self, ids: Vec<Id>, hidden: bool) {
        if ids.is_empty() {
            return;
        }
        let level = self.level;
        self.set_tool(Tool::Select);
        let action = if hidden {
            "Hide selection"
        } else {
            "Show objects"
        };
        if self
            .change(action, |p| p.levels[level].set_hidden(&ids, hidden))
            .is_some()
        {
            if hidden {
                self.message("Selection hidden. Use Edit → Show hidden to bring it back.");
            } else if ids.iter().any(|id| {
                self.floor()
                    .layer(*id)
                    .is_some_and(|layer| self.floor().layers[layer].hidden)
            }) {
                self.message(
                    "Some objects are on hidden layers. Open Project to show those layers.",
                );
            } else {
                self.message("Objects shown");
            }
        }
    }

    pub(super) fn hide_selection(&mut self) {
        self.set_hidden(self.selection.clone(), true);
    }

    pub(super) fn show_all(&mut self) {
        self.set_hidden(self.floor().hidden_ids().collect(), false);
    }

    pub(super) fn show_object(&mut self, id: Id) {
        self.set_hidden(vec![id], false);
    }

    pub(super) fn visibility_menu(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(
                !self.selection.is_empty(),
                egui::Button::new(tr("Hide selection    H")),
            )
            .clicked()
        {
            ui.close();
            self.hide_selection();
        }
        let hidden = self.floor().hidden_ids().next().is_some();
        ui.add_enabled_ui(hidden, |ui| {
            ui.menu_button(tr("Show hidden"), |ui| self.restore_menu(ui));
        });
    }

    pub(super) fn restore_menu(&mut self, ui: &mut Ui) {
        if ui.button(tr("Show all    Shift+H")).clicked() {
            ui.close();
            self.show_all();
            return;
        }
        ui.separator();
        let objects = accessibility::objects(self.floor(), self.project().imperial, true)
            .into_iter()
            .filter(|o| o.hidden)
            .collect::<Vec<_>>();
        let row_height = ui.spacing().interact_size.y;
        ui.set_width(275.);
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 150.).min(385.))
            .show_rows(ui, row_height, objects.len(), |ui, range| {
                for n in range {
                    let obj = &objects[n];
                    if ui
                        .add_sized(
                            vec2(ui.available_width(), row_height),
                            egui::Button::new(&obj.label).truncate(),
                        )
                        .on_hover_text(&obj.detail)
                        .clicked()
                    {
                        ui.close();
                        self.show_object(obj.id);
                    }
                }
            });
    }
}
