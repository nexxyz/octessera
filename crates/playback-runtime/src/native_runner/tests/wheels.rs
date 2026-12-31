//! The keyboards' wheels on the lanes and mapping slots of their layer's Link.

use super::midi_note_in::{
    audio, keyboard_runner, send_note, MIDI_OUT_CHANNEL, MIDI_SLOT, NOTES_IN,
};
use super::*;
use crate::native_runner::lane_sources::LaneKind;
use crate::native_runner::modulation::source::ModulationSourceId;
use crate::MidiControlChange;
use realtime_engine::synth::{
    bend_position, BEND_LSB, BEND_MSB, FILTER_CUTOFF_CC, FILTER_RESONANCE_CC, FORGET_FILTER_CC,
};

const PITCH_WHEEL: u8 = 0xE0;
const PRESSURE: u8 = 0xD0;

pub(super) fn send(runner: &mut NativeRunner, bytes: &[u8]) -> Vec<RunnerMessage> {
    let change = MidiControlChange::parse(bytes).expect("a wheel or CC");
    runner.send(change.into()).unwrap()
}

/// The last value of each wanted controller on the engine slot `slot`.
pub(super) fn on_slot(messages: &[RunnerMessage], slot: u8, wanted: u8) -> Option<u8> {
    last_cc(audio(messages), slot, wanted)
}

/// The same on MIDI out channel `channel`.
pub(super) fn on_wire(messages: &[RunnerMessage], channel: u8, wanted: u8) -> Option<u8> {
    let events = messages.iter().filter_map(|message| match message {
        RunnerMessage::MidiEvents { events } => Some(events.clone()),
        _ => None,
    });
    last_cc(events.flatten().collect(), channel, wanted)
}

fn last_cc(events: Vec<MusicalEvent>, on: u8, wanted: u8) -> Option<u8> {
    events.into_iter().rev().find_map(|event| match event {
        MusicalEvent::Cc {
            channel,
            controller,
            value,
        } if (channel, controller) == (on, wanted) => Some(value),
        _ => None,
    })
}

fn bend_on(messages: &[RunnerMessage], slot: u8) -> Option<u16> {
    let msb = on_slot(messages, slot, BEND_MSB)?;
    Some(u16::from(msb) << 7 | u16::from(on_slot(messages, slot, BEND_LSB)?))
}

fn velocity_of(messages: &[RunnerMessage]) -> u8 {
    let on = audio(messages).into_iter().find_map(|event| match event {
        MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
        _ => None,
    });
    on.expect("a note")
}

pub(super) fn switch(runner: &mut NativeRunner, key: &str, on: bool) -> Vec<RunnerMessage> {
    runner.catch_up_menu();
    assert!(runner.menu.set_bool_value_for_key(key, on), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
    runner.messages_without_snapshot().unwrap()
}

/// Layer 1's keyboard with every lane of its mod wheel and pressure on from 0 to 127, but Bend, and
/// a mapping slot of each on an instrument's Volume.
pub(super) fn wheels_runner() -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].bend_range = 12;
    let layer = &mut runner.layers[0];
    for wheel in [ModulationAxis::ModWheel, ModulationAxis::Pressure] {
        for kind in [LaneKind::FilterCutoff, LaneKind::FilterResonance] {
            let lane = layer.link.lane_mut(wheel, kind);
            (lane.enabled, lane.from, lane.to) = (true, 0, 127);
        }
    }
    layer.param_mods.slots_mut(ModulationAxis::ModWheel)[0] = Some(volume_binding());
    runner.rebuild_menu();
    runner
}

#[test]
fn a_wheel_moves_the_filter_of_sounding_notes_at_once_and_averages_with_the_other_lanes() {
    let mut runner = wheels_runner();
    let first = send_note(&mut runner, [0x90, 60, 100]);
    assert_eq!(on_slot(&first, 0, FILTER_CUTOFF_CC), None, "no wheel moved");
    let moved = send(&mut runner, &[0xB0, 1, 100]);
    assert_eq!(on_slot(&moved, 0, FILTER_CUTOFF_CC), Some(100));
    assert_eq!(on_slot(&moved, 0, FILTER_RESONANCE_CC), Some(100));
    let both = send(&mut runner, &[PRESSURE, 40]);
    assert_eq!(on_slot(&both, 0, FILTER_CUTOFF_CC), Some(70));
    let next = send_note(&mut runner, [0x90, 62, 100]);
    assert_eq!(on_slot(&next, 0, FILTER_CUTOFF_CC), Some(70));

    *runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff) = NativeValueLane {
        enabled: true,
        from: 10,
        to: 10,
        ..*runner.layers[0]
            .link
            .lane(ModulationAxis::X, LaneKind::FilterCutoff)
    };
    let averaged = send(&mut runner, &[PRESSURE, 40]);
    assert_eq!(
        on_slot(&averaged, 0, FILTER_CUTOFF_CC),
        Some(50),
        "with the lane of the tile played last"
    );
}

