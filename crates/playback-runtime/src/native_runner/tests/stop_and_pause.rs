use super::midi_note_in::{keyboard_runner, send_note};
use super::*;
use crate::tests::support::FakeHost;
use crate::{HostMessage, PlaybackRuntime, RuntimeConfig};

const MIDI_CHANNEL: u8 = 2;

/// A Hold Synth on a Keys layer and a Hold MIDI instrument on another, behind the runtime.
struct Held {
    runtime: PlaybackRuntime,
    runner: NativeRunner,
    host: FakeHost,
}

impl Held {
    fn new() -> Self {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.test_set_midi_enabled(true);
        runner.midi.output_id = Some("out-1".into());
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.instruments[1].kind = InstrumentType::Midi;
        runner.instruments[1].note_behavior = NoteBehavior::Hold;
        runner.instruments[1].midi_enabled = true;
        runner.instruments[1].midi_channel = MIDI_CHANNEL + 1;
        runner.layers[1].link.note_preview = true;
        runner.layers[1].link.activate.slot = 1;
        runner.select_layer_behavior(1, "keys").unwrap();
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.rebuild_menu();
        runner.sync_engine_runtime_config();
        let mut held = Self {
            runtime: PlaybackRuntime::new(RuntimeConfig::default()),
            runner,
            host: FakeHost::default(),
        };
        held.input(json!({ "type": "other" }));
        held
    }

    fn input(&mut self, input: Value) {
        self.runtime
            .dispatch_host_message(
                HostMessage::DeviceInput {
                    input,
                    request_snapshot: None,
                },
                &mut self.runner,
                &mut self.host,
            )
            .unwrap();
    }

    fn tile(&mut self, x: usize, pressed: bool) {
        let kind = if pressed {
            "grid_press"
        } else {
            "grid_release"
        };
        self.input(json!({ "type": kind, "x": x, "y": 3 }));
    }

    fn synth_offs(&self) -> usize {
        let offs = self.host.musical_events.iter();
        offs.filter(|event| matches!(event, MusicalEvent::NoteOff { channel: 0, .. }))
            .count()
    }

    fn midi_ends(&self) -> usize {
        let ends = self.host.midi_messages.iter();
        ends.filter(|bytes| {
            bytes.first() == Some(&(0x80 | MIDI_CHANNEL))
                || bytes.as_slice() == [0xB0 | MIDI_CHANNEL, 123, 0]
        })
        .count()
    }
}

/// A plain Hold note on an internal and on a MIDI instrument, its finger held: through Pause it
/// keeps sounding until its finger-up, which ends it once; Stop silences the internal audio,
/// ends both notes and sends All Notes Off on the MIDI channel, and the finger-ups end nothing.
#[test]
fn pause_keeps_a_held_note_under_a_finger_and_stop_ends_it() {
    for stop in [false, true] {
        let mut held = Held::new();
        held.tile(2, true);
        held.runner.select_active_layer(1).unwrap();
        held.tile(4, true);
        assert_eq!(held.host.musical_events.len(), 1);
        assert_eq!(held.host.midi_messages.last(), Some(&vec![0x92, 66, 100]));

        if stop {
            held.input(json!({ "type": "button_shift", "pressed": true }));
        }
        held.input(json!({ "type": "button_s", "pressed": true }));
        held.input(json!({ "type": "button_shift", "pressed": false }));
        let (silences, ends) = if stop { (1, (1, 2)) } else { (0, (0, 0)) };
        assert_eq!(held.host.silence_calls, silences, "stop: {stop}");
        assert_eq!((held.synth_offs(), held.midi_ends()), ends, "stop: {stop}");

        held.tile(2, false);
        held.tile(4, false);
        let ends = if stop { (1, 2) } else { (1, 1) };
        assert_eq!((held.synth_offs(), held.midi_ends()), ends, "stop: {stop}");
    }
}

fn sampler_runner(note_behavior: NoteBehavior, note_off_cuts: bool) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].note_behavior = note_behavior;
    runner.instruments[0].note_off_cuts = note_off_cuts;
    runner.instruments[0].sample_assignments = vec![NativeSampleAssignment {
        x: 0,
        y: 2,
        sample_slot: 2,
        level: None,
        tune_semis: 0,
        tune_cents: 0,
    }];
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.sync_engine_runtime_config();
    runner
}

fn tile_releases(messages: &[RunnerMessage]) -> usize {
    let hits = messages.iter().flat_map(|message| match message {
        RunnerMessage::TileHits { hits } => hits.clone(),
        _ => Vec::new(),
    });
    hits.filter(|hit| hit.velocity == 0).count()
}

