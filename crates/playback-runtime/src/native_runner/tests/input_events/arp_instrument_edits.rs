//! A binding that changes an instrument's type or MIDI route does what the menu edit does: it
//! releases the instrument's keys, emptying the Arp pools that play it, and a type change ends an
//! assign mode on the slot, renames an auto-named slot and shows the slot's new rows.

use super::super::binding_fixtures::number_binding;
use super::link_arp::{arp_runner, bind, note_off, note_on};
use super::*;
use crate::native_runner::derive_instrument_name;

/// What each MIDI note-on of `events` sends as (channel, note).
fn midi_ons(events: &RoutedMusicalEvents) -> Vec<(u8, u8)> {
    events
        .midi
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { channel, note, .. } => Some((*channel, *note)),
            _ => None,
        })
        .collect()
}

/// Layer 1's Arp, Up, on a MIDI Inst. on channel 1, its clock held still.
fn midi_inst_arp() -> NativeRunner {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner
        .display
        .transients
        .set_test_now(std::time::Instant::now());
    let midi = &mut runner.instruments[0];
    midi.kind = InstrumentType::Midi;
    midi.midi_enabled = true;
    midi.midi_channel = 1;
    runner
}

/// What the runner's own keys play for `events` from tile 0, 0, as a step routes them.
fn play_held(runner: &mut NativeRunner, events: Vec<MusicalEvent>) -> RoutedMusicalEvents {
    let mut routed = route_held(runner, events);
    runner.sound_keys(&mut routed);
    routed
}

/// What a step routes for `events` from tile 0, 0, still to sound.
fn route_held(runner: &mut NativeRunner, events: Vec<MusicalEvent>) -> RoutedMusicalEvents {
    let intents = events
        .iter()
        .map(|event| {
            Some(platform_core::TileTriggerIntent {
                x: 0,
                y: 0,
                degree: 0,
                intensity: platform_core::DEFAULT_TILE_INTENSITY,
                kind: if matches!(event, MusicalEvent::NoteOff { .. }) {
                    platform_core::TileTriggerKind::Deactivate
                } else {
                    platform_core::TileTriggerKind::Activate
                },
            })
        })
        .collect::<Vec<_>>();
    runner
        .route_outside_step(
            0,
            super::super::super::algorithm::LinkRoutingInput {
                events,
                event_intents: &intents,
                transpose_offset: 0,
            },
        )
        .unwrap()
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

/// A binding that moves a MIDI Inst.'s channel, or switches its type, releases its keys at once,
/// as the menu edit does: the landed key ends, the run with it, and its key-up after ends nothing
/// more.
#[test]
fn a_binding_on_an_instruments_channel_or_type_releases_its_keys_like_the_menu() {
    for (field, value) in [("midi.channel", json!(2)), ("type", json!("drum"))] {
        let mut runner = midi_inst_arp();

        let landed = play_held(&mut runner, vec![note_on(60)]);
        bind(&mut runner, &format!("instruments.0.{field}"), value);
        let released = runner.messages_without_snapshot().unwrap();
        let up = play_held(&mut runner, vec![note_off(60)]);
        let after_up = runner.messages_without_snapshot().unwrap();

        assert_eq!(midi_ons(&landed), [(0, 60)], "{field}");
        let nothing = RoutedMusicalEvents::default();
        assert_eq!(midi_offs(&nothing, &released), [(0, 60)], "{field}");
        assert!(arp_pool_keys(&runner, 0).is_empty(), "{field}");
        assert!(midi_offs(&up, &after_up).is_empty(), "{field}");
    }
}

/// The same binding moved by a step's X lane waits for the layer's next event, so the step's own
/// keys, which join after its modulation, go too: nothing ends at the step, the struck key ends
/// once at the next event and the pool is empty.
#[test]
fn a_binding_from_a_steps_modulation_ends_the_key_at_the_layers_next_event() {
    let mut runner = midi_inst_arp();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(number_binding(
        "instruments.0.midi.channel",
        "Channel",
        1,
        16,
        1,
    ));
    let landed = play_held(&mut runner, vec![note_on(60)]);
    let at_column = |x| platform_core::TileTriggerIntent {
        x,
        y: 0,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };

    let mut step_notes = route_held(&mut runner, vec![note_on(62)]);
    runner.apply_step_modulation(vec![(0, vec![at_column(GRID_WIDTH - 1)])]);
    runner.sound_keys(&mut step_notes);
    let released = runner.messages_without_snapshot().unwrap();
    let next_event = play_held(&mut runner, Vec::new());

    assert_eq!(midi_ons(&landed), [(0, 60)]);
    assert!(
        midi_ons(&step_notes).is_empty(),
        "62 waits for the next turn"
    );
    assert_eq!(runner.instruments[0].midi_channel, 16);
    assert!(midi_offs(&step_notes, &released).is_empty(), "{released:?}");
    assert_eq!(midi_offs(&next_event, &[]), [(0, 60)]);
    assert!(arp_pool_keys(&runner, 0).is_empty());
}

/// A binding that switches an instrument's type takes the menu edit's path: a Sample, Drum or MIDI
/// Drum assign mode on it ends and an auto-named slot takes its new type's name.
#[test]
fn a_type_binding_ends_its_assign_mode_and_renames_the_slot_like_the_menu() {
    for (from, to) in [
        (InstrumentType::MidiDrum, "sampler"),
        (InstrumentType::Drum, "synth"),
        (InstrumentType::Sampler, "synth"),
    ] {
        let mut runner = arp_runner(ArpMode::Up, 0);
        let instrument = &mut runner.instruments[0];
        instrument.kind = from;
        instrument.midi_drum.settings.enabled = true;
        instrument.auto_name = true;
        instrument.name = derive_instrument_name(0, from);
        if from == InstrumentType::Drum {
            runner.enter_drum_assign(0, 0);
        } else if from == InstrumentType::Sampler {
            runner.grid_assign = Some(GridAssign::Sample { slot: 0 });
        } else {
            runner.enter_midi_drum_assign(0);
        }
        assert!(runner.grid_assign.is_some(), "{from:?}");

        bind(&mut runner, "instruments.0.type", json!(to));

        let kind = InstrumentType::from_wire_name(to).unwrap();
        assert_eq!(runner.instruments[0].kind, kind);
        assert!(runner.grid_assign.is_none(), "{from:?}");
        assert_ne!(
            derive_instrument_name(0, from),
            derive_instrument_name(0, kind)
        );
        assert_eq!(runner.instruments[0].name, derive_instrument_name(0, kind));
    }
}

/// A type binding shows the slot's rows for its new type, as the menu edit does.
#[test]
fn a_type_binding_shows_the_slots_rows_for_its_new_type() {
    let mut runner = midi_inst_arp();
    runner.rebuild_menu();
    let sampler_row = "instruments.0.sample.followPitch";
    assert!(runner.menu.value_for_key(sampler_row).is_none());

    bind(&mut runner, "instruments.0.type", json!("sampler"));

    assert!(runner.menu.value_for_key(sampler_row).is_some());
}
