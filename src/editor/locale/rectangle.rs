//! Choose the modifier that turns a left drag into rectangle selection.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::editor) enum RectangleKey {
    Shift,
    Alt,
    #[default]
    #[serde(other)]
    Ctrl,
}

impl RectangleKey {
    pub fn held(self, mods: egui::Modifiers) -> bool {
        match self {
            Self::Ctrl => mods.command || mods.ctrl,
            Self::Shift => mods.shift,
            Self::Alt => mods.alt,
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl+drag",
            Self::Shift => "Shift+drag",
            Self::Alt => "Alt+drag",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl+Shift adds   ·   Ctrl+Alt removes",
            Self::Shift => "Shift+Ctrl adds   ·   Shift+Alt removes",
            Self::Alt => "Alt+Shift adds   ·   Alt+Ctrl removes",
        }
    }

    pub(super) fn choose(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let label = ui.label(tr("Rectangle selection"));
            egui::ComboBox::from_id_salt("rectangle-modifier")
                .selected_text(tr(self.shortcut()))
                .width(158.)
                .show_ui(ui, |ui| {
                    for key in [Self::Ctrl, Self::Shift, Self::Alt] {
                        ui.selectable_value(self, key, tr(key.shortcut()));
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(tr(self.hint()));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_preferences_and_modifier_choices_round_trip() {
        let mut settings =
            Settings::decode(br#"{"language":"en","zoom":1,"contrast":false}"#).unwrap();
        assert_eq!(settings.rectangle_key, RectangleKey::Ctrl);
        for key in [RectangleKey::Ctrl, RectangleKey::Shift, RectangleKey::Alt] {
            settings.rectangle_key = key;
            let saved = serde_json::to_vec(&settings).unwrap();
            assert_eq!(Settings::decode(&saved).unwrap().rectangle_key, key);
        }
    }
}
