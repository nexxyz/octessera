use super::midi_note_in::audio;
use super::*;
use realtime_engine::synth::{bend_position, BEND_LSB, BEND_MSB, MIRROR_BEND_MSB};
use std::time::{Duration, Instant};

fn bend_events(messages: &[RunnerMessage]) -> Vec<(u8, u8, u8)> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel,
                controller,
                value,
            } if channel == 0 && (controller == BEND_MSB || controller == BEND_LSB) => {
                Some((channel, controller, value))
            }
            _ => None,
        })
        .collect()
}

fn position(events: &[(u8, u8, u8)]) -> Option<u16> {
    let msb = events.iter().rev().find(|event| event.1 == BEND_MSB)?;
    let lsb = events.iter().rev().find(|event| event.1 == BEND_LSB)?;
    Some(u16::from(msb.2) << 7 | u16::from(lsb.2))
}

fn strip_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    for layer in 1..runner.transpose.enabled.len() {
        runner.transpose.enabled[layer] = false;
    }
    runner
}

fn settle(runner: &mut NativeRunner, after: Duration) -> Vec<RunnerMessage> {
    runner
        .advance_xy_smoothing_at(Instant::now() + after)
        .unwrap();
    runner.messages_without_snapshot().unwrap()
}

#[test]
fn holding_the_strip_glides_the_layers_slot_to_the_bend_and_release_springs_back() {
    let mut runner = strip_runner();
    runner.instruments[0].bend_range = 12;

    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    assert!(
        bend_events(&pressed).is_empty() || position(&bend_events(&pressed)).unwrap() < 16000,
        "the first block is mid-glide at most"
    );
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Bend +100%")
    );
    let held = settle(&mut runner, Duration::from_millis(100));
    assert_eq!(position(&bend_events(&held)), Some(bend_position(12.0)));
    assert!(
        runner.next_xy_glide_deadline().is_none(),
        "the glide is over"
    );

    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 7, "y": 7 }),
    );
    let back = settle(&mut runner, Duration::from_millis(200));
    assert_eq!(position(&bend_events(&back)), Some(8192));
}

#[test]
fn each_strip_column_bends_by_its_share_and_center_bends_nothing() {
    for (x, percent) in [(1, -100.0), (2, -67.0), (3, -33.0), (5, 33.0), (6, 67.0)] {
        let mut runner = strip_runner();
        runner.instruments[0].bend_range = 12;
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 7 }));
        let events = bend_events(&settle(&mut runner, Duration::from_millis(100)));
        assert_eq!(
            position(&events),
            Some(bend_position(12.0 * percent / 100.0)),
            "column {x}"
        );
    }
    let mut runner = strip_runner();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 4, "y": 7 }));
    assert!(bend_events(&settle(&mut runner, Duration::from_millis(100))).is_empty());
}

#[test]
fn a_layer_with_transpose_off_or_an_ineligible_sampler_is_not_bent() {
    let mut runner = strip_runner();
    runner.transpose.enabled[0] = false;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    assert!(bend_events(&settle(&mut runner, Duration::from_millis(100))).is_empty());

    let mut runner = strip_runner();
    runner.instruments[0].kind = InstrumentType::Sampler;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    assert!(bend_events(&settle(&mut runner, Duration::from_millis(100))).is_empty());
    runner.instruments[0].sample_follow_transpose = true;
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 7, "y": 7 }),
    );
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    assert!(!bend_events(&settle(&mut runner, Duration::from_millis(100))).is_empty());
}

#[test]
fn the_bend_row_is_live_only_and_bends_by_its_share_of_the_range() {
    let mut runner = strip_runner();
    runner.instruments[0].bend_range = 12;
    assert!(runner
        .menu
        .set_number_value_for_key("instruments.0.bend", 50));
    runner
        .apply_or_schedule_menu_key("instruments.0.bend")
        .unwrap();
    let events = bend_events(&runner.messages_without_snapshot().unwrap());
    assert_eq!(position(&events), Some(bend_position(6.0)));

    let saved = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    let slot = &saved["runtimeConfig"]["instruments"][0];
    assert!(slot.get("bend").is_none(), "the Bend row is never saved");
    assert_eq!(slot["bendRange"], 12);
    runner.apply_patch_payload_preserving_device(saved).unwrap();
    assert_eq!(runner.instruments[0].bend_pct, 0, "a load resets it");
}

