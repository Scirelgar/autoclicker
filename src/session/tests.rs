use super::*;
use std::collections::VecDeque;

const ACTIVATION: InputEvent = InputEvent::Hotkey(HotkeyId::Activation);
const FAILSAFE: InputEvent = InputEvent::Hotkey(HotkeyId::Failsafe);
const FIRST_WINDOW: WindowId = WindowId::new(100).unwrap();
const SECOND_WINDOW: WindowId = WindowId::new(200).unwrap();
const FIRST_TIMER: TimerId = TimerId::new(1).unwrap();
const SECOND_TIMER: TimerId = TimerId::new(2).unwrap();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Call {
    Register(HotkeyId, Hotkey),
    Unregister(HotkeyId),
    Watch(WindowId),
    Unwatch,
    StartTimer(u32),
    StopTimer(TimerId),
    Click,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Failure {
    Register(HotkeyId),
    Unregister(HotkeyId),
    Watch,
    Unwatch,
    StartTimer,
    StopTimer,
    Click,
    ReadEvent,
}

#[derive(Default)]
struct FakeInput {
    events: VecDeque<InputEvent>,
    foregrounds: VecDeque<Option<WindowId>>,
    failure: Option<Failure>,
    calls: Vec<Call>,
    timer_count: usize,
    stop_requested: bool,
    stop_on_registration: Option<HotkeyId>,
}

impl FakeInput {
    fn scripted(events: impl IntoIterator<Item = InputEvent>) -> Self {
        Self {
            events: events.into_iter().collect(),
            ..Self::default()
        }
    }

    fn try_operation(&self, failure: Failure) -> io::Result<()> {
        if self.failure == Some(failure) {
            Err(io::Error::other(format!("Could not {failure:?}.")))
        } else {
            Ok(())
        }
    }
}

impl InputBackend for FakeInput {
    fn register(&mut self, id: HotkeyId, hotkey: Hotkey) -> io::Result<()> {
        self.calls.push(Call::Register(id, hotkey));
        if self.stop_on_registration == Some(id) {
            self.stop_requested = true;
        }
        self.try_operation(Failure::Register(id))
    }

    fn unregister(&mut self, id: HotkeyId) -> io::Result<()> {
        self.calls.push(Call::Unregister(id));
        self.try_operation(Failure::Unregister(id))
    }

    fn foreground_window(&mut self) -> Option<WindowId> {
        self.foregrounds.pop_front().unwrap_or(Some(FIRST_WINDOW))
    }

    fn watch_foreground(&mut self, target: WindowId) -> io::Result<()> {
        self.calls.push(Call::Watch(target));
        self.try_operation(Failure::Watch)
    }

    fn unwatch_foreground(&mut self) -> io::Result<()> {
        self.calls.push(Call::Unwatch);
        self.try_operation(Failure::Unwatch)
    }

    fn start_timer(&mut self, interval_ms: u32) -> io::Result<TimerId> {
        self.calls.push(Call::StartTimer(interval_ms));
        self.try_operation(Failure::StartTimer)?;
        self.timer_count += 1;
        Ok(TimerId::new(self.timer_count).unwrap())
    }

    fn stop_timer(&mut self, id: TimerId) -> io::Result<()> {
        self.calls.push(Call::StopTimer(id));
        self.try_operation(Failure::StopTimer)
    }

    fn left_click(&mut self) -> io::Result<()> {
        self.calls.push(Call::Click);
        self.try_operation(Failure::Click)
    }

    fn next_event(&mut self) -> io::Result<InputEvent> {
        self.try_operation(Failure::ReadEvent)?;
        Ok(self.events.pop_front().unwrap_or(InputEvent::Stop))
    }

    fn stop_requested(&self) -> bool {
        self.stop_requested
    }
}

fn test_settings() -> Settings {
    Settings::validate("Ctrl+Alt+F8", "Ctrl+Alt+F9", "100").unwrap()
}

fn run(input: &mut FakeInput) -> Vec<SessionUpdate> {
    let mut updates = Vec::new();
    run_session(input, test_settings(), |update| updates.push(update));
    updates
}

#[test]
fn claims_failsafe_first_and_releases_both_hotkeys_on_idle_failsafe() {
    let settings = test_settings();
    let mut input = FakeInput::scripted([FAILSAFE, ACTIVATION]);
    let updates = run(&mut input);
    assert_eq!(updates[0], SessionUpdate::Armed(settings));
    assert!(
        matches!(&updates[1..], [SessionUpdate::Disarmed(Some(notice))] if notice.contains("Failsafe pressed"))
    );
    assert_eq!(
        input.calls,
        [
            Call::Register(HotkeyId::Failsafe, settings.failsafe),
            Call::Register(HotkeyId::Activation, settings.activation),
            Call::Unregister(HotkeyId::Activation),
            Call::Unregister(HotkeyId::Failsafe),
        ]
    );
}

#[test]
fn failed_registration_rolls_back_acquired_hotkeys() {
    let settings = test_settings();
    for failure in [HotkeyId::Failsafe, HotkeyId::Activation] {
        let mut input = FakeInput {
            failure: Some(Failure::Register(failure)),
            ..Default::default()
        };
        let updates = run(&mut input);
        assert!(
            matches!(updates.as_slice(), [SessionUpdate::Disarmed(Some(notice))] if notice.contains("Could not register"))
        );
        let mut calls = vec![Call::Register(HotkeyId::Failsafe, settings.failsafe)];
        if failure == HotkeyId::Activation {
            calls.push(Call::Register(HotkeyId::Activation, settings.activation));
            calls.push(Call::Unregister(HotkeyId::Failsafe));
        }
        assert_eq!(input.calls, calls);
    }
}

#[test]
fn already_requested_stop_prevents_registration() {
    let mut input = FakeInput {
        stop_requested: true,
        ..Default::default()
    };
    assert_eq!(run(&mut input), [SessionUpdate::Disarmed(None)]);
    assert!(input.calls.is_empty());
}

#[test]
fn activation_toggles_clicking_and_ignores_stale_timer_events() {
    let mut input = FakeInput::scripted([
        InputEvent::Tick(FIRST_TIMER),
        ACTIVATION,
        InputEvent::Tick(FIRST_TIMER),
        ACTIVATION,
        InputEvent::Tick(FIRST_TIMER),
        ACTIVATION,
        InputEvent::Tick(FIRST_TIMER),
        InputEvent::Tick(SECOND_TIMER),
        FAILSAFE,
        InputEvent::Tick(SECOND_TIMER),
    ]);

    let updates = run(&mut input);
    assert_eq!(
        updates[..4],
        [
            SessionUpdate::Armed(test_settings()),
            SessionUpdate::Clicking,
            SessionUpdate::Paused,
            SessionUpdate::Clicking
        ]
    );
    assert!(
        matches!(&updates[4..], [SessionUpdate::Disarmed(Some(notice))] if notice.contains("Failsafe pressed"))
    );
    assert_eq!(
        input.calls[2..],
        [
            Call::Watch(FIRST_WINDOW),
            Call::StartTimer(100),
            Call::Click,
            Call::StopTimer(FIRST_TIMER),
            Call::Unwatch,
            Call::Watch(FIRST_WINDOW),
            Call::StartTimer(100),
            Call::Click,
            Call::StopTimer(SECOND_TIMER),
            Call::Unwatch,
            Call::Unregister(HotkeyId::Activation),
            Call::Unregister(HotkeyId::Failsafe),
        ]
    );
}

#[test]
fn new_activation_after_pause_watches_the_new_window() {
    let mut input = FakeInput::scripted([
        ACTIVATION,
        ACTIVATION,
        ACTIVATION,
        InputEvent::Tick(SECOND_TIMER),
        InputEvent::Stop,
    ]);
    input.foregrounds = [
        FIRST_WINDOW,
        FIRST_WINDOW,
        FIRST_WINDOW,
        SECOND_WINDOW,
        SECOND_WINDOW,
        SECOND_WINDOW,
    ]
    .map(Some)
    .into();
    assert_eq!(
        run(&mut input),
        [
            SessionUpdate::Armed(test_settings()),
            SessionUpdate::Clicking,
            SessionUpdate::Paused,
            SessionUpdate::Clicking,
            SessionUpdate::Disarmed(None)
        ]
    );
    let watches: Vec<_> = input
        .calls
        .iter()
        .filter_map(|call| match call {
            Call::Watch(window) => Some(*window),
            _ => None,
        })
        .collect();
    assert_eq!(watches, [FIRST_WINDOW, SECOND_WINDOW]);
}

#[test]
fn focus_loss_disarms_without_waiting_for_a_tick() {
    let mut input = FakeInput::scripted([
        ACTIVATION,
        InputEvent::FocusLost,
        InputEvent::Tick(FIRST_TIMER),
    ]);
    assert_eq!(
        run(&mut input),
        [
            SessionUpdate::Armed(test_settings()),
            SessionUpdate::Clicking,
            SessionUpdate::Disarmed(Some("Target window lost focus.".to_owned()))
        ]
    );
    assert_eq!(
        input.calls[2..],
        [
            Call::Watch(FIRST_WINDOW),
            Call::StartTimer(100),
            Call::StopTimer(FIRST_TIMER),
            Call::Unwatch,
            Call::Unregister(HotkeyId::Activation),
            Call::Unregister(HotkeyId::Failsafe)
        ]
    );
}

#[test]
fn a_tick_rechecks_the_foreground_before_injecting_input() {
    for foreground in [Some(SECOND_WINDOW), None] {
        let mut input = FakeInput::scripted([ACTIVATION, InputEvent::Tick(FIRST_TIMER)]);
        input.foregrounds = [Some(FIRST_WINDOW), Some(FIRST_WINDOW), foreground].into();
        assert_eq!(
            run(&mut input).last().unwrap(),
            &SessionUpdate::Disarmed(Some("Target window lost focus.".to_owned()))
        );
        assert!(!input.calls.contains(&Call::Click));
    }
}

#[test]
fn activation_requires_a_stable_foreground_window_and_a_watch() {
    for (foregrounds, failure, expected) in [
        (vec![None], None, "Could not identify a foreground window."),
        (
            vec![Some(FIRST_WINDOW)],
            Some(Failure::Watch),
            "Could not Watch.",
        ),
        (
            vec![Some(FIRST_WINDOW), Some(SECOND_WINDOW)],
            None,
            "Target window lost focus.",
        ),
    ] {
        let mut input = FakeInput::scripted([ACTIVATION]);
        input.foregrounds = foregrounds.into();
        input.failure = failure;
        assert_eq!(
            run(&mut input),
            [
                SessionUpdate::Armed(test_settings()),
                SessionUpdate::Disarmed(Some(expected.to_owned()))
            ]
        );
        assert!(!input.calls.contains(&Call::StartTimer(100)));
    }
}

#[test]
fn failures_disarm_and_cleanup_attempts_every_acquired_resource() {
    for failure in [
        Failure::StartTimer,
        Failure::Click,
        Failure::StopTimer,
        Failure::Unwatch,
        Failure::ReadEvent,
        Failure::Unregister(HotkeyId::Activation),
    ] {
        let mut input =
            FakeInput::scripted([ACTIVATION, InputEvent::Tick(FIRST_TIMER), InputEvent::Stop]);
        input.failure = Some(failure);
        let updates = run(&mut input);
        assert!(
            matches!(updates.last(), Some(SessionUpdate::Disarmed(Some(notice))) if notice.starts_with("Could not"))
        );
        assert_eq!(
            input.calls[input.calls.len() - 2..],
            [
                Call::Unregister(HotkeyId::Activation),
                Call::Unregister(HotkeyId::Failsafe)
            ]
        );
        assert_eq!(
            input.calls.contains(&Call::Unwatch),
            failure != Failure::ReadEvent
        );
        assert_eq!(
            input.calls.contains(&Call::StopTimer(FIRST_TIMER)),
            !matches!(failure, Failure::ReadEvent | Failure::StartTimer)
        );
    }
}

#[test]
fn stop_releases_partial_startup_and_active_clicking() {
    let mut starting = FakeInput {
        stop_on_registration: Some(HotkeyId::Failsafe),
        ..Default::default()
    };
    assert_eq!(run(&mut starting), [SessionUpdate::Disarmed(None)]);
    assert_eq!(
        starting.calls,
        [
            Call::Register(HotkeyId::Failsafe, test_settings().failsafe),
            Call::Unregister(HotkeyId::Failsafe)
        ]
    );

    let mut active =
        FakeInput::scripted([ACTIVATION, InputEvent::Stop, InputEvent::Tick(FIRST_TIMER)]);
    assert_eq!(
        run(&mut active),
        [
            SessionUpdate::Armed(test_settings()),
            SessionUpdate::Clicking,
            SessionUpdate::Disarmed(None)
        ]
    );
    assert_eq!(
        active.calls[4..],
        [
            Call::StopTimer(FIRST_TIMER),
            Call::Unwatch,
            Call::Unregister(HotkeyId::Activation),
            Call::Unregister(HotkeyId::Failsafe)
        ]
    );
}