#[test]
fn a_wheels_velocity_counts_from_the_next_note_on() {
    let mut runner = keyboard_runner("keys");
    let lane = runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Pressure, LaneKind::Velocity);
    (lane.enabled, lane.from, lane.to) = (true, 0, 127);
    runner.rebuild_menu();
    let played = velocity_of(&send_note(&mut runner, [0x90, 60, 96]));
    send(&mut runner, &[PRESSURE, 33]);
    let pressed = velocity_of(&send_note(&mut runner, [0x90, 62, 96]));
    assert_eq!((played, pressed), (96, 33));
    send(&mut runner, &[0xB0, 121, 0]);
    let rested = velocity_of(&send_note(&mut runner, [0x90, 64, 96]));
    assert_eq!(rested, 96, "a wheel at rest leaves the lane out");
}

/// Every instrument the layer's events play follows its wheel, not only the one its keys play, and
/// two layers on one instrument add their bends.
#[test]
fn a_pitch_wheel_bends_every_instrument_of_its_layer_and_two_layers_add() {
    let mut runner = keyboard_runner("keys");
    for slot in [0, 1] {
        runner.instruments[slot].kind = InstrumentType::Synth;
        runner.instruments[slot].bend_range = 12;
    }
    runner.layers[0].link.deactivate.slot = 1;
    runner.layers[0].link.deactivate.action = TriggerAction::NoteOn;
    let first = send(&mut runner, &[PITCH_WHEEL, 0, 0x50]);
    assert_eq!(bend_on(&first, 0), Some(bend_position(3.0)));
    assert_eq!(bend_on(&first, 1), Some(bend_position(3.0)));
    let second = send(&mut runner, &[PITCH_WHEEL | 1, 0, 0x50]);
    assert_eq!(bend_on(&second, 0), None);
    assert_eq!(bend_on(&second, 1), Some(bend_position(6.0)));
    let rested = send(&mut runner, &[0xB0, 121, 0]);
    assert_eq!(bend_on(&rested, 0), Some(8192));
    assert_eq!(bend_on(&rested, 1), Some(bend_position(3.0)));
}

#[test]
fn an_x_bend_lane_switched_off_gives_its_bend_back_while_the_pitch_wheel_bends_on() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].bend_range = 12;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::Bend)
        .enabled = true;
    runner.rebuild_menu();
    send(&mut runner, &[PITCH_WHEEL, 0, 0x50]);
    let press = send_note(&mut runner, [0x90, super::midi_note_in::LOWEST_KEY, 100]);
    let both = bend_on(&press, 0).expect("the lane bends");
    assert_eq!(
        both,
        bend_position(-3.0),
        "half the range down, a quarter up"
    );
    let off = switch(&mut runner, "layers.0.link.x.bend.enabled", false);
    assert_eq!(bend_on(&off, 0), Some(bend_position(3.0)));
    let off = switch(&mut runner, "layers.0.link.pitchWheel.bend.enabled", false);
    assert_eq!(bend_on(&off, 0), Some(8192));
    let on = switch(&mut runner, "layers.0.link.pitchWheel.bend.enabled", true);
    assert_eq!(bend_on(&on, 0), Some(bend_position(3.0)));
}

/// MIDI gear hears the pitch bend, CC 74 and CC 71 Link sends for a wheel, never the wheel itself; a
/// MIDI Drum gets the two CCs and no bend.
#[test]
fn midi_gear_gets_what_link_sends_for_a_wheel_and_a_midi_drum_no_bend() {
    for (kind, bends) in [
        (InstrumentType::Midi, true),
        (InstrumentType::MidiDrum, false),
    ] {
        let mut runner = wheels_runner();
        runner.instruments[MIDI_SLOT].kind = kind;
        let drum = &mut runner.instruments[MIDI_SLOT].midi_drum;
        (drum.settings.enabled, drum.settings.channel) = (true, MIDI_OUT_CHANNEL + 1);
        runner.layers[0].link.activate.slot = MIDI_SLOT;
        runner.layers[0].link.stable.action = TriggerAction::None;
        let moved = send(&mut runner, &[0xB0, 1, 100]);
        for (controller, value) in [(FILTER_CUTOFF_CC, 100), (FILTER_RESONANCE_CC, 100)] {
            assert_eq!(
                on_wire(&moved, MIDI_OUT_CHANNEL, controller),
                Some(value),
                "{kind:?} CC {controller}"
            );
        }
        assert_eq!(on_wire(&moved, MIDI_OUT_CHANNEL, 1), None);
        let bent = send(&mut runner, &[PITCH_WHEEL, 0, 0]);
        let expected = bends.then_some(0);
        assert_eq!(on_wire(&bent, MIDI_OUT_CHANNEL, BEND_MSB), expected);
    }
}

