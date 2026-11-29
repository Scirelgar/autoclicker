//! Win32 input for shortcut recording and the armed worker.

use std::cell::Cell;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HANDLE, HWND, SetLastError, WAIT_FAILED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOD_NOREPEAT, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEINPUT, RegisterHotKey, SendInput, UnregisterHotKey, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, KillTimer, MB_ICONERROR, MB_OK,
    MSG, MWMO_INPUTAVAILABLE, MessageBoxW, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, SetTimer, TranslateMessage, WINEVENT_OUTOFCONTEXT, WM_HOTKEY,
    WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN, WM_TIMER, WM_USER,
};
use winit::platform::windows::EventLoopBuilderExtWindows;

use crate::recording::RecordingKey;
use crate::session::{
    HotkeyId, InputBackend, InputEvent, SessionUpdate, TimerId, WindowId, run_session,
};
use crate::settings::{Hotkey, Modifiers, Settings};

#[derive(Clone, Default)]
pub(crate) struct RecordingWindow(Rc<Cell<HWND>>);

impl RecordingWindow {
    pub fn attach(&self, window: &impl HasWindowHandle) -> io::Result<()> {
        let raw_handle = window.window_handle().map_err(io::Error::other)?;
        let RawWindowHandle::Win32(handle) = raw_handle.as_raw() else {
            return Err(io::Error::other(
                "Could not find the Windows recorder window.",
            ));
        };
        self.0.set(handle.hwnd.get() as HWND);
        Ok(())
    }

    pub fn key_hook(
        self,
        mut capture: impl FnMut(RecordingKey) -> bool + 'static,
    ) -> eframe::EventLoopBuilderHook {
        Box::new(move |builder| {
            builder.with_msg_hook(move |message| {
                // Winit passes a pointer to the live MSG for the duration of the hook.
                let message = unsafe { &*message.cast::<MSG>() };
                if message.hwnd.is_null()
                    || message.hwnd != self.0.get()
                    || !matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN)
                {
                    return false;
                }
                let pressed = |key| {
                    // GetKeyState is relative to this UI thread's queued key message.
                    unsafe { GetKeyState(i32::from(key)) < 0 }
                };
                capture(RecordingKey {
                    virtual_key: message.wParam as u16,
                    modifiers: Modifiers::from_pressed(
                        pressed(VK_CONTROL),
                        pressed(VK_MENU),
                        pressed(VK_SHIFT),
                    ),
                    windows_key: pressed(VK_LWIN) || pressed(VK_RWIN),
                })
            });
        })
    }
}

