use super::*;

pub(crate) fn looper_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "looper".into(),
        behavior_config: json!({ "mode": "overdub", "lengthSteps": 2 }),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    super::midi_note_in::press_play(&mut runner);
    runner
}

pub(crate) fn looper_mode_and_step(runner: &NativeRunner) -> (String, usize) {
    match runner.active_engine().state() {
        platform_core::NativeBehaviorState::Looper(state) => {
            (state.mode.as_str().to_string(), state.step_index)
        }
        _ => panic!("expected looper state"),
    }
}

pub(crate) fn has_note_off(messages: &[RunnerMessage]) -> bool {
    messages.iter().any(|message| match message {
        RunnerMessage::MusicalEvents { events } => events
            .iter()
            .any(|event| matches!(event, platform_core::MusicalEvent::NoteOff { .. })),
        _ => false,
    })
}

pub(crate) fn pulse_step(runner: &mut NativeRunner) {
    internal_pulses(runner, 12);
}

mod factory_groove;
mod finger_up;
mod held_drum_key;
mod held_keyboard_key;
mod length_edit;
mod loop_place;
mod recording_step;
mod section_1;
mod section_2;
mod taps;
