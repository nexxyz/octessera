//! Each Arp turn strikes its key anew from its tile, as its slot plays the tile at that round:
//! a pad's Tune, a MIDI Drum's note, Duration and Enabled; a binding that changes an instrument's
//! type or MIDI route ends its runs as the menu edit does.

use super::arp_edits::{bind, route_from_columns, routed_from_columns};
use super::arp_runs::arp_runner;
use super::link_arp::{due, note_off, note_on};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumTile;

/// What each MIDI note-on of `events` sends as (channel, note, length).
fn midi_ons(events: &RoutedMusicalEvents) -> Vec<(u8, u8, Option<u32>)> {
    events
        .midi
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn {
                channel,
                note,
                duration_ms,
                ..
            } => Some((*channel, *note, *duration_ms)),
            _ => None,
        })
        .collect()
}

/// Layer 1's Arp, Up, on a MIDI Drum on channel 10 whose tile 0, 0 is stamped with a snare.
fn midi_drum_arp() -> NativeRunner {
    let mut runner = arp_runner(ArpMode::Up, 0);
    let drum = &mut runner.instruments[0];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.settings.channel = 10;
    drum.midi_drum.settings.duration_ms = 100;
    drum.midi_drum.assignments = vec![NativeMidiDrumTile {
        x: 0,
        y: 0,
        note: 38,
        velocity: 90,
    }];
    runner.menu.rebuild(runner.menu_config());
    runner
}

fn set_number(runner: &mut NativeRunner, key: &str, value: i32) {
    assert!(runner.menu.set_number_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
}

/// Each turn strikes a Sampler pad anew: a held tile restamped with another Tune from the menu
/// plays it from the next round.
#[test]
fn a_held_sampler_tiles_new_tune_plays_from_the_next_round() {
    use super::super::sampler_tiles::{held_on, intent, route as route_tiles, sampler_runner};
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.step_interval_steps = 1;
    runner.menu.rebuild(runner.menu_config());

    let first = route_tiles(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, platform_core::TileTriggerKind::Activate))],
    );
    set_number(&mut runner, "instruments.0.tile.tuneSemis", 7);
    runner.handle_sample_assignment_grid_press(0, 2, 1, 0);
    let restamped = runner.instruments[0]
        .sample_assignments
        .iter()
        .find(|stamp| (stamp.x, stamp.y) == (1, 0))
        .map(|stamp| stamp.tune_semis);
    assert_eq!(restamped, Some(7));
    let mut next = runner.take_due_link_events(0);
    runner.sound_keys(&mut next);

    let [first] = &first[..] else {
        panic!("{first:?}")
    };
    // A hold pad stops its last strike before it strikes again.
    let strikes = next
        .tiles
        .iter()
        .filter(|hit| hit.velocity > 0)
        .collect::<Vec<_>>();
    let [next] = strikes[..] else {
        panic!("{:?}", next.tiles)
    };
    assert_eq!(next.pitch_cents - first.pitch_cents, 600);
}

/// What the runner's own keys play for `events` from tile 0, 0, as a step routes them.
fn play_held(runner: &mut NativeRunner, events: Vec<MusicalEvent>) -> RoutedMusicalEvents {
    let intents = events
        .iter()
        .map(|event| {
            Some(platform_core::TileTriggerIntent {
                x: 0,
                y: 0,
                degree: 0,
                kind: if matches!(event, MusicalEvent::NoteOff { .. }) {
                    platform_core::TileTriggerKind::Deactivate
                } else {
                    platform_core::TileTriggerKind::Activate
                },
            })
        })
        .collect::<Vec<_>>();
    let mut routed = runner
        .route_events_with_link_timing(
            0,
            super::super::super::algorithm::LinkRoutingInput {
                events,
                event_intents: &intents,
                transpose_offset: 0,
            },
        )
        .unwrap();
    runner.sound_keys(&mut routed);
    routed
}

/// The MIDI note-offs `events` and the runner's pending messages send, as (channel, note).
fn midi_offs(events: &RoutedMusicalEvents, messages: &[RunnerMessage]) -> Vec<(u8, u8)> {
    let pending = messages.iter().filter_map(|message| match message {
        RunnerMessage::MidiEvents { events } => Some(events.iter()),
        _ => None,
    });
    events
        .midi
        .iter()
        .chain(pending.flatten())
        .filter_map(|event| match event {
            MusicalEvent::NoteOff { channel, note } => Some((*channel, *note)),
            _ => None,
        })
        .collect()
}