pub(crate) fn show_launch_error(message: &str) {
    let title: Vec<u16> = "Autoclicker".encode_utf16().chain([0]).collect();
    let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
    // Both UTF-16 buffers are terminated and live for the synchronous call.
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

pub(crate) struct Worker {
    stop: Arc<StopEvent>,
    updates: mpsc::Receiver<SessionUpdate>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(settings: Settings, repaint: impl Fn() + Send + 'static) -> io::Result<Self> {
        let stop = Arc::new(StopEvent::new()?);
        let worker_stop = Arc::clone(&stop);
        let (send, updates) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("Autoclicker input".to_owned())
            .spawn(move || {
                let mut input = WindowsInput::new(worker_stop);
                let publish = |update| {
                    if send.send(update).is_ok() {
                        repaint();
                    }
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_session(&mut input, settings, publish);
                }));
                if result.is_err() {
                    publish(SessionUpdate::Disarmed(Some(
                        "The input worker stopped unexpectedly.".to_owned(),
                    )));
                }
            })?;
        Ok(Self {
            stop,
            updates,
            thread: Some(thread),
        })
    }

    pub fn request_stop(&self) -> io::Result<()> {
        self.stop.signal()
    }

    pub fn try_update(&self) -> Result<SessionUpdate, mpsc::TryRecvError> {
        self.updates.try_recv()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.request_stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct StopEvent(OwnedHandle);

impl StopEvent {
    fn new() -> io::Result<Self> {
        // The unnamed manual-reset event is created before either thread uses it.
        let handle = unsafe { CreateEventW(null(), 1, 0, null()) };
        if handle.is_null() {
            return Err(windows_error("Windows could not create a stop event."));
        }
        // CreateEventW returned a new owned handle.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    fn signal(&self) -> io::Result<()> {
        // The OwnedHandle keeps the event live for this call.
        if unsafe { SetEvent(self.0.as_raw_handle()) } == 0 {
            return Err(windows_error("Windows could not wake the input worker."));
        }
        Ok(())
    }

    fn signaled(&self) -> bool {
        // The event is never reset after a stop.
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }
}

#[derive(Clone, Copy)]
struct ForegroundWatch {
    hook: HWINEVENTHOOK,
    target: WindowId,
    lost: bool,
}

thread_local! {
    // WINEVENT_OUTOFCONTEXT delivers notifications on the installing worker thread.
    static FOREGROUND_WATCH: Cell<Option<ForegroundWatch>> = const { Cell::new(None) };
}

unsafe extern "system" fn foreground_changed(
    hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    FOREGROUND_WATCH.with(|slot| {
        if let Some(mut watch) = slot.get()
            && watch.hook == hook
            && WindowId::new(window as isize) != Some(watch.target)
        {
            watch.lost = true;
            slot.set(Some(watch));
        }
    });
}

struct WindowsInput {
    stop: Arc<StopEvent>,
}

impl WindowsInput {
    fn new(stop: Arc<StopEvent>) -> Self {
        let mut message = MSG::default();
        // Ensure the worker has a message queue before registering its thread hotkeys.
        unsafe { PeekMessageW(&mut message, null_mut(), WM_USER, WM_USER, PM_NOREMOVE) };
        Self { stop }
    }
}

impl InputBackend for WindowsInput {
    fn register(&mut self, id: HotkeyId, hotkey: Hotkey) -> io::Result<()> {
        // A null HWND associates the hotkey with this worker's message queue.
        let result = unsafe {
            RegisterHotKey(
                null_mut(),
                id as i32,
                registration_flags(hotkey),
                u32::from(hotkey.virtual_key()),
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn unregister(&mut self, id: HotkeyId) -> io::Result<()> {
        // Registration and unregistration run on the same worker.
        if unsafe { UnregisterHotKey(null_mut(), id as i32) } == 0 {
            return Err(windows_error("Windows could not release a shortcut."));
        }
        Ok(())
    }

    fn foreground_window(&mut self) -> Option<WindowId> {
        // Store the handle as a token for comparison. The target owns the window.
        WindowId::new(unsafe { GetForegroundWindow() } as isize)
    }

    fn watch_foreground(&mut self, target: WindowId) -> io::Result<()> {
        // The static callback reads this worker's thread-local state.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(foreground_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_null() {
            return Err(windows_error("Could not start watching the target window."));
        }
        FOREGROUND_WATCH.set(Some(ForegroundWatch {
            hook,
            target,
            lost: false,
        }));
        Ok(())
    }

    fn unwatch_foreground(&mut self) -> io::Result<()> {
        if let Some(watch) = FOREGROUND_WATCH.take() {
            // Clear the slot first so a queued callback cannot latch a stale watch.
            if unsafe { UnhookWinEvent(watch.hook) } == 0 {
                FOREGROUND_WATCH.set(Some(watch));
                return Err(windows_error("Could not stop watching the target window."));
            }
        }
        Ok(())
    }

    fn start_timer(&mut self, interval_ms: u32) -> io::Result<TimerId> {
        // Windows generates its own timer ID and posts ticks to the worker queue.
        TimerId::new(unsafe { SetTimer(null_mut(), 0, interval_ms, None) })
            .ok_or_else(|| windows_error("Windows could not start the click timer."))
    }

    fn stop_timer(&mut self, id: TimerId) -> io::Result<()> {
        // KillTimer leaves already posted ticks and Windows may reuse the ID.
        if unsafe { KillTimer(null_mut(), id.get()) } == 0 {
            return Err(windows_error("Windows could not stop the click timer."));
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, null_mut(), WM_TIMER, WM_TIMER, PM_REMOVE) } != 0
        {
        }
        Ok(())
    }

    fn left_click(&mut self) -> io::Result<()> {
        let inputs = [
            mouse_input(MOUSEEVENTF_LEFTDOWN),
            mouse_input(MOUSEEVENTF_LEFTUP),
        ];
        let size = size_of::<INPUT>() as i32;
        // Send the down and up together at the pointer's present location.
        let sent = unsafe {
            SetLastError(0);
            SendInput(inputs.len() as u32, inputs.as_ptr(), size)
        };
        if sent == inputs.len() as u32 {
            return Ok(());
        }
        let error = windows_error("Windows could not send a left click.");
        if sent == 1 {
            // The down was inserted. Attempt to release the button before disarming.
            unsafe { SendInput(1, &inputs[1], size) };
        }
        Err(error)
    }

    fn next_event(&mut self) -> io::Result<InputEvent> {
        loop {
            let mut message = MSG::default();
            // PeekMessageW also delivers out-of-context foreground callbacks.
            let has_message =
                unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0;
            if self.stop_requested() {
                return Ok(InputEvent::Stop);
            }
            if FOREGROUND_WATCH.get().is_some_and(|watch| watch.lost) {
                return Ok(InputEvent::FocusLost);
            }

            if !has_message {
                let handle: HANDLE = self.stop.0.as_raw_handle();
                // The owned event and its local handle stay valid for the wait.
                let ready = unsafe {
                    MsgWaitForMultipleObjectsEx(
                        1,
                        &handle,
                        INFINITE,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    )
                };
                if ready == WAIT_FAILED {
                    return Err(windows_error("Windows input became unavailable."));
                }
                continue;
            }

            match message.message {
                WM_QUIT => return Ok(InputEvent::Stop),
                WM_HOTKEY if message.wParam == HotkeyId::Failsafe as usize => {
                    return Ok(InputEvent::Hotkey(HotkeyId::Failsafe));
                }
                WM_HOTKEY if message.wParam == HotkeyId::Activation as usize => {
                    return Ok(InputEvent::Hotkey(HotkeyId::Activation));
                }
                WM_TIMER if message.hwnd.is_null() => {
                    if let Some(id) = TimerId::new(message.wParam) {
                        return Ok(InputEvent::Tick(id));
                    }
                }
                _ => {
                    // A live MSG from PeekMessageW may be a notification for a system window.
                    unsafe {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
        }
    }

    fn stop_requested(&self) -> bool {
        self.stop.signaled()
    }
}

impl Drop for WindowsInput {
    fn drop(&mut self) {
        // Retry the unhook if Windows reported a failure during normal cleanup.
        let _ = self.unwatch_foreground();
    }
}

fn registration_flags(hotkey: Hotkey) -> u32 {
    hotkey.modifiers().flags() | MOD_NOREPEAT
}

fn mouse_input(flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn windows_error(context: &str) -> io::Error {
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(0) {
        io::Error::other(context)
    } else {
        io::Error::new(error.kind(), format!("{context} {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn windows_registration_adds_the_no_repeat_flag() {
        let settings = Settings::validate("Ctrl+Alt+F8", "Ctrl+Alt+F9", "100").unwrap();
        assert_eq!(registration_flags(settings.activation), 0x4003);
        assert_eq!(settings.activation.virtual_key(), 0x77);
    }

    #[test]
    fn foreground_callback_latches_loss_until_its_watch_is_removed() {
        let hook = 1 as HWINEVENTHOOK;
        let stale_hook = 2 as HWINEVENTHOOK;
        let target = WindowId::new(100).unwrap();
        FOREGROUND_WATCH.set(Some(ForegroundWatch {
            hook,
            target,
            lost: false,
        }));
        let notify = |hook, window| unsafe {
            foreground_changed(hook, EVENT_SYSTEM_FOREGROUND, window as HWND, 0, 0, 0, 0)
        };
        notify(hook, 100);
        notify(stale_hook, 200);
        assert!(!FOREGROUND_WATCH.get().unwrap().lost);
        notify(hook, 200);
        notify(hook, 100);
        assert!(FOREGROUND_WATCH.take().unwrap().lost);
        notify(hook, 200);
        assert!(FOREGROUND_WATCH.get().is_none());
    }

    #[test]
    fn stop_event_wakes_the_native_message_pump() {
        let stop = Arc::new(StopEvent::new().unwrap());
        let worker_stop = Arc::clone(&stop);
        let (ready, wait_ready) = mpsc::channel();
        let (done, wait_done) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut input = WindowsInput::new(worker_stop);
            ready.send(()).unwrap();
            done.send(input.next_event()).unwrap();
        });
        wait_ready.recv_timeout(Duration::from_secs(3)).unwrap();
        stop.signal().unwrap();
        assert_eq!(
            wait_done
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .unwrap(),
            InputEvent::Stop
        );
        worker.join().unwrap();
    }
}