#[test]
fn a_cc_in_slot_on_the_bend_row_bends_the_slot_and_never_saves() {
    let mut runner = strip_runner();
    runner.test_set_midi_enabled(true);
    runner.instruments[0].bend_range = 12;
    super::in_place_menu_actions::press_key(&mut runner, "midiCc.0.target.instruments.0.bend");
    assert_eq!(
        runner.midi_cc_mappings[0]
            .target
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.bend")
    );
    let marks = runner.fast_autosave_marks;
    let change = crate::MidiControlChange::parse(&[0xB0, 1, 127]).unwrap();
    let messages = runner.send(change.into()).unwrap();
    assert_eq!(position(&bend_events(&messages)), Some(bend_position(12.0)));
    assert_eq!(runner.instruments[0].bend_pct, 100);
    assert_eq!(
        runner.fast_autosave_marks, marks,
        "a live knob marks no patch dirty"
    );
}

#[test]
fn a_patch_load_clears_a_bend_rows_lfo_and_ramp_and_recenters_the_slot() {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].bend_range = 12;
    runner.set_bend_row_lfo(0, Some(100.0));
    runner.queue_slot_bends();
    assert_eq!(
        position(&bend_events(&runner.messages_without_snapshot().unwrap())),
        Some(bend_position(12.0))
    );
    let payload = runner.config_payload();
    runner.apply_config_payload(payload).unwrap();
    let sent = bend_events(&runner.messages_without_snapshot().unwrap());
    assert_eq!(position(&sent), Some(8192));
}

#[test]
fn the_strip_does_nothing_while_no_layer_is_on_or_eligible_and_follows_eligibility_changes() {
    let mut runner = strip_runner();
    runner.instruments[0].bend_range = 12;
    runner.transpose.enabled[0] = false;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    assert_eq!(
        runner.bend_strip_held(),
        None,
        "nothing to bend, nothing held"
    );
    assert!(runner
        .display
        .toast
        .as_ref()
        .is_none_or(|toast| !toast.message.starts_with("Bend")));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 7, "y": 7 }),
    );

    runner.transpose.enabled[0] = true;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    settle(&mut runner, Duration::from_millis(100));
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner
        .apply_or_schedule_menu_key("instruments.0.sample.followTranspose")
        .ok();
    let events = bend_events(&runner.messages_without_snapshot().unwrap());
    assert_eq!(
        position(&events),
        Some(8192),
        "a held strip lets go of a slot that stops following Transpose"
    );
}

fn factory_strip_runner(slot: usize) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    runner.instruments[slot].bend_range = 4;
    runner.instruments[slot].sample_follow_transpose = true;
    std::sync::Arc::make_mut(&mut runner.instruments[slot].drum_config)["followTranspose"] =
        json!(true);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    runner
}

fn held_strip_position(runner: &mut NativeRunner, slot: usize, x: usize) -> Option<u16> {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": 7 }));
    let mut events = Vec::new();
    let start = Instant::now();
    for step in 1..=10u64 {
        runner
            .advance_xy_smoothing_at(start + Duration::from_millis(step * 40))
            .unwrap();
        events.extend(bend_events_on(
            &runner.messages_without_snapshot().unwrap(),
            slot,
        ));
    }
    let held = position(&events);
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": 7 }));
    settle(runner, Duration::from_millis(400));
    internal_pulses(runner, 4);
    held
}