/// A binding that moves a MIDI Inst.'s channel, or switches its type, releases its keys as the
/// menu edit does, also from a step's modulation, which drains the layer at its next event: the
/// landed key ends, the run with it, and its key-up after ends nothing more.
#[test]
fn a_binding_on_an_instruments_channel_or_type_releases_its_keys_like_the_menu() {
    for (field, value) in [("midi.channel", json!(2)), ("type", json!("drum"))] {
        for in_step in [false, true] {
            let what = format!("{field}, in a step: {in_step}");
            let mut runner = arp_runner(ArpMode::Up, 0);
            let midi = &mut runner.instruments[0];
            midi.kind = InstrumentType::Midi;
            midi.midi_enabled = true;
            midi.midi_channel = 1;

            let landed = play_held(&mut runner, vec![note_on(60)]);
            runner.transport.step_modulation = in_step;
            bind(
                &mut runner,
                &format!("instruments.0.{field}"),
                value.clone(),
            );
            runner.transport.step_modulation = false;
            let released = runner.messages_without_snapshot().unwrap();
            let next_event = play_held(&mut runner, Vec::new());
            let up = play_held(&mut runner, vec![note_off(60)]);
            let after_up = runner.messages_without_snapshot().unwrap();

            assert_eq!(midi_ons(&landed).len(), 1, "{what}");
            assert_eq!(midi_offs(&next_event, &released), [(0, 60)], "{what}");
            assert!(runner.link_arp.runs[0].is_empty(), "{what}");
            assert!(midi_offs(&up, &after_up).is_empty(), "{what}");
        }
    }
}

/// A binding that switches an instrument's type takes the menu edit's path: a MIDI Drum assign
/// mode on it ends and an auto-named slot takes its new type's name.
#[test]
fn a_type_binding_ends_its_assign_mode_and_renames_the_slot_like_the_menu() {
    let mut runner = midi_drum_arp();
    runner.instruments[0].auto_name = true;
    runner.enter_midi_drum_assign(0);
    assert!(runner.grid_assign.is_some());

    bind(&mut runner, "instruments.0.type", json!("synth"));

    assert_eq!(runner.instruments[0].kind, InstrumentType::Synth);
    assert!(runner.grid_assign.is_none());
    assert_eq!(
        runner.instruments[0].name,
        crate::native_runner::derive_instrument_name(0, InstrumentType::Synth)
    );
}

/// What the layer's Arp plays at its next step, sounded through the runner's own keys.
fn due_held(runner: &mut NativeRunner) -> RoutedMusicalEvents {
    let mut due = runner.take_due_link_events(0);
    runner.sound_keys(&mut due);
    due
}

/// A MIDI Drum tile cleared, or the slot's MIDI Drum turned off, sits its turns out: they play
/// nothing, not the note they landed with, and nothing is left sounding; turned on again, the
/// tile plays on.
#[test]
fn a_midi_drum_tile_that_plays_nothing_now_sits_its_turns_out() {
    let mut runner = midi_drum_arp();
    let mut routed = routed_from_columns(&mut runner, &[(60, 0)]);
    runner.sound_keys(&mut routed);
    let landed = midi_ons(&routed);
    runner
        .edit_menu_key("instruments.0.midiDrum.enabled", 1)
        .unwrap();
    assert!(!runner.instruments[0].midi_drum.settings.enabled);
    let off = due_held(&mut runner);
    runner
        .edit_menu_key("instruments.0.midiDrum.enabled", 1)
        .unwrap();
    let on_again = midi_ons(&due_held(&mut runner));
    runner.instruments[0].midi_drum.assignments.clear();
    let cleared = due_held(&mut runner);

    assert_eq!(landed, [(9, 38, Some(100))]);
    assert!(midi_ons(&off).is_empty(), "{off:?}");
    assert_eq!(on_again, [(9, 38, Some(100))]);
    assert!(midi_ons(&cleared).is_empty(), "{cleared:?}");
}

/// Each round's MIDI Drum turns play the slot's Duration as it is then, Off included.
#[test]
fn a_held_midi_drum_runs_turns_play_the_current_duration() {
    let mut runner = midi_drum_arp();
    let mut played = midi_ons(&route_from_columns(&mut runner, &[(60, 0)]));
    set_number(&mut runner, "instruments.0.midiDrum.durationMs", 300);
    played.extend(midi_ons(&due(&mut runner)));
    set_number(&mut runner, "instruments.0.midiDrum.durationMs", 0);
    played.extend(midi_ons(&due(&mut runner)));

    let lengths = played.iter().map(|on| on.2).collect::<Vec<_>>();
    assert_eq!(lengths, [Some(100), Some(300), None]);
}

/// With the Arp on, a note-on whose tile plays nothing, such as an unstamped MIDI Drum tile, still
/// sends its tile's X filter.
#[test]
fn a_note_on_that_presses_nothing_still_sends_its_tiles_filter_with_the_arp_on() {
    let mut runner = midi_drum_arp();
    let lane = &mut runner.layers[0].link.x_filter_cutoff;
    lane.enabled = true;
    (lane.from, lane.to) = (40, 40);

    let routed = route_from_columns(&mut runner, &[(60, 3)]);

    assert!(midi_ons(&routed).is_empty());
    assert!(
        routed.midi.iter().any(|event| matches!(
            event,
            MusicalEvent::Cc {
                controller: 74,
                value: 40,
                ..
            }
        )),
        "{routed:?}"
    );
}
