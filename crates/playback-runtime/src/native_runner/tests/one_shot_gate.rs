//! A One-Shot Synth, FM, Plucked or MIDI Inst. holds each Link note for its Gate, in ms or as a
//! note value at the tempo the note starts at; an Arp turn keeps its own length, its Gate of the
//! Arp Speed.

use super::*;
use platform_core::MusicalEvent;

fn keys_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner
}

fn grid(runner: &mut NativeRunner, kind: &str, x: usize, y: usize) -> Vec<(u8, Option<u32>)> {
    let messages = device_input(runner, json!({ "type": kind, "x": x, "y": y }));
    routed_events(&messages, false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn {
                note, duration_ms, ..
            } => Some((note, duration_ms)),
            _ => None,
        })
        .collect()
}

fn pick(runner: &mut NativeRunner, key: &str, value: &str) {
    runner.rebuild_menu();
    assert!(runner.menu.set_enum_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
    runner.rebuild_menu();
}

#[test]
pub(crate) fn a_one_shot_note_holds_the_gate_its_instrument_menu_row_shows() {
    let mut runner = keys_runner();
    assert_eq!(runner.instruments[0].kind, InstrumentType::Synth);
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("instruments.0.gateMs"));
    runner.menu.state.editing = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 2, "id": "main" }),
    );
    runner.menu.state.editing = false;
    assert_eq!(runner.instruments[0].gate.ms, 200);

    let pressed = grid(&mut runner, "grid_press", 0, 3);
    assert!(matches!(pressed[..], [(_, Some(200))]), "{pressed:?}");
}

/// Gate at Off, the bottom of its row as on the MIDI Drum, gives an internal One-Shot note no
/// length: its voice ends on its own. A MIDI Inst. note would hang, so its row starts at 10 ms
/// and a saved Off plays as 10 ms there.
#[test]
fn gate_off_lets_an_internal_note_end_on_its_own_and_plays_10_ms_on_a_midi_inst() {
    let mut runner = keys_runner();
    runner.rebuild_menu();
    assert!(runner
        .menu
        .set_number_value_for_key("instruments.0.gateMs", 0));
    runner
        .apply_or_schedule_menu_key("instruments.0.gateMs")
        .unwrap();
    assert_eq!(runner.instruments[0].gate.ms, 0);
    let pressed = grid(&mut runner, "grid_press", 0, 3);
    grid(&mut runner, "grid_release", 0, 3);
    assert!(matches!(pressed[..], [(_, None)]), "{pressed:?}");

    runner.test_set_midi_enabled(true);
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].midi_enabled = true;
    runner.rebuild_menu();
    let Some(crate::native_menu::NativeMenuValue::Number { value, min, .. }) = runner
        .menu
        .item_for_key("instruments.0.gateMs")
        .map(|item| item.value)
    else {
        panic!("a MIDI Inst. shows its Gate");
    };
    assert_eq!((value, min), (10, 10));
    let messages = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 3 }));
    let lengths = routed_events(&messages, true)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { duration_ms, .. } => Some(duration_ms),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(lengths, [Some(10)]);
}

#[test]
fn a_note_gate_follows_the_tempo_each_note_starts_at() {
    let mut runner = keys_runner();
    pick(&mut runner, "instruments.0.gateMode", "note");
    assert!(runner.menu.item_for_key("instruments.0.gateMs").is_none());
    pick(&mut runner, "instruments.0.gateNote", "1/8");

    let at_120 = grid(&mut runner, "grid_press", 0, 3);
    grid(&mut runner, "grid_release", 0, 3);
    runner.transport.bpm = 60.0;
    let at_60 = grid(&mut runner, "grid_press", 0, 3);
    assert!(matches!(at_120[..], [(_, Some(250))]), "{at_120:?}");
    assert!(matches!(at_60[..], [(_, Some(500))]), "{at_60:?}");

    pick(&mut runner, "instruments.0.gateMode", "ms");
    assert!(runner.menu.item_for_key("instruments.0.gateNote").is_none());
    assert!(runner.menu.item_for_key("instruments.0.gateMs").is_some());
}

/// A MIDI Drum hit routed at a Duration of 100 ms that lands, after its Delay, once the Duration
/// is 300 ms plays 300 ms, as the slot is when the press lands.
#[test]
fn a_midi_drum_hit_takes_the_duration_its_slot_has_when_it_lands() {
    use crate::native_runner::held_keys::{KeyEvent, KeyPress, Sound};
    let mut runner = keys_runner();
    runner.instruments[0].kind = InstrumentType::MidiDrum;
    runner.instruments[0].midi_drum.settings.gate.ms = 300;
    let mut keys = vec![KeyEvent::Press(KeyPress {
        slot: 0,
        pitch: 38,
        sound: Sound::Midi {
            channel: 9,
            note: 38,
            velocity: 100,
        },
        length_ms: Some(100),
        holds: false,
        cuts: false,
        lane_source: None,
        origin: Some(0),
        keyboard: None,
        arp_gap: None,
        layer: None,
        live: false,
    })];
    crate::native_runner::note_gate::land_presses(&mut keys, &runner.instruments, 120.0);
    assert!(
        matches!(&keys[..], [KeyEvent::Press(press)] if press.length_ms == Some(300)),
        "{keys:?}"
    );
}