/// A step's Sampler hit: Pause stops a Hold (looping) tile and cuts a One-Shot sample whose
/// Note Off cuts, but lets one that ignores note-offs play out; Stop ends them all and silences
/// the internal audio.
#[test]
fn pause_ends_a_steps_sample_as_its_note_off_does_and_stop_cuts_it() {
    for (note_behavior, cuts, stop, released) in [
        (NoteBehavior::Hold, false, false, 1),
        (NoteBehavior::Oneshot, false, false, 0),
        (NoteBehavior::Oneshot, true, false, 1),
        (NoteBehavior::Hold, false, true, 1),
        (NoteBehavior::Oneshot, false, true, 1),
    ] {
        let mut runner = sampler_runner(note_behavior, cuts);
        let on = platform_core::TileTriggerKind::Activate;
        let struck = layer_event(&mut runner, 0, (0, 2), on);
        assert_eq!(tile_releases(&struck), 0);
        let ended = if stop {
            runner.send(HostMessage::TransportStop).unwrap()
        } else {
            device_input(&mut runner, json!({ "type": "button_s", "pressed": true }))
        };
        let case = format!("{note_behavior:?} cuts {cuts} stop {stop}");
        assert_eq!(tile_releases(&ended), released, "{case}");
        let silenced = ended.contains(&RunnerMessage::SilenceInternalAudio);
        assert_eq!(silenced, stop, "{case}");
        assert_eq!(runner.held_keys.held_count(), 0, "{case}");
    }
}

/// A step's press waiting for its tile's Delay Stamp never sounds after Pause or Stop, nor once the
/// transport plays again.
#[test]
fn pause_and_stop_drop_a_press_waiting_for_its_delay() {
    for stop in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.layers[0].link.stamp_every_tile("1/2", 0);
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.sync_engine_runtime_config();
        let on = platform_core::TileTriggerKind::Activate;
        let pressed = layer_event(&mut runner, 0, (2, 3), on);
        assert!(musical_note_ons(&pressed).is_empty());
        assert!(!runner.delayed_link_events[0].is_empty());

        if stop {
            runner.send(HostMessage::TransportStop).unwrap();
        } else {
            device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
        }
        assert!(runner.delayed_link_events[0].is_empty(), "stop: {stop}");
        device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
        let later = internal_pulses(&mut runner, 96);
        assert!(musical_note_ons(&later).is_empty(), "stop: {stop}");
    }
}

fn synth_note_offs(messages: &[RunnerMessage]) -> usize {
    let events = routed_events(messages, false);
    let offs = events.iter();
    offs.filter(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        .count()
}

/// An external Start from Paused and the armed bar resync rewind as Play from Stopped does: a
/// finger still down keeps its note until its finger-up.
#[test]
fn external_start_from_paused_and_bar_resync_keep_a_held_note() {
    for resync in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.test_set_midi_enabled(true);
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.transport.sync_source = SyncSource::External;
        runner.midi.clock_in_enabled = true;
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.sync_engine_runtime_config();
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

        let messages = if resync {
            runner.transport.current_ppqn_pulse = 90;
            runner.transport.pending_resync = true;
            runner
                .send(HostMessage::MidiRealtimeClock {
                    pulses: 8,
                    arrival: None,
                })
                .unwrap()
        } else {
            runner.transport.transport = RuntimeTransportState::Paused;
            runner.send(HostMessage::MidiRealtimeStart).unwrap()
        };
        assert_eq!(synth_note_offs(&messages), 0, "resync: {resync}");
        assert!(!runner.transport.pending_resync);

        let released = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        );
        assert_eq!(synth_note_offs(&released), 1, "resync: {resync}");
    }
}

