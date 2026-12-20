//! A key press may reach the UI in the same frame as the release of Ctrl.
//! Record the modifiers at the time of each press and retain event ordering.
use super::Editor;
use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
    window::{Ime, PrimaryWindow, WindowEvent},
};

use bevy_egui::{
    EguiClipboard, egui, helpers,
    input::{EguiInputEvent, ModifierKeysState},
};

#[derive(Default)]
pub(super) struct Modifiers {
    held: ModifierKeysState,
    composing: bool,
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

impl Modifiers {
    // On Linux Ime::Enabled can just mean a text box has focus. egui
    // suppresses Backspace and arrows while composing, so start that state
    // only when the input method actually supplies pending text.
    fn ime(&mut self, message: &Ime, mut emit: impl FnMut(egui::Event)) {
        use egui::{Event::Ime as Input, ImeEvent::*};
        match message {
            Ime::Enabled { .. } => {}
            Ime::Preedit { value, .. } if !value.is_empty() => {
                if !self.composing {
                    emit(Input(Enabled));
                    self.composing = true;
                }
                emit(Input(Preedit(value.clone())));
            }
            Ime::Commit { value, .. } if !value.is_empty() => {
                if self.composing {
                    emit(Input(Commit(value.clone())));
                    emit(Input(Disabled));
                    self.composing = false;
                } else {
                    // A direct commit or one following an empty preedit has
                    // no marked range. Insert it at the current cursor.
                    emit(egui::Event::Text(value.clone()));
                }
            }
            _ => self.cancel_composition(emit),
        }
    }

    fn cancel_composition(&mut self, mut emit: impl FnMut(egui::Event)) {
        if self.composing {
            emit(egui::Event::Ime(egui::ImeEvent::Preedit(String::new())));
            emit(egui::Event::Ime(egui::ImeEvent::Disabled));
            self.composing = false;
        }
    }
}

pub(super) fn collect(
    mut editor: ResMut<Editor>,
    mut state: Local<Modifiers>,
    mut messages: MessageReader<WindowEvent>,
    mut ui: MessageWriter<EguiInputEvent>,
    mut clipboard: ResMut<EguiClipboard>,
    windows: Query<Entity, With<PrimaryWindow>>,
    contexts: Query<Entity, With<bevy_egui::PrimaryEguiContext>>,
) {
    editor.shortcuts.clear();
    let (Ok(primary), Ok(context)) = (windows.single(), contexts.single()) else {
        return;
    };
    let mut emit = |event| {
        ui.write(EguiInputEvent { context, event });
    };
    // This application has one editor window. Reading the combined stream
    // keeps composition commits in order with adjacent keys in the same frame.
    for event in messages.read() {
        match event {
            WindowEvent::KeyboardFocusLost(_) => {
                state.cancel_composition(&mut emit);
                *state = Modifiers::default();
            }
            WindowEvent::KeyboardInput(key) if key.window == primary => {
                if let Some(shortcut) =
                    state.observe(&key.logical_key, key.state.is_pressed(), key.repeat)
                {
                    editor.shortcuts.push(shortcut);
                }
                state.send(key, &mut emit, || {
                    // In chat, a non-text selection is an ordinary image paste.
                    // Avoid the clipboard adapter logging it as an X11 failure.
                    if editor.chat_visible() {
                        arboard::Clipboard::new().ok()?.get_text().ok()
                    } else {
                        clipboard.get_text()
                    }
                });
            }
            WindowEvent::Ime(
                message @ (Ime::Preedit { window, .. }
                | Ime::Commit { window, .. }
                | Ime::Enabled { window }
                | Ime::Disabled { window }),
            ) if *window == primary => state.ime(message, &mut emit),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn edit(ctx: &egui::Context, text: &mut String, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.text_edit_singleline(text).request_focus();
            });
        });
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn idle_input_method_keeps_backspace_and_horizontal_navigation() {
        let window = Entity::PLACEHOLDER;
        let mut state = Modifiers::default();
        let ctx = egui::Context::default();
        let mut value = String::new();
        edit(&ctx, &mut value, vec![]);
        let mut events = vec![egui::Event::Text("wallx".into())];
        state.ime(&Ime::Enabled { window }, |event| events.push(event));
        edit(&ctx, &mut value, events);
        edit(
            &ctx,
            &mut value,
            vec![
                key(egui::Key::Backspace),
                key(egui::Key::ArrowLeft),
                egui::Event::Text("i".into()),
            ],
        );
        assert_eq!(value, "walil");
    }

    #[test]
    fn composing_replaces_only_the_marked_text_and_releases_keys_after_commit_or_cancel() {
        let window = Entity::PLACEHOLDER;
        let mut state = Modifiers::default();
        let ctx = egui::Context::default();
        let mut text = String::new();
        edit(&ctx, &mut text, vec![]);
        edit(&ctx, &mut text, vec![egui::Event::Text("caf".into())]);
        let preedit = |s: &str| Ime::Preedit {
            window,
            value: s.to_string(),
            cursor: None,
        };
        let commit = |s: &str| Ime::Commit {
            window,
            value: s.to_string(),
        };
        for (msg, expected) in [
            (preedit("e"), "cafe"),
            (preedit("é"), "café"),
            (commit("é"), "café"),
            (preedit("ü"), "caféü"),
            (preedit(""), "café"),
            (commit("s"), "cafés"),
            (preedit("t"), "cafést"),
            (Ime::Disabled { window }, "cafés"),
        ] {
            let mut events = Vec::new();
            state.ime(&msg, |event| events.push(event));
            edit(&ctx, &mut text, events);
            assert_eq!(text, expected, "{msg:?}");
        }
        edit(&ctx, &mut text, vec![key(egui::Key::Backspace)]);
        assert_eq!(text, "café");
    }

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