/// Under an external clock measured at 60 BPM, with the set BPM 120, a Gate of 1/8 holds the
/// 500 ms of an eighth at the clock's tempo.
#[test]
fn a_note_gate_follows_the_measured_external_clock() {
    let mut runner = keys_runner();
    pick(&mut runner, "instruments.0.gateMode", "note");
    pick(&mut runner, "instruments.0.gateNote", "1/8");
    runner.transport.sync_source = SyncSource::External;
    let mut at = std::time::Instant::now();
    runner.observe_external_clock_tempo_at(at);
    for _ in 0..96 {
        at += std::time::Duration::from_secs_f64(60.0 / 60.0 / 24.0);
        runner.observe_external_clock_tempo_at(at);
    }
    assert_eq!(runner.transport.bpm, 120.0);
    let pressed = grid(&mut runner, "grid_press", 0, 3);
    assert!(matches!(pressed[..], [(_, Some(500))]), "{pressed:?}");
}

/// Drum and Sampler play their samples out and Hold notes last until their release, so only a
/// One-Shot pitched instrument shows the Gate rows.
#[test]
fn only_a_one_shot_synth_fm_plucked_or_midi_inst_shows_the_gate_rows() {
    let mut runner = keys_runner();
    for (kind, shown) in [
        (InstrumentType::Synth, true),
        (InstrumentType::Fm, true),
        (InstrumentType::Pluck, true),
        (InstrumentType::Midi, true),
        (InstrumentType::Drum, false),
        (InstrumentType::Sampler, false),
        (InstrumentType::MidiDrum, false),
    ] {
        runner.instruments[0].kind = kind;
        runner.rebuild_menu();
        assert_eq!(
            runner.menu.item_for_key("instruments.0.gateMode").is_some(),
            shown,
            "{kind:?}"
        );
    }
    runner.instruments[0].kind = InstrumentType::Synth;
    pick(&mut runner, "instruments.0.noteBehavior", "hold");
    assert!(runner.menu.item_for_key("instruments.0.gateMode").is_none());
    let pressed = grid(&mut runner, "grid_press", 0, 3);
    assert!(matches!(pressed[..], [(_, None)]), "{pressed:?}");
}

/// Turning Gate Mode or Note Mode on the device swaps the Gate rows in place.
#[test]
fn a_gate_mode_or_note_mode_turn_swaps_the_gate_rows_in_place() {
    let mut runner = keys_runner();
    let turn = |runner: &mut NativeRunner, key: &str| {
        assert!(runner.menu.focus_item_key(key), "{key}");
        runner.menu.state.editing = true;
        device_input(
            runner,
            json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        );
        runner.menu.state.editing = false;
    };
    turn(&mut runner, "instruments.0.gateMode");
    assert!(runner.instruments[0].gate.by_note);
    assert!(runner.menu.item_for_key("instruments.0.gateNote").is_some());
    assert!(runner.menu.item_for_key("instruments.0.gateMs").is_none());
    turn(&mut runner, "instruments.0.noteBehavior");
    assert_eq!(runner.instruments[0].note_behavior, NoteBehavior::Hold);
    assert!(runner.menu.item_for_key("instruments.0.gateMode").is_none());
    assert!(runner.menu.item_for_key("instruments.0.noteOff").is_none());
}

#[test]
fn the_gate_saves_with_the_patch() {
    let mut runner = keys_runner();
    pick(&mut runner, "instruments.0.gateMode", "note");
    pick(&mut runner, "instruments.0.gateNote", "1/4");
    let payload = runner.config_payload();
    let instrument = &payload["runtimeConfig"]["instruments"][0];
    assert_eq!(instrument["gateMode"], "note");
    assert_eq!(instrument["gateNote"], "1/4");
    assert_eq!(instrument["gateMs"], 150);
    let mut restored = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    restored.apply_config_payload(payload).unwrap();
    assert_eq!(restored.instruments[0].gate, runner.instruments[0].gate);
}

