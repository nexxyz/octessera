use super::{drain_midi_messages, RuntimeOutputSink, MIDI_REALTIME_BUDGET};
use crate::input::{midi_input_message, MidiMessage};
use playback_runtime::{
    HostAdapter, HostMessage, MusicalEvent, NativeRunner, NativeRunnerConfig, PlaybackRuntime,
    RuntimeAdapterError, RuntimeAudioCommand, RuntimeConfig, RuntimeIngest, RuntimePlatformRequest,
};

#[derive(Default)]
pub(super) struct TestHost {
    outputs: usize,
    pub(super) events: Vec<MusicalEvent>,
}

impl HostAdapter for TestHost {
    fn handle_tempo_anchor(
        &mut self,
        _anchor: &playback_runtime::TempoAnchor,
        _at: Option<std::time::Instant>,
    ) -> Result<(), playback_runtime::RuntimeAdapterError> {
        Ok(())
    }

    fn handle_musical_event(
        &mut self,
        event: &MusicalEvent,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.events.push(event.clone());
        Ok(())
    }

    fn handle_platform_effect(
        &mut self,
        _request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        Ok(Vec::new())
    }

    fn handle_audio_command(
        &mut self,
        _command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_midi_message(
        &mut self,
        _bytes: &[u8],
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }
}

impl RuntimeOutputSink for TestHost {
    fn dispatch_output(
        &mut self,
        _playback: &mut PlaybackRuntime,
        _runner: &mut NativeRunner,
        _output: RuntimeIngest,
    ) -> Result<(), String> {
        self.outputs += 1;
        Ok(())
    }
}

#[test]
fn control_changes_do_not_spend_the_realtime_budget_and_coalesce_per_drain() {
    let (tx, rx) = crate::runtime_handoff::channel::<MidiMessage>();
    for value in 0..40 {
        tx.send(midi_input_message(&[0xB0, 74, value])).unwrap();
    }
    for _ in 0..=MIDI_REALTIME_BUDGET {
        tx.send(midi_input_message(&[0xF8])).unwrap();
    }
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut host = TestHost::default();

    drain_midi_messages(&rx, &mut playback, &mut runner, &mut host);

    assert_eq!(host.outputs, MIDI_REALTIME_BUDGET + 1, "32 clocks + one CC");
    assert!(matches!(rx.try_recv(), Ok(MidiMessage::Realtime { .. })));
    assert!(rx.try_recv().is_err());
}

#[test]
fn polyphonic_pressure_does_not_spend_the_realtime_budget() {
    let (tx, rx) = crate::runtime_handoff::channel::<MidiMessage>();
    for value in 0..40 {
        tx.send(midi_input_message(&[0xA0, 60, value])).unwrap();
    }
    for bytes in [&[0xF8][..], &[0x90, 60, 100]] {
        tx.send(midi_input_message(bytes)).unwrap();
    }
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut host = TestHost::default();

    drain_midi_messages(&rx, &mut playback, &mut runner, &mut host);

    assert!(rx.try_recv().is_err(), "the clock and the key were reached");
}

#[test]
fn keyboard_notes_dispatch_one_by_one_as_they_arrive() {
    let (tx, rx) = crate::runtime_handoff::channel::<MidiMessage>();
    for bytes in [[0x90, 60, 100], [0x90, 64, 90], [0x80, 60, 0]] {
        tx.send(midi_input_message(&bytes)).unwrap();
    }
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut host = TestHost::default();

    drain_midi_messages(&rx, &mut playback, &mut runner, &mut host);

    assert_eq!(host.outputs, 3);
    assert!(rx.try_recv().is_err());
}

/// All Sound Off, All Notes Off and the channel mode changes let keys up, so each runs as it
/// arrives with the keys instead of coalescing with the other Control Changes.
#[test]
fn all_sound_and_notes_off_dispatch_as_they_arrive() {
    let (tx, rx) = crate::runtime_handoff::channel::<MidiMessage>();
    for bytes in [
        [0xB0, 120, 0],
        [0xB0, 120, 0],
        [0xB0, 123, 0],
        [0xB0, 126, 0],
    ] {
        tx.send(midi_input_message(&bytes)).unwrap();
    }
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut host = TestHost::default();

    drain_midi_messages(&rx, &mut playback, &mut runner, &mut host);

    assert_eq!(host.outputs, 4);
}

/// A CC that came in before a key runs before it, so a knob turned just before a note shapes it;
/// the CCs after the last key still coalesce.
#[test]
fn control_changes_run_before_the_key_that_followed_them() {
    let (tx, rx) = crate::runtime_handoff::channel::<MidiMessage>();
    for bytes in [
        [0xB0, 74, 10],
        [0xB0, 74, 20],
        [0x90, 60, 100],
        [0xB0, 74, 30],
        [0xB0, 74, 40],
    ] {
        tx.send(midi_input_message(&bytes)).unwrap();
    }
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut host = TestHost::default();

    drain_midi_messages(&rx, &mut playback, &mut runner, &mut host);

    assert_eq!(host.outputs, 3, "CC 20, the key, CC 40");
}