/// A keyboard key held on an Arp layer and a scanning layer's lit tile struck on the same Hold
/// key after the Arp's turn: Stop ends the key once, and its key-up ends nothing more.
#[test]
fn stop_ends_another_layers_note_on_a_key_an_arp_layer_holds() {
    let mut runner = keyboard_runner("keys");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.speed = ArpSpeed::from_wire_name("1/1").unwrap();
    runner.select_layer_behavior(1, "sequencer").unwrap();
    runner.select_active_layer(1).unwrap();
    let layer = &mut runner.layers[1].link;
    layer.scan_mode = ScanMode::Scanning;
    layer.scan_axis = ScanAxis::Rows;
    layer.scan_unit = "1/16".into();
    layer.scan_sections = 1;
    layer.activate.slot = 0;
    layer.stable.slot = 0;
    scan_every_lit_step(layer);
    layer.note_preview = false;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    runner.select_active_layer(0).unwrap();

    let played = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    let [(_, key)] = musical_note_ons(&played)[..] else {
        panic!("{played:?}");
    };
    assert_eq!(
        musical_note_ons(&send_note(&mut runner, [0x90, key, 90])).len(),
        1
    );
    let struck: Vec<_> = (0..5)
        .flat_map(|_| internal_pulses(&mut runner, 10))
        .collect();
    assert_eq!(musical_note_ons(&struck), [(0, key)]);

    let mut ended = runner.send(HostMessage::TransportStop).unwrap();
    ended.extend(send_note(&mut runner, [0x80, key, 0]));
    assert_eq!(synth_note_offs(&ended), 1, "{ended:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A step's synth note: Pause sends it its note-off, which ends a Hold note and a One-Shot whose
/// Note Off cuts, while a One-Shot that ignores note-offs plays its Gate out.
#[test]
fn pause_ends_a_steps_note_as_its_note_off_does() {
    for (note_behavior, cuts, ended) in [
        (NoteBehavior::Hold, false, 1),
        (NoteBehavior::Oneshot, true, 1),
        (NoteBehavior::Oneshot, false, 0),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.instruments[0].note_behavior = note_behavior;
        runner.instruments[0].note_off_cuts = cuts;
        runner.instruments[0].gate.ms = 30_000;
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.sync_engine_runtime_config();
        let on = platform_core::TileTriggerKind::Activate;
        let struck = layer_event(&mut runner, 0, (2, 3), on);
        assert_eq!(musical_note_ons(&struck).len(), 1);

        let paused = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
        let case = format!("{note_behavior:?} cuts {cuts}");
        assert_eq!(synth_note_offs(&paused), ended, "{case}");
        assert!(
            !paused.contains(&RunnerMessage::SilenceInternalAudio),
            "{case}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "{case}");
    }
}

/// A finger held on a One-Shot synth: Pause keeps its sound, which its finger-up then ends when
/// its Note Off cuts; Stop cuts it, and the finger-up ends nothing more.
#[test]
fn pause_keeps_a_one_shot_sound_under_a_finger_and_stop_cuts_it() {
    for (cuts, stop, ended, lifted) in [
        (false, false, 0, 0),
        (true, false, 0, 1),
        (false, true, 1, 0),
        (true, true, 1, 0),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
        runner.instruments[0].note_off_cuts = cuts;
        runner.instruments[0].gate.ms = 30_000;
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.sync_engine_runtime_config();
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

        let ended_by = if stop {
            runner.send(HostMessage::TransportStop).unwrap()
        } else {
            device_input(&mut runner, json!({ "type": "button_s", "pressed": true }))
        };
        let case = format!("cuts {cuts} stop {stop}");
        assert_eq!(synth_note_offs(&ended_by), ended, "{case}");
        let released = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        );
        assert_eq!(synth_note_offs(&released), lifted, "{case}");
    }
}

/// A scanning layer's step moved by Play Transpose onto the note a keyboard key then holds down
/// on the same Hold Synth: the two keys share the voice, and Pause, which lets the step's key go,
/// leaves the keyboard's note sounding until its key-up, which ends it once.
#[test]
fn pause_keeps_a_keyboard_note_a_transposed_step_shares() {
    let mut runner = keyboard_runner("keys");
    runner.select_layer_behavior(1, "sequencer").unwrap();
    runner.select_active_layer(1).unwrap();
    let layer = &mut runner.layers[1].link;
    layer.scan_mode = ScanMode::Scanning;
    layer.scan_axis = ScanAxis::Rows;
    layer.scan_unit = "1/16".into();
    layer.scan_sections = 1;
    layer.activate.slot = 0;
    layer.stable.slot = 0;
    scan_every_lit_step(layer);
    layer.note_preview = false;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 0 }),
    );
    runner.select_active_layer(0).unwrap();
    runner.transpose.offsets[1] = 2;
    assert_eq!(runner.play_transpose_offset_for_layer(1), 2);
    assert_eq!(runner.play_transpose_offset_for_layer(0), 0);

    let played = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    let [(_, key)] = musical_note_ons(&played)[..] else {
        panic!("{played:?}");
    };
    let struck = send_note(&mut runner, [0x90, key, 90]);
    assert_eq!(musical_note_ons(&struck), [(0, key)]);
    assert_eq!(
        runner.held_keys.held(0).len(),
        2,
        "the step's key and the keyboard's"
    );

    let paused = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    assert_eq!(
        synth_note_offs(&paused),
        0,
        "{:?}",
        routed_events(&paused, false)
    );
    assert_eq!(runner.held_keys.held(0), [key]);

    let lifted = send_note(&mut runner, [0x80, key, 0]);
    assert_eq!(
        synth_note_offs(&lifted),
        1,
        "{:?}",
        routed_events(&lifted, false)
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}
