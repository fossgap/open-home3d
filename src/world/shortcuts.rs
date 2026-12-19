//! A key press may reach the UI in the same frame as the release of Ctrl.
//! Record the modifiers at the time of each press and retain event ordering.
use super::Editor;
use bevy::{
    input::keyboard::{Key, KeyboardFocusLost, KeyboardInput},
    prelude::*,
};

use bevy_egui::{
    EguiClipboard, egui, helpers,
    input::{EguiContextMessageReader, EguiInputEvent, ModifierKeysState},
};

#[derive(Default)]
pub(super) struct Modifiers {
    held: ModifierKeysState,
}
impl Modifiers {
    fn observe(&mut self, key: &Key, pressed: bool, repeat: bool) -> Option<(char, bool)> {
        match key {
            Key::Control => self.held.ctrl = pressed,
            Key::Shift => self.held.shift = pressed,
            Key::Alt | Key::AltGraph => self.held.alt = pressed,
            Key::Super | Key::Meta => self.held.win = pressed,
            Key::Character(s)
                if self.held.ctrl && !self.held.alt && !self.held.win && pressed && !repeat =>
            {
                let mut chars = s.chars();
                let c = chars.next()?.to_ascii_lowercase();
                if chars.next().is_none() {
                    // A compositor may send the control character directly.
                    let c = if ('\u{1}'..='\u{1a}').contains(&c) {
                        (c as u8 - 1 + b'a') as char
                    } else {
                        c
                    };
                    return Some((c, self.held.shift));
                }
            }
            _ => (),
        }
        None
    }
    /// egui needs the chord as it was when this key arrived. Sampling the
    /// final Ctrl state once per frame can turn a quick Ctrl+A into plain "a"
    /// or discard text typed immediately after a shortcut.
    fn send(
        &self,
        event: &KeyboardInput,
        mut emit: impl FnMut(egui::Event),
        mut paste: impl FnMut() -> Option<String>,
    ) {
        let pressed = event.state.is_pressed();
        let logical = &event.logical_key;
        if pressed && self.held.text_input_is_allowed() {
            match logical {
                Key::Character(s) if !s.chars().any(char::is_control) => {
                    emit(egui::Event::Text(s.to_string()));
                }
                Key::Space => emit(egui::Event::Text(" ".into())),
                _ => {}
            }
        }

        let physical_key = helpers::bevy_to_egui_physical_key(&event.key_code);
        let Some(key) = helpers::bevy_to_egui_key(logical).or(physical_key) else {
            return;
        };
        let modifiers = self.held.to_egui_modifiers();
        emit(egui::Event::Key {
            key,
            physical_key,
            pressed,
            repeat: event.repeat,
            modifiers,
        });
        if pressed && modifiers.command && !modifiers.alt && !event.repeat {
            match key {
                egui::Key::C => emit(egui::Event::Copy),
                egui::Key::X => emit(egui::Event::Cut),
                egui::Key::V => {
                    if let Some(text) = paste() {
                        emit(egui::Event::Paste(text.replace("\r\n", "\n")));
                    }
                }
                _ => {}
            }
        }
    }
}
/// Route screen-reader actions through the same egui event stream as keys.
/// This editor has one primary UI and a separate, non-interactive 3D camera.
pub(super) fn accessibility(
    mut requests: MessageReader<bevy::a11y::ActionRequest>,
    context: Query<Entity, With<bevy_egui::PrimaryEguiContext>>,
    mut ui: MessageWriter<EguiInputEvent>,
) {
    if requests.is_empty() {
        return;
    }
    let Ok(context) = context.single() else {
        return;
    };
    for request in requests.read() {
        ui.write(EguiInputEvent {
            context,
            event: egui::Event::AccessKitActionRequest(request.0.clone()),
        });
    }
}

pub(super) fn collect(
    mut editor: ResMut<Editor>,
    mut state: Local<Modifiers>,
    mut keys: EguiContextMessageReader<KeyboardInput>,
    mut ui: MessageWriter<EguiInputEvent>,
    mut clipboard: ResMut<EguiClipboard>,
    mut focus: MessageReader<KeyboardFocusLost>,
) {
    editor.shortcuts.clear();
    if !focus.is_empty() {
        focus.clear();
        *state = Modifiers::default();
    }
    for (key, context) in keys.read_with_non_window_focused(|key| key.window) {
        if let Some(shortcut) = state.observe(&key.logical_key, key.state.is_pressed(), key.repeat)
        {
            editor.shortcuts.push(shortcut);
        }
        state.send(
            key,
            |event| {
                ui.write(EguiInputEvent { context, event });
            },
            || clipboard.get_text(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_select_all_and_paste_never_type_the_shortcut_keys() {
        use bevy::input::ButtonState::*;
        let mut state = Modifiers::default();
        let mut events = Vec::new();
        for (logical_key, key_code, action) in [
            (Key::Control, KeyCode::ControlLeft, Pressed),
            (Key::Character("a".into()), KeyCode::KeyA, Pressed),
            (Key::Character("a".into()), KeyCode::KeyA, Released),
            (Key::Character("v".into()), KeyCode::KeyV, Pressed),
            (Key::Character("v".into()), KeyCode::KeyV, Released),
            (Key::Control, KeyCode::ControlLeft, Released),
            (Key::Character("é".into()), KeyCode::Digit2, Pressed),
        ] {
            let input = KeyboardInput {
                key_code,
                logical_key,
                state: action,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            };
            state.observe(&input.logical_key, action.is_pressed(), false);
            state.send(
                &input,
                |event| events.push(event),
                || Some("One\r\nTwo".into()),
            );
        }
        let text: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Text(s) | egui::Event::Paste(s) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, ["One\nTwo", "é"]);
        assert!(events.iter().any(|e| matches!(e, egui::Event::Key {
            key: egui::Key::A, pressed: true, modifiers, ..
        } if modifiers.command)));
    }
    #[test]
    fn fast_control_chords_are_in_order_even_if_released_within_one_frame() {
        let mut state = Modifiers::default();
        let sequence = [
            (Key::Control, true),
            (Key::Character("z".into()), true),
            (Key::Character("z".into()), false),
            (Key::Shift, true),
            (Key::Character("Z".into()), true),
            (Key::Shift, false),
            (Key::Character("\u{13}".into()), true),
            (Key::Control, false),
            (Key::Character("w".into()), true),
        ];
        let observed: Vec<_> = sequence
            .iter()
            .filter_map(|(key, down)| state.observe(key, *down, false))
            .collect();
        assert_eq!(observed, [('z', false), ('z', true), ('s', false)]);
    }
}
