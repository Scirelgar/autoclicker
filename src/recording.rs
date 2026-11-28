use crate::settings::{ESCAPE_KEY, Hotkey, Modifiers, ShortcutField};

const TAB_KEY: u16 = 0x09;
pub(crate) const CANCELED: &str = "Recording canceled.";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RecordingKey {
    pub virtual_key: u16,
    pub modifiers: Modifiers,
    pub windows_key: bool,
}

#[derive(Default)]
pub(crate) struct Recorder {
    active: Option<ShortcutField>,
    pub activation: Option<Hotkey>,
    pub failsafe: Option<Hotkey>,
}

impl Recorder {
    pub fn active(&self) -> Option<ShortcutField> {
        self.active
    }

    pub fn toggle(&mut self, field: ShortcutField) -> String {
        if self.active == Some(field) {
            self.cancel();
            return CANCELED.to_owned();
        }
        self.active = Some(field);
        format!(
            "Hold Ctrl, Alt, or Shift and press a key for {}. Press Esc to cancel.",
            field.name()
        )
    }

    pub fn cancel(&mut self) -> bool {
        self.active.take().is_some()
    }

    /// Return whether the native event should be consumed and an optional status notice.
    pub fn handle_key(&mut self, key: RecordingKey) -> (bool, Option<String>) {
        let Some(field) = self.active else {
            return (false, None);
        };
        if matches!(key.virtual_key, 0x10..=0x12 | 0xa0..=0xa5) {
            // Winit still receives the modifier events it needs for keyboard navigation.
            return (false, None);
        }
        if key.windows_key {
            return (
                true,
                Some("Use Ctrl, Alt, or Shift plus one key. Press Esc to cancel.".to_owned()),
            );
        }
        if key.virtual_key == TAB_KEY && matches!(key.modifiers, Modifiers::NONE | Modifiers::SHIFT)
        {
            self.cancel();
            return (false, Some(CANCELED.to_owned()));
        }
        if key.virtual_key == ESCAPE_KEY && key.modifiers == Modifiers::NONE {
            self.cancel();
            return (true, Some(CANCELED.to_owned()));
        }

        let notice = match Hotkey::from_keypress(key.virtual_key, key.modifiers, field) {
            Ok(hotkey) => {
                match field {
                    ShortcutField::Activation => self.activation = Some(hotkey),
                    ShortcutField::Failsafe => self.failsafe = Some(hotkey),
                }
                self.active = None;
                format!("{} shortcut recorded.", field.title())
            }
            Err(error) => format!("{error} Press Esc to cancel."),
        };
        (true, Some(notice))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ShortcutField::{Activation, Failsafe};

    fn key(virtual_key: u16, modifiers: Modifiers) -> RecordingKey {
        RecordingKey {
            virtual_key,
            modifiers,
            windows_key: false,
        }
    }

    #[test]
    fn records_windows_keys_with_canonical_labels_in_either_field() {
        let mut recorder = Recorder::default();
        recorder.toggle(Activation);
        assert!(
            recorder
                .handle_key(key(0x31, Modifiers::from_pressed(true, false, true)))
                .0
        );
        assert_eq!(recorder.activation.unwrap().label(), "Ctrl+Shift+1");
        assert_eq!(recorder.active(), None);

        recorder.toggle(Failsafe);
        assert!(recorder.handle_key(key(0x41, Modifiers::ALT)).0);
        assert_eq!(recorder.failsafe.unwrap().label(), "Alt+A");
        recorder.toggle(Failsafe);
        assert!(recorder.handle_key(key(0x1b, Modifiers::SHIFT)).0);
        assert_eq!(recorder.failsafe.unwrap().label(), "Shift+Esc");
    }

    #[test]
    fn ignores_modifiers_and_rejects_bare_or_unsupported_keys_while_recording() {
        let mut recorder = Recorder::default();
        assert!(!recorder.handle_key(key(0x41, Modifiers::CTRL)).0);
        recorder.toggle(Activation);
        assert_eq!(
            recorder.handle_key(key(0x11, Modifiers::CTRL)),
            (false, None)
        );
        for chord in [
            key(0x77, Modifiers::NONE),
            key(0x7b, Modifiers::CTRL),
            key(0x61, Modifiers::CTRL),
            RecordingKey {
                windows_key: true,
                ..key(0x41, Modifiers::CTRL)
            },
        ] {
            let (handled, notice) = recorder.handle_key(chord);
            assert!(handled && notice.is_some());
            assert_eq!(recorder.active(), Some(Activation));
            assert_eq!(recorder.activation, None);
        }
    }

    #[test]
    fn escape_tab_cancel_and_focus_loss_preserve_the_binding() {
        let mut recorder = Recorder::default();
        let previous = Hotkey::from_keypress(0x77, Modifiers::CTRL, Activation).unwrap();
        recorder.activation = Some(previous);

        for (chord, consumed) in [
            (key(0x1b, Modifiers::NONE), true),
            (key(0x09, Modifiers::NONE), false),
            (key(0x09, Modifiers::SHIFT), false),
        ] {
            recorder.toggle(Activation);
            assert_eq!(recorder.handle_key(chord).0, consumed);
            assert_eq!(recorder.active(), None);
            assert_eq!(recorder.activation, Some(previous));
        }

        recorder.toggle(Activation);
        recorder.toggle(Activation);
        assert_eq!(recorder.active(), None);
        recorder.toggle(Activation);
        assert!(recorder.cancel());
        assert_eq!(recorder.activation, Some(previous));

        recorder.toggle(Activation);
        recorder.toggle(Failsafe);
        assert_eq!(recorder.active(), Some(Failsafe));
    }
}
