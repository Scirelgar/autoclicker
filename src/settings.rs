use std::fmt;

pub const DEFAULT_INTERVAL_MS: u32 = 100;
pub const MIN_INTERVAL_MS: u32 = 10;
pub const MAX_INTERVAL_MS: u32 = 2_147_483_647;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShortcutField {
    Activation,
    Failsafe,
}

impl ShortcutField {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Activation => "activation",
            Self::Failsafe => "failsafe",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Activation => "Activation",
            Self::Failsafe => "Failsafe",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Modifiers(u32);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const CTRL: Self = Self(0x0002);
    pub const ALT: Self = Self(0x0001);
    pub const SHIFT: Self = Self(0x0004);

    const NAMES: [(&'static str, Self); 3] = [
        ("Ctrl", Self::CTRL),
        ("Alt", Self::ALT),
        ("Shift", Self::SHIFT),
    ];

    pub fn from_pressed(ctrl: bool, alt: bool, shift: bool) -> Self {
        Self(
            (u32::from(ctrl) * Self::CTRL.0)
                | (u32::from(alt) * Self::ALT.0)
                | (u32::from(shift) * Self::SHIFT.0),
        )
    }

    pub const fn flags(self) -> u32 {
        self.0
    }
}

const FUNCTION_KEYS: [&str; 11] = [
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11",
];
const FIRST_FUNCTION_KEY: u16 = 0x70;
pub(crate) const ESCAPE_KEY: u16 = 0x1b;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hotkey {
    modifiers: Modifiers,
    virtual_key: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Settings {
    pub(crate) activation: Hotkey,
    pub(crate) failsafe: Hotkey,
    pub(crate) interval_ms: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValidationError {
    MissingShortcut(ShortcutField),
    InvalidModifiers(ShortcutField),
    InvalidKey(ShortcutField),
    DuplicateShortcuts,
    InvalidInterval,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingShortcut(field) => write!(f, "Record the {} shortcut.", field.name()),
            Self::InvalidModifiers(field) => write!(
                f,
                "Use Ctrl, Alt, or Shift plus one key for the {} shortcut.",
                field.name()
            ),
            Self::InvalidKey(field) => write!(
                f,
                "Use A–Z, 0–9, F1–F11, or Esc for the {} shortcut key.",
                field.name()
            ),
            Self::DuplicateShortcuts => {
                f.write_str("Choose different activation and failsafe shortcuts.")
            }
            Self::InvalidInterval => {
                f.write_str("Enter a whole interval from 10 to 2,147,483,647 ms.")
            }
        }
    }
}

impl std::error::Error for ValidationError {}

impl Hotkey {
    fn parse(text: &str, field: ShortcutField) -> Result<Self, ValidationError> {
        if text.trim().is_empty() {
            return Err(ValidationError::MissingShortcut(field));
        }

        let mut parts = text.split('+').map(str::trim).map(str::to_uppercase);
        let key = parts.next_back().expect("split always yields a key part");
        let mut modifiers = Modifiers::NONE;
        for part in parts {
            let modifier = Modifiers::NAMES
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&part))
                .map(|(_, modifier)| *modifier)
                .ok_or(ValidationError::InvalidModifiers(field))?;
            if modifiers.0 & modifier.0 != 0 {
                return Err(ValidationError::InvalidModifiers(field));
            }
            modifiers.0 |= modifier.0;
        }

        let virtual_key = match key.as_bytes() {
            &[character @ (b'A'..=b'Z' | b'0'..=b'9')] => u16::from(character),
            b"ESC" => ESCAPE_KEY,
            _ => FUNCTION_KEYS
                .iter()
                .position(|name| *name == key)
                .map_or(0, |index| FIRST_FUNCTION_KEY + index as u16),
        };
        Self::from_keypress(virtual_key, modifiers, field)
    }

    pub fn from_keypress(
        virtual_key: u16,
        modifiers: Modifiers,
        field: ShortcutField,
    ) -> Result<Self, ValidationError> {
        if modifiers == Modifiers::NONE {
            return Err(ValidationError::InvalidModifiers(field));
        }
        match virtual_key {
            0x30..=0x39 | 0x41..=0x5a | ESCAPE_KEY | FIRST_FUNCTION_KEY..=0x7a => Ok(Self {
                modifiers,
                virtual_key,
            }),
            _ => Err(ValidationError::InvalidKey(field)),
        }
    }

    pub const fn modifiers(self) -> Modifiers {
        self.modifiers
    }

    pub const fn virtual_key(self) -> u16 {
        self.virtual_key
    }

    pub fn label(self) -> String {
        let mut label = String::new();
        for (name, modifier) in Modifiers::NAMES {
            if self.modifiers.0 & modifier.0 != 0 {
                label.push_str(name);
                label.push('+');
            }
        }
        match self.virtual_key {
            ESCAPE_KEY => label.push_str("Esc"),
            FIRST_FUNCTION_KEY..=0x7a => {
                label.push_str(FUNCTION_KEYS[usize::from(self.virtual_key - FIRST_FUNCTION_KEY)])
            }
            _ => label.push(char::from(self.virtual_key as u8)),
        }
        label
    }
}

