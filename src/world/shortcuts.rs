//! A key press may reach the UI in the same frame as the release of Ctrl.
//! Record the modifiers at the time of each press and retain event ordering.
use super::Editor;
use bevy::{
    input::keyboard::{Key, KeyboardFocusLost, KeyboardInput},
    prelude::*,
};

#[derive(Default)]
pub(super) struct Modifiers {
    ctrl: bool,
    shift: bool,
    alt: bool,
}
impl Modifiers {
    fn observe(&mut self, key: &Key, pressed: bool, repeat: bool) -> Option<(char, bool)> {
        match key {
            Key::Control => self.ctrl = pressed,
            Key::Shift => self.shift = pressed,
            Key::Alt | Key::AltGraph => self.alt = pressed,
            Key::Character(s) if self.ctrl && !self.alt && pressed && !repeat => {
                let mut chars = s.chars();
                let c = chars.next()?.to_ascii_lowercase();
                if chars.next().is_none() {
                    // A compositor may send the control character directly.
                    let c = if ('\u{1}'..='\u{1a}').contains(&c) {
                        (c as u8 - 1 + b'a') as char
                    } else {
                        c
                    };
                    return Some((c, self.shift));
                }
            }
            _ => (),
        }
        None
    }
}
pub(super) fn collect(
    mut editor: ResMut<Editor>,
    mut state: Local<Modifiers>,
    mut keys: MessageReader<KeyboardInput>,
    mut focus: MessageReader<KeyboardFocusLost>,
) {
    editor.shortcuts.clear();
    if !focus.is_empty() {
        focus.clear();
        *state = Modifiers::default();
    }
    for key in keys.read() {
        if let Some(shortcut) = state.observe(&key.logical_key, key.state.is_pressed(), key.repeat)
        {
            editor.shortcuts.push(shortcut);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