fn bend_events_on(messages: &[RunnerMessage], slot: usize) -> Vec<(u8, u8, u8)> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel,
                controller,
                value,
            } if usize::from(channel) == slot
                && (controller == BEND_MSB || controller == BEND_LSB) =>
            {
                Some((channel, controller, value))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_strip_bends_a_sampler_and_a_drum_played_by_a_step_layer_by_their_whole_range() {
    for slot in [1usize, 5] {
        let mut runner = factory_strip_runner(slot);
        super::midi_note_in::press_play(&mut runner);
        internal_pulses(&mut runner, 48);
        assert_eq!(
            held_strip_position(&mut runner, slot, 7),
            Some(bend_position(4.0)),
            "slot {slot} up"
        );
        assert_eq!(
            held_strip_position(&mut runner, slot, 1),
            Some(bend_position(-4.0)),
            "slot {slot} down"
        );
        for other in (0..8).filter(|&other| other != slot) {
            device_input(
                &mut runner,
                json!({ "type": "grid_press", "x": 0, "y": other }),
            );
            device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": 0, "y": other }),
            );
        }
        assert_eq!(
            held_strip_position(&mut runner, slot, 7),
            Some(bend_position(4.0)),
            "slot {slot} with the other layers' Transpose off"
        );
        for other in (0..8).filter(|&other| other != slot) {
            assert!(
                bend_events_on(&runner.messages_without_snapshot().unwrap(), other).is_empty(),
                "slot {other} is not bent by a layer that does not play it"
            );
        }
    }
}

#[test]
fn an_lfo_on_the_bend_row_swings_both_ways_around_the_saved_zero() {
    use super::tempo_lfo::lfo_on;
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].bend_range = 2;
    lfo_on(&mut runner, "instruments.0.bend", "1/8", 100);
    super::midi_note_in::press_play(&mut runner);
    let mut positions = Vec::new();
    for _ in 0..96 {
        let messages = internal_pulses(&mut runner, 1);
        positions.extend(position(&bend_events(&messages)));
        let rest = runner.messages_without_snapshot().unwrap();
        positions.extend(position(&bend_events(&rest)));
    }
    let (lowest, highest) = (
        positions.iter().min().copied().unwrap(),
        positions.iter().max().copied().unwrap(),
    );
    assert!(
        lowest <= bend_position(-2.0) + 20 && highest >= bend_position(2.0) - 20,
        "{lowest}..{highest}"
    );
}

/// The runtime a MIDI Inst. slot's bend goes through: turning MIDI Active off puts the bend at
/// center on the wire before MIDI out goes quiet.
#[test]
fn midi_active_turning_off_sends_the_center_bend_to_a_midi_inst_slots_channel() {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].midi_enabled = true;
    runner.instruments[0].midi_channel = 3;
    runner.audio_io.usb_midi_out_enabled = true;
    runner.rebuild_menu();
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig {
        bpm: 120.0,
        sync_source: crate::SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: 0,
        midi_echo_guard: false,
    });
    let mut host = crate::tests::support::FakeHost::default();
    let bend = crate::MidiControlChange::parse(&[0xE0, 0x7F, 0x7F]).unwrap();
    let mut messages = runner.send(bend.into()).unwrap();
    runner.append_runtime_config_if_changed(&mut messages);
    runtime.ingest_runner_messages(messages, &mut host).unwrap();
    assert!(host
        .midi_messages
        .iter()
        .any(|bytes| bytes == &[0xE2, 0x7F, 0x7F]));
    host.midi_messages.clear();

    assert!(runner.menu.set_bool_value_for_key("midiEnabled", false));
    runner.apply_or_schedule_menu_key("midiEnabled").unwrap();
    let mut messages = runner.messages_without_snapshot().unwrap();
    runner.append_runtime_config_if_changed(&mut messages);
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::RuntimeConfigChanged { config } if !config.midi_out_enabled
    )));
    runtime.ingest_runner_messages(messages, &mut host).unwrap();
    assert!(
        host.midi_messages
            .iter()
            .any(|bytes| bytes == &[0xE2, 0x00, 0x40]),
        "{:?}",
        host.midi_messages
    );
}

#[test]
fn a_bend_row_binding_on_an_aux_turn_marks_no_patch_dirty() {
    let mut runner = strip_runner();
    runner.instruments[0].bend_range = 12;
    assert!(runner.menu.focus_item_key("instruments.0.bend"));
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some("instruments.0.bend")
    );
    let marks = runner.fast_autosave_marks;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 5 }),
    );
    settle(&mut runner, Duration::from_millis(300));
    assert_ne!(runner.instruments[0].bend_pct, 0, "the turn moved the row");
    assert_eq!(
        runner.fast_autosave_marks, marks,
        "a live knob marks no patch dirty"
    );
}

