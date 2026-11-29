//! State transitions for one armed session, independently of the UI and Win32.

use std::io;
use std::num::{NonZeroIsize, NonZeroUsize};

use crate::settings::{Hotkey, Settings};

const FOCUS_LOST_NOTICE: &str = "Target window lost focus.";

pub(crate) type WindowId = NonZeroIsize;
pub(crate) type TimerId = NonZeroUsize;

#[repr(i32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HotkeyId {
    Failsafe = 1,
    Activation = 2,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InputEvent {
    Hotkey(HotkeyId),
    Tick(TimerId),
    FocusLost,
    Stop,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum SessionUpdate {
    Armed(Settings),
    Clicking,
    Paused,
    Disarmed(Option<String>),
}

pub(crate) trait InputBackend {
    fn register(&mut self, id: HotkeyId, hotkey: Hotkey) -> io::Result<()>;
    fn unregister(&mut self, id: HotkeyId) -> io::Result<()>;
    fn foreground_window(&mut self) -> Option<WindowId>;
    fn watch_foreground(&mut self, target: WindowId) -> io::Result<()>;
    fn unwatch_foreground(&mut self) -> io::Result<()>;
    fn start_timer(&mut self, interval_ms: u32) -> io::Result<TimerId>;
    fn stop_timer(&mut self, id: TimerId) -> io::Result<()>;
    fn left_click(&mut self) -> io::Result<()>;
    fn next_event(&mut self) -> io::Result<InputEvent>;
    fn stop_requested(&self) -> bool;
}

pub(crate) fn run_session(
    backend: &mut impl InputBackend,
    settings: Settings,
    mut publish: impl FnMut(SessionUpdate),
) {
    let mut session = Session {
        backend,
        registered: Vec::with_capacity(2),
        target: None,
        timer: None,
    };
    let outcome = session.listen(settings, &mut publish);
    let cleanup = session.cleanup();
    let notice = outcome
        .and_then(|notice| cleanup.map(|()| notice))
        .unwrap_or_else(|error| Some(error.to_string()));
    publish(SessionUpdate::Disarmed(notice));
}

struct Session<'a, B: InputBackend> {
    backend: &'a mut B,
    registered: Vec<HotkeyId>,
    target: Option<WindowId>,
    timer: Option<TimerId>,
}

impl<B: InputBackend> Session<'_, B> {
    fn listen(
        &mut self,
        settings: Settings,
        publish: &mut impl FnMut(SessionUpdate),
    ) -> io::Result<Option<String>> {
        for (id, name, hotkey) in [
            (HotkeyId::Failsafe, "failsafe", settings.failsafe),
            (HotkeyId::Activation, "activation", settings.activation),
        ] {
            if self.backend.stop_requested() {
                return Ok(None);
            }
            self.backend.register(id, hotkey).map_err(|error| {
                io::Error::other(format!(
                    "Could not register the {name} shortcut ({}). {error}",
                    hotkey.label()
                ))
            })?;
            self.registered.push(id);
        }
        if self.backend.stop_requested() {
            return Ok(None);
        }
        publish(SessionUpdate::Armed(settings));

        while !self.backend.stop_requested() {
            let event = self.backend.next_event()?;
            if event == InputEvent::Stop || self.backend.stop_requested() {
                break;
            }
            if self.target.is_some_and(|target| {
                event == InputEvent::FocusLost || self.backend.foreground_window() != Some(target)
            }) {
                return Ok(Some(FOCUS_LOST_NOTICE.to_owned()));
            }
            match event {
                InputEvent::Hotkey(HotkeyId::Failsafe) => {
                    return Ok(Some(
                        "Failsafe pressed. Click Arm to enable the shortcuts again.".to_owned(),
                    ));
                }
                InputEvent::Hotkey(HotkeyId::Activation) if self.timer.is_some() => {
                    self.stop_clicking()?;
                    publish(SessionUpdate::Paused);
                }
                InputEvent::Hotkey(HotkeyId::Activation) => {
                    self.start_clicking(settings.interval_ms)?;
                    publish(SessionUpdate::Clicking);
                }
                InputEvent::Tick(id) if self.timer == Some(id) => self.backend.left_click()?,
                _ => {}
            }
        }
        Ok(None)
    }

    fn start_clicking(&mut self, interval_ms: u32) -> io::Result<()> {
        let target = self
            .backend
            .foreground_window()
            .ok_or_else(|| io::Error::other("Could not identify a foreground window."))?;
        self.backend.watch_foreground(target)?;
        self.target = Some(target);
        if self.backend.foreground_window() != Some(target) {
            return Err(io::Error::other(FOCUS_LOST_NOTICE));
        }
        self.timer = Some(self.backend.start_timer(interval_ms)?);
        Ok(())
    }

    fn stop_clicking(&mut self) -> io::Result<()> {
        let mut result = Ok(());
        if let Some(timer) = self.timer.take() {
            result = self.backend.stop_timer(timer);
        }
        if self.target.take().is_some() {
            result = result.and(self.backend.unwatch_foreground());
        }
        result
    }

    fn cleanup(&mut self) -> io::Result<()> {
        let mut result = self.stop_clicking();
        while let Some(id) = self.registered.pop() {
            result = result.and(self.backend.unregister(id));
        }
        result
    }
}

impl<B: InputBackend> Drop for Session<'_, B> {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

#[cfg(test)]
mod tests;