/// A press waiting for its tile's Delay on a Hold Synth or MIDI Inst. that turns One-Shot lands as
/// a One-Shot note, held for the slot's Gate. The tile struck, let go before its On landed, which
/// drops it, and struck again plays the second press alone, and leaves no note sounding.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_one_shot_plays_its_gate() {
    for (kind, midi) in [(InstrumentType::Synth, false), (InstrumentType::Midi, true)] {
        let mut runner = keys_runner();
        runner.test_set_midi_enabled(true);
        runner.instruments[0].kind = kind;
        runner.instruments[0].midi_enabled = true;
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.instruments[0].gate.ms = 300;
        runner.layers[0].link.paint_tile(0, 3, 1);
        for (kind, delay) in [
            (platform_core::TileTriggerKind::Activate, "1/2"),
            (platform_core::TileTriggerKind::Deactivate, "1/2"),
            (platform_core::TileTriggerKind::Activate, "3/4"),
        ] {
            runner.layers[0].link.set_stamp(1, delay, 0);
            layer_event(&mut runner, 0, (0, 3), kind);
        }
        runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
        let mut landed = Vec::new();
        for _ in 0..2 {
            let pulses = runner.step_pulses_for_layer(0);
            let messages = pulse_by_pulse(&mut runner, pulses);
            landed.extend(routed_events(&messages, midi));
        }
        landed.extend(routed_events(
            &layer_event(
                &mut runner,
                0,
                (0, 3),
                platform_core::TileTriggerKind::Deactivate,
            ),
            midi,
        ));
        let lengths = landed
            .iter()
            .filter_map(|event| match event {
                MusicalEvent::NoteOn { duration_ms, .. } => Some(*duration_ms),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(lengths, [Some(300)], "{kind:?}: {landed:?}");
    }
}

/// A press waiting for its tile's Delay on a One-Shot Synth that turns Hold lands as a held note,
/// with no Gate, until its tile's release.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_hold_holds_until_its_release() {
    let mut runner = keys_runner();
    runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    runner.instruments[0].gate.ms = 300;
    runner.layers[0].link.set_stamp(1, "1/2", 0);
    runner.layers[0].link.paint_tile(0, 3, 1);
    layer_event(
        &mut runner,
        0,
        (0, 3),
        platform_core::TileTriggerKind::Activate,
    );
    runner.layers[0].link.paint_tile(0, 3, 0);
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    let pulses = runner.step_pulses_for_layer(0);
    let messages = internal_pulses(&mut runner, pulses);
    let landed = routed_events(&messages, false);
    assert!(
        matches!(
            landed[..],
            [MusicalEvent::NoteOn {
                duration_ms: None,
                ..
            }]
        ),
        "{landed:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 1, "it holds");
    let released = layer_event(
        &mut runner,
        0,
        (0, 3),
        platform_core::TileTriggerKind::Deactivate,
    );
    assert!(
        matches!(
            routed_events(&released, false)[..],
            [MusicalEvent::NoteOff { .. }]
        ),
        "{released:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A Notes In key on a One-Shot Synth or MIDI Inst. plays the Gate like any One-Shot note; its
/// key-up cuts the note only with Note Off at cut, and lets the key up either way.
#[test]
fn a_notes_in_key_on_a_one_shot_pitched_slot_plays_its_gate() {
    use super::midi_note_in::{
        audio, keyboard_runner, midi, note_off, note_on, send_note, MIDI_OUT_CHANNEL, MIDI_SLOT,
    };
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    let midi_slot = &mut runner.instruments[MIDI_SLOT];
    midi_slot.note_behavior = NoteBehavior::Oneshot;
    midi_slot.gate.ms = 300;

    let synth = send_note(&mut runner, [0x90, 60, 100]);
    assert_eq!(audio(&synth), vec![note_on(0, 60, 100, Some(150))]);
    assert!(audio(&send_note(&mut runner, [0x80, 60, 0])).is_empty());
    assert!(runner.keyboard_notes.is_empty(), "the key is up");

    let forwarded = send_note(&mut runner, [0x92, 62, 90]);
    assert_eq!(
        midi(&forwarded),
        vec![note_on(MIDI_OUT_CHANNEL, 62, 90, Some(300))]
    );
    assert!(midi(&send_note(&mut runner, [0x82, 62, 0])).is_empty());

    runner.instruments[MIDI_SLOT].note_off_cuts = true;
    send_note(&mut runner, [0x92, 62, 90]);
    assert_eq!(
        midi(&send_note(&mut runner, [0x82, 62, 0])),
        vec![note_off(MIDI_OUT_CHANNEL, 62)],
        "with Note Off at cut the key-up ends the note early"
    );
    assert!(runner.keyboard_notes.is_empty());
}

/// A bound edit the apply quietly puts back, without a toast saying why, shows the value that
/// stayed instead of passing as refused; only a refusal that toasted keeps the control silent.
/// Gate's gap does that: 5 ms from 10 lands on Off, standing in for a `before` of Off.
#[test]
fn a_bound_edit_put_back_without_a_toast_shows_the_value_that_stayed() {
    use crate::native_runner::aux_turn_input::BoundEdit;
    let mut runner = keys_runner();
    runner.instruments[0].gate.ms = 10;
    runner.rebuild_menu();
    let key = "instruments.0.gateMs";
    assert!(runner.menu.set_number_value_for_key(key, 5));
    let edit = runner.apply_bound_menu_edit(key, Some("0".into())).unwrap();
    assert_eq!(runner.menu.number_for_key(key), Some(0));
    assert!(matches!(&edit, BoundEdit::Shown(value) if value == "Off"));
}
