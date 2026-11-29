use std::path::Path;

use eframe::egui;

use crate::recording::{CANCELED, Recorder, RecordingKey};
use crate::session::SessionUpdate;
use crate::settings::{DEFAULT_INTERVAL_MS, Settings, ShortcutField, ValidationError};
use crate::store::{load_settings, save_settings};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Phase {
    Disarmed,
    Arming,
    Armed,
    Clicking,
    Disarming,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FormAction {
    Arm,
    Disarm,
}

pub(crate) struct Form {
    recorder: Recorder,
    interval: String,
    pub phase: Phase,
    pub status: String,
    settings_notice: Option<String>,
    focus_first_recorder: bool,
}

impl Form {
    pub fn restore(path: &Path) -> Self {
        let mut form = Self {
            recorder: Recorder::default(),
            interval: DEFAULT_INTERVAL_MS.to_string(),
            phase: Phase::Disarmed,
            status: "Disarmed. Record both shortcuts to arm.".to_owned(),
            settings_notice: None,
            focus_first_recorder: true,
        };
        match load_settings(path) {
            Ok(Some(settings)) => {
                form.display_settings(settings);
                form.status = "Disarmed. Click Arm to enable the shortcuts.".to_owned();
                form.focus_first_recorder = false;
            }
            Ok(None) => {}
            Err(error) => form.settings_notice = Some(format!("Could not load settings. {error}")),
        }
        form
    }

    fn display_settings(&mut self, settings: Settings) {
        self.recorder.activation = Some(settings.activation);
        self.recorder.failsafe = Some(settings.failsafe);
        self.interval = settings.interval_ms.to_string();
    }

    pub fn handle_recording_key(&mut self, key: RecordingKey) -> (bool, bool) {
        let (consumed, notice) = self.recorder.handle_key(key);
        let changed = notice.is_some();
        if let Some(notice) = notice {
            self.status = notice;
        }
        (consumed, changed)
    }

    pub fn cancel_recording(&mut self) {
        if self.recorder.cancel() {
            self.status = CANCELED.to_owned();
        }
    }

    pub fn validated_settings(&self) -> Result<Settings, ValidationError> {
        Settings::from_recorded(
            self.recorder.activation,
            self.recorder.failsafe,
            &self.interval,
        )
    }

    pub fn set_phase(&mut self, phase: Phase) {
        self.phase = phase;
        self.status = match phase {
            Phase::Disarmed => "Disarmed.",
            Phase::Arming => "Arming…",
            Phase::Armed => "Armed",
            Phase::Clicking => "Clicking",
            Phase::Disarming => "Disarming…",
        }
        .to_owned();
    }

    pub fn apply_update(&mut self, update: SessionUpdate, path: &Path) {
        let phase = match update {
            SessionUpdate::Armed(settings) => {
                self.display_settings(settings);
                self.settings_notice = save_settings(path, settings)
                    .err()
                    .map(|error| format!("Could not save settings. {error}"));
                Phase::Armed
            }
            SessionUpdate::Paused => Phase::Armed,
            SessionUpdate::Clicking => Phase::Clicking,
            SessionUpdate::Disarmed(notice) => {
                self.set_phase(Phase::Disarmed);
                if let Some(notice) = notice {
                    self.status.push(' ');
                    self.status.push_str(&notice);
                }
                return;
            }
        };
        if self.phase != Phase::Disarming {
            self.set_phase(phase);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<FormAction> {
        let editable = self.phase == Phase::Disarmed;
        egui::Grid::new("settings")
            .num_columns(3)
            .spacing([14.0, 10.0])
            .show(ui, |ui| {
                self.shortcut_row(ui, ShortcutField::Activation, editable);
                self.shortcut_row(ui, ShortcutField::Failsafe, editable);
                let label = ui.label("Interval (ms)");
                let mut read_only;
                let editor = if editable {
                    egui::TextEdit::singleline(&mut self.interval)
                } else {
                    read_only = self.interval.as_str();
                    egui::TextEdit::singleline(&mut read_only)
                };
                let interval = ui.add(editor.desired_width(150.0)).labelled_by(label.id);
                if interval.has_focus() {
                    self.cancel_recording();
                }
                ui.end_row();
            });

        ui.add_space(10.0);
        let action = ui
            .allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    let (label, action) = if editable {
                        ("Arm", FormAction::Arm)
                    } else {
                        ("Disarm", FormAction::Disarm)
                    };
                    let enabled =
                        self.recorder.active().is_none() && self.phase != Phase::Disarming;
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(label).min_size(egui::vec2(80.0, 0.0)),
                    )
                    .clicked()
                    .then_some(action)
                },
            )
            .inner;
        ui.add_space(8.0);
        ui.label(&self.status);
        if let Some(notice) = &self.settings_notice {
            ui.label(notice);
        }
        action
    }

    fn shortcut_row(&mut self, ui: &mut egui::Ui, field: ShortcutField, enabled: bool) {
        let (title, hotkey) = match field {
            ShortcutField::Activation => ("Activation shortcut", self.recorder.activation),
            ShortcutField::Failsafe => ("Failsafe shortcut", self.recorder.failsafe),
        };
        ui.label(title);
        ui.label(hotkey.map_or_else(|| "Not set".to_owned(), |key| key.label()));

        let recording = self.recorder.active() == Some(field);
        let (label, accessible_label) = if recording {
            (
                "Cancel",
                format!("Cancel {} shortcut recording", field.name()),
            )
        } else {
            ("Record", format!("Record {} shortcut", field.name()))
        };
        let button = ui.add_enabled(
            enabled,
            egui::Button::new(label).min_size(egui::vec2(80.0, 0.0)),
        );
        button.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, enabled, &accessible_label)
        });
        if field == ShortcutField::Activation && std::mem::take(&mut self.focus_first_recorder) {
            button.request_focus();
        }
        if button.clicked() {
            self.status = self.recorder.toggle(field);
            if self.recorder.active() == Some(field) {
                button.request_focus();
            }
        } else if recording && button.lost_focus() {
            self.cancel_recording();
        }
        ui.end_row();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Modifiers;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    fn form_harness(form: Form) -> Harness<'static, Form> {
        Harness::new_ui_state(
            |ui, form| {
                form.show(ui);
            },
            form,
        )
    }

    #[test]
    fn first_launch_and_python_reload_are_disarmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let first = form_harness(Form::restore(&path));
        assert_eq!(
            first.get_by_label("Interval (ms)").value().as_deref(),
            Some("100")
        );
        assert!(!first.get_by_label("Arm").accesskit_node().is_disabled());

        std::fs::write(
            &path,
            include_str!("../tests/fixtures/python_settings.json"),
        )
        .unwrap();
        let restored = form_harness(Form::restore(&path));
        assert_eq!(
            restored.get_by_label("Interval (ms)").value().as_deref(),
            Some("250")
        );
        assert_eq!(restored.state().phase, Phase::Disarmed);
        assert_eq!(
            restored.state().recorder.activation.unwrap().label(),
            "Ctrl+Alt+F8"
        );
    }

    #[test]
    fn record_cancel_and_interval_focus_update_the_form() {
        let dir = tempfile::tempdir().unwrap();
        let mut form = form_harness(Form::restore(&dir.path().join("settings.json")));
        form.get_by_label("Record activation shortcut").click();
        form.run();
        assert!(form.get_by_label("Arm").accesskit_node().is_disabled());
        form.get_by_label("Cancel activation shortcut recording")
            .click();
        form.run();
        assert!(!form.get_by_label("Arm").accesskit_node().is_disabled());

        form.get_by_label("Record failsafe shortcut").click();
        form.run();
        assert!(
            form.state_mut()
                .handle_recording_key(RecordingKey {
                    virtual_key: 0x78,
                    modifiers: Modifiers::SHIFT,
                    windows_key: false,
                })
                .0
        );
        form.run();
        assert_eq!(form.state().recorder.failsafe.unwrap().label(), "Shift+F9");
        form.get_by_label("Record failsafe shortcut").click();
        form.run();
        form.get_by_label("Interval (ms)").click();
        form.run();
        assert!(form.state().recorder.active().is_none());
        assert_eq!(form.state().recorder.failsafe.unwrap().label(), "Shift+F9");
    }

    #[test]
    fn corrupt_settings_keep_defaults_and_display_a_notice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{").unwrap();
        let form = form_harness(Form::restore(&path));
        assert_eq!(
            form.get_by_label("Interval (ms)").value().as_deref(),
            Some("100")
        );
        assert!(
            form.state()
                .settings_notice
                .as_ref()
                .unwrap()
                .starts_with("Could not load settings.")
        );
    }

    #[test]
    fn arm_saves_only_on_success_and_locks_the_session_controls() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = Settings::validate("Ctrl+Alt+F8", "Shift+Esc", "250").unwrap();
        let mut form = form_harness(Form::restore(&path));
        form.state_mut().phase = Phase::Arming;
        form.state_mut().apply_update(
            SessionUpdate::Disarmed(Some("Shortcut already in use.".to_owned())),
            &path,
        );
        form.run();
        assert!(!path.exists());
        assert_eq!(form.state().phase, Phase::Disarmed);
        assert!(form.state().status.contains("Shortcut already in use."));

        form.state_mut().phase = Phase::Arming;
        form.state_mut()
            .apply_update(SessionUpdate::Armed(settings), &path);
        form.run();
        assert_eq!(load_settings(&path).unwrap(), Some(settings));
        assert_eq!(form.state().phase, Phase::Armed);
        assert!(!form.get_by_label("Disarm").accesskit_node().is_disabled());
        assert!(
            form.get_by_label("Record activation shortcut")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            form.get_by_label("Interval (ms)")
                .accesskit_node()
                .is_read_only_or_disabled()
        );

        let separately_saved = Settings::validate("Ctrl+F7", "Alt+F9", "500").unwrap();
        crate::store::save_settings(&path, separately_saved).unwrap();
        form.state_mut()
            .apply_update(SessionUpdate::Clicking, &path);
        form.run();
        assert_eq!(form.state().status, "Clicking");
        form.state_mut().apply_update(SessionUpdate::Paused, &path);
        form.run();
        assert_eq!(form.state().status, "Armed");
        assert_eq!(load_settings(&path).unwrap(), Some(separately_saved));

        form.state_mut()
            .apply_update(SessionUpdate::Disarmed(None), &path);
        form.run();
        assert!(!form.get_by_label("Arm").accesskit_node().is_disabled());
        assert!(
            !form
                .get_by_label("Record activation shortcut")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            !form
                .get_by_label("Interval (ms)")
                .accesskit_node()
                .is_read_only_or_disabled()
        );
    }

    #[test]
    fn a_failed_save_keeps_the_session_armed_and_shows_the_error() {
        let dir = tempfile::tempdir().unwrap();
        let unusable_parent = dir.path().join("blocked");
        std::fs::write(&unusable_parent, "file").unwrap();
        let path = unusable_parent.join("settings.json");
        let settings = Settings::validate("Ctrl+Alt+F8", "Shift+Esc", "250").unwrap();
        let mut form = Form::restore(&path);
        form.phase = Phase::Arming;
        form.apply_update(SessionUpdate::Armed(settings), &path);
        assert_eq!(form.phase, Phase::Armed);
        assert!(
            form.settings_notice
                .unwrap()
                .starts_with("Could not save settings.")
        );
    }
}