/// Reset All Controllers, Notes In off, Panic and a patch load let the wheels rest: the filter and
/// the bend go back, and a mapping slot lets go of its target, which keeps the value it set, as a
/// CC In slot does. A lane a wheel moves marks nothing changed.
#[test]
fn the_wheels_rest_when_their_keyboard_goes() {
    type Rest = fn(&mut NativeRunner) -> Vec<RunnerMessage>;
    let rests: [(&str, Rest); 4] = [
        ("CC 121", |runner| send(runner, &[0xB0, 121, 0])),
        ("Notes In", |runner| switch(runner, NOTES_IN, false)),
        ("Panic", |runner| {
            let panic = crate::native_menu::PlatformAction::MidiPanic;
            runner.execute_platform_action(panic).unwrap();
            runner.messages_without_snapshot().unwrap()
        }),
        ("load", |runner| {
            let patch = runner.config_payload();
            runner.apply_config_payload(patch).unwrap();
            runner.messages_without_snapshot().unwrap()
        }),
    ];
    let source = ModulationSourceId::layer_axis(0, ModulationAxis::ModWheel, 0).unwrap();
    for (name, rest) in rests {
        let mut runner = wheels_runner();
        let (volume, marks) = (runner.instruments[0].volume, runner.fast_autosave_marks);
        send(&mut runner, &[PITCH_WHEEL, 0, 0]);
        send(&mut runner, &[PRESSURE, 3]);
        assert_eq!(runner.fast_autosave_marks, marks, "a wheel edits nothing");
        send(&mut runner, &[0xB0, 1, 3]);
        assert_ne!(runner.instruments[0].volume, volume, "the slot moves it");
        assert!(runner.modulation_process.held_normalized(source).is_some());
        let rested = rest(&mut runner);
        assert_eq!(bend_on(&rested, 0), Some(8192), "{name}");
        assert_eq!(
            on_slot(&rested, 0, FORGET_FILTER_CC),
            Some(FILTER_RESONANCE_CC),
            "{name}: {rested:?}"
        );
        let held = runner.modulation_process.held_normalized(source);
        assert_eq!(held, None, "{name}");
    }
}

/// A Retrig copy still to come lands with the filter value the wheel has by then.
#[test]
fn a_waiting_retrig_hit_lands_with_the_wheels_new_filter() {
    let mut runner = wheels_runner();
    runner.layers[0].link.stamp_every_tile("0", 3);
    super::midi_note_in::press_play(&mut runner);
    send(&mut runner, &[0xB0, 1, 10]);
    send_note(&mut runner, [0x90, 60, 100]);
    let mut waiting = 0;
    let mut landed = None;
    for _ in 0..48 {
        if runner.delayed_link_events[0]
            .iter()
            .any(|entry| !entry.events.is_empty())
        {
            waiting += 1;
            send(&mut runner, &[0xB0, 1, 90]);
        }
        let messages = internal_pulses(&mut runner, 1);
        landed = landed.or(on_slot(&messages, 0, FILTER_CUTOFF_CC));
    }
    assert!(waiting > 0, "a hit waits");
    assert_eq!(landed, Some(90));
}

/// Another MIDI Out, or MIDI To the computer, leaves the old gear unbent; the wheel is still up, so
/// once the new port is connected its gear bends. The engine's own bend never moves.
#[test]
fn moving_midi_out_centers_the_old_gear_and_bends_the_new_one() {
    let bend = |events: &[RunnerMessage]| on_wire(events, MIDI_OUT_CHANNEL, BEND_MSB);
    let copied = |events: &[RunnerMessage]| on_wire(events, 0, BEND_MSB);
    let mut runner = wheels_runner();
    runner.midi.send_instruments = MidiSendInstruments::All;
    runner.layers[0].link.stable.action = TriggerAction::NoteOn;
    runner.layers[0].link.stable.slot = MIDI_SLOT;
    let up = send(&mut runner, &[PITCH_WHEEL, 127, 127]);
    assert_eq!(bend(&up), Some(127), "{up:?}");

    let pick = crate::native_menu::PlatformAction::MidiOutput(Some("out-2".into()));
    runner.execute_platform_action(pick).unwrap();
    let left = runner.messages_without_snapshot().unwrap();
    assert_eq!(bend(&left), Some(64), "{left:?}");
    assert_eq!(copied(&left), Some(64), "Send MIDI");
    assert_eq!(on_slot(&left, 0, BEND_MSB), None);
    let is_pick =
        |message: &RunnerMessage| matches!(message, RunnerMessage::PlatformEffects { .. });
    let is_bend = |message: &RunnerMessage| matches!(message, RunnerMessage::MidiEvents { .. });
    assert!(left.iter().position(is_bend) < left.iter().position(is_pick));

    let connected = HostMessage::RuntimeResult {
        result: crate::RuntimeStoreResult::MidiStatus {
            ok: true,
            message: None,
            selected_out_id: Some("out-2".into()),
            selected_in_id: None,
            port: Some(crate::protocol::MidiPortDirection::Out),
            answers_pick: true,
        },
    };
    let arrived = runner.send(connected).unwrap();
    assert_eq!(bend(&arrived), Some(127), "{arrived:?}");
    assert_eq!(copied(&arrived), Some(127));

    runner.end_notes_on_moving_midi_ports();
    let moved = runner.messages_without_snapshot().unwrap();
    assert_eq!(bend(&moved), Some(64), "MIDI To");
}