impl Settings {
    pub fn validate(
        activation: &str,
        failsafe: &str,
        interval: &str,
    ) -> Result<Self, ValidationError> {
        let activation = Hotkey::parse(activation, ShortcutField::Activation)?;
        let failsafe = Hotkey::parse(failsafe, ShortcutField::Failsafe)?;
        Self::from_recorded(Some(activation), Some(failsafe), interval)
    }

    pub fn from_recorded(
        activation: Option<Hotkey>,
        failsafe: Option<Hotkey>,
        interval: &str,
    ) -> Result<Self, ValidationError> {
        let activation =
            activation.ok_or(ValidationError::MissingShortcut(ShortcutField::Activation))?;
        let failsafe = failsafe.ok_or(ValidationError::MissingShortcut(ShortcutField::Failsafe))?;
        if activation == failsafe {
            return Err(ValidationError::DuplicateShortcuts);
        }

        let interval = interval.trim();
        if !interval.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ValidationError::InvalidInterval);
        }
        let interval_ms = interval
            .parse::<u32>()
            .ok()
            .filter(|value| (MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(value))
            .ok_or(ValidationError::InvalidInterval)?;
        Ok(Self {
            activation,
            failsafe,
            interval_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_shortcuts_and_interval() {
        let settings = Settings::validate(" shift + ctrl + f8 ", "Alt + esc", " 120 ").unwrap();
        assert_eq!(settings.activation.label(), "Ctrl+Shift+F8");
        assert_eq!(settings.activation.modifiers, Modifiers(0x0006));
        assert_eq!(settings.activation.virtual_key, 0x77);
        assert_eq!(settings.failsafe.label(), "Alt+Esc");
        assert_eq!(settings.interval_ms, 120);
    }

    #[test]
    fn rejects_invalid_or_duplicate_shortcuts() {
        use ShortcutField::{Activation, Failsafe};
        use ValidationError::*;

        for (shortcut, expected) in [
            ("", MissingShortcut(Failsafe)),
            ("F9", InvalidModifiers(Failsafe)),
            ("Win+F9", InvalidModifiers(Failsafe)),
            ("Ctrl+Ctrl+F9", InvalidModifiers(Failsafe)),
            ("Ctrl++A", InvalidModifiers(Failsafe)),
            ("Ctrl+F12", InvalidKey(Failsafe)),
            ("Ctrl+Numpad1", InvalidKey(Failsafe)),
            ("ctrl + shift + f8", DuplicateShortcuts),
        ] {
            assert_eq!(
                Settings::validate("Shift+Ctrl+F8", shortcut, "100"),
                Err(expected)
            );
        }
        assert_eq!(
            Settings::validate("", "Ctrl+F9", "100"),
            Err(MissingShortcut(Activation))
        );
    }

    #[test]
    fn accepts_only_ascii_whole_intervals_in_the_timer_range() {
        for (text, value) in [
            ("10", MIN_INTERVAL_MS),
            ("2147483647", MAX_INTERVAL_MS),
            (" 0010 ", 10),
        ] {
            assert_eq!(
                Settings::validate("Ctrl+1", "Ctrl+2", text)
                    .unwrap()
                    .interval_ms,
                value
            );
        }
        for text in [
            "",
            "9",
            "-25",
            "10.5",
            "2147483648",
            "true",
            "+10",
            "1,000",
            "１０",
        ] {
            assert_eq!(
                Settings::validate("Ctrl+1", "Ctrl+2", text),
                Err(ValidationError::InvalidInterval)
            );
        }
    }
}