fn mirrored_msbs(messages: &[RunnerMessage]) -> Vec<u8> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel: 0,
                controller,
                value,
            } if *controller == MIRROR_BEND_MSB => Some(*value),
            _ => None,
        })
        .collect()
}

#[test]
fn bend_range_0_mirrors_no_bend_to_midi_out_and_the_mirror_follows_range_changes_with_the_wheel_held(
) {
    let wheel = crate::MidiControlChange::parse(&[0xE0, 0x7F, 0x7F]).unwrap();
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].bend_range = 12;
    let messages = runner.send(wheel.into()).unwrap();
    assert_eq!(mirrored_msbs(&messages).last(), Some(&127));

    for (range, mirrored) in [(0, 64), (12, 127), (0, 64)] {
        assert!(runner
            .menu
            .set_number_value_for_key("instruments.0.bendRange", range));
        runner
            .apply_or_schedule_menu_key("instruments.0.bendRange")
            .unwrap();
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(
            mirrored_msbs(&messages).last(),
            Some(&mirrored),
            "range {range}"
        );
    }
}

fn bent_runner_for_panic(kind: InstrumentType) -> NativeRunner {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].kind = kind;
    runner.instruments[0].bend_range = 12;
    runner.instruments[0].midi_enabled = true;
    runner.instruments[0].midi_channel = 3;
    runner.rebuild_menu();
    runner.instruments[0].bend_pct = 50;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    settle(&mut runner, Duration::from_millis(300));
    runner.queue_slot_bends();
    runner.messages_without_snapshot().unwrap();
    runner
}

#[test]
fn panic_puts_the_bend_rows_and_the_strip_at_rest_for_internal_and_midi_inst_slots() {
    for kind in [InstrumentType::Synth, InstrumentType::Midi] {
        let mut runner = bent_runner_for_panic(kind);
        runner
            .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
            .unwrap();
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(runner.instruments[0].bend_pct, 0, "{kind:?}");
        assert_eq!(runner.bend_strip_held(), None);
        assert_eq!(runner.menu.number_for_key("instruments.0.bend"), Some(0));
        let center = if kind == InstrumentType::Midi {
            messages.iter().any(|message| {
                matches!(message,
                RunnerMessage::MidiEvents { events } if events.contains(&MusicalEvent::Cc {
                    channel: 2, controller: BEND_MSB, value: 64 }))
            })
        } else {
            position(&bend_events(&messages)) == Some(8192)
        };
        assert!(center, "{kind:?}: {messages:?}");
    }
}

#[test]
fn panic_releases_a_cc_in_source_on_the_bend_row_so_an_lfo_swings_around_zero_again() {
    use super::tempo_lfo::lfo_on;
    let mut runner = bent_runner_for_panic(InstrumentType::Synth);
    runner.test_set_midi_enabled(true);
    super::in_place_menu_actions::press_key(&mut runner, "midiCc.0.target.instruments.0.bend");
    let change = crate::MidiControlChange::parse(&[0xB0, 1, 127]).unwrap();
    runner.send(change.into()).unwrap();
    assert_eq!(runner.instruments[0].bend_pct, 100);
    lfo_on(&mut runner, "instruments.0.bend", "1/8", 40);
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    assert_eq!(runner.menu.number_for_key("instruments.0.bend"), Some(0));
    super::midi_note_in::press_play(&mut runner);
    let mut positions = Vec::new();
    for _ in 0..48 {
        let messages = internal_pulses(&mut runner, 1);
        positions.extend(position(&bend_events(&messages)));
    }
    let (lowest, highest) = (
        positions.iter().min().copied().unwrap(),
        positions.iter().max().copied().unwrap(),
    );
    assert!(
        highest < bend_position(6.0) && lowest > bend_position(-6.0),
        "{lowest}..{highest}"
    );
}
