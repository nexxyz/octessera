//! The notes a layer's mapping plays stay paired with Off Trig, Hold Trig and Trigger Prob set
//! as a player sets them.

use super::*;
use crate::interpretation::TileTriggerIntent;
use crate::mapping::{map_intents_to_musical_events, TriggerAction};
use crate::MusicalEvent;

fn mapping(deactivate: TriggerAction, stable: TriggerAction) -> MappingConfig {
    let mut mapping = default_mapping_config();
    mapping.deactivate.action = deactivate;
    mapping.stable.action = stable;
    mapping
}

/// Counts the notes `events` play per tile, a Stable's note-on keeping a held tile at one, and
/// returns the tiles whose note-off came with no note sounding.
fn count_notes(
    sounding: &mut [u8; TILE_COUNT],
    events: &[MusicalEvent],
    intents: &[TileTriggerIntent],
) -> Vec<usize> {
    let mut unmatched = Vec::new();
    for (event, intent) in events.iter().zip(intents) {
        let index = intent.y * GRID_WIDTH + intent.x;
        match event {
            MusicalEvent::NoteOn { .. } if intent.kind == TileTriggerKind::Stable => {
                sounding[index] = sounding[index].max(1)
            }
            MusicalEvent::NoteOn { .. } => sounding[index] += 1,
            MusicalEvent::NoteOff { .. } if sounding[index] == 0 => unmatched.push(index),
            MusicalEvent::NoteOff { .. } => sounding[index] -= 1,
            MusicalEvent::Cc { .. } => {}
        }
    }
    unmatched
}

/// Steps of one run with random taps and actions, the trigger roll dropping every `drop_every`th
/// Activate (none at 0): a Deactivate the roll passed that the mapping plays as a note and that
/// did not play (a note-on always, a note-off while its tile's note sounds), or a note-off with
/// no note sounding.
fn mapped_mismatches(
    behavior: NativeBehavior,
    seed: u64,
    mapping: &MappingConfig,
    drop_every: usize,
) -> Vec<String> {
    let mut engine = engine_mapped(behavior, seed, mapping.clone());
    let mut roll = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut sounding = [0u8; TILE_COUNT];
    let mut activates = 0;
    let mut mismatches = Vec::new();
    for step in 0..STEPS {
        roll ^= roll << 13;
        roll ^= roll >> 7;
        roll ^= roll << 17;
        if roll.is_multiple_of(3) {
            for input in input(behavior, &engine, roll) {
                let live = engine.on_input_result(input).unwrap().live_tiles;
                let played = map_intents_to_musical_events(&live, mapping);
                count_notes(&mut sounding, &played.events, &played.event_intents);
            }
        }
        let mut passed = Vec::new();
        let result = engine
            .tick_filtered(|intent| {
                if intent.kind == TileTriggerKind::Activate && drop_every > 0 {
                    activates += 1;
                    return activates % drop_every != 0;
                }
                if intent.kind == TileTriggerKind::Deactivate {
                    passed.push(intent.y * GRID_WIDTH + intent.x);
                }
                true
            })
            .unwrap();
        let intents: Vec<_> = result.event_intents.iter().flatten().cloned().collect();
        for tile in passed {
            let plays = match mapping.deactivate.action {
                TriggerAction::NoteOn => true,
                TriggerAction::NoteOff => sounding[tile] > 0,
                TriggerAction::None => false,
            };
            let played = intents.iter().any(|intent| {
                intent.kind == TileTriggerKind::Deactivate
                    && intent.y * GRID_WIDTH + intent.x == tile
            });
            if plays && !played {
                mismatches.push(format!(
                    "step {step} tile {tile}: its Deactivate did not play"
                ));
            }
        }
        for tile in count_notes(&mut sounding, &result.events, &intents) {
            mismatches.push(format!("step {step} tile {tile}: note-off without a note"));
        }
        let live = map_intents_to_musical_events(&result.live_tiles, mapping);
        count_notes(&mut sounding, &live.events, &live.event_intents);
    }
    mismatches
}

fn assert_paired(mapping: &MappingConfig, drop_every: usize) {
    for id in list_native_behavior_ids() {
        let behavior = get_native_behavior(id).unwrap();
        for seed in 0..SEEDS {
            let mismatches = mapped_mismatches(behavior, seed, mapping, drop_every);
            assert!(mismatches.is_empty(), "{id} seed {seed}: {mismatches:?}");
        }
    }
}

#[test]
fn off_trig_note_on_plays_every_death_note() {
    assert_paired(&mapping(TriggerAction::NoteOn, TriggerAction::None), 0);
}

/// A death note rolls apart from its birth, so it plays when the roll dropped the birth; a
/// note-off plays only for a birth that played.
#[test]
fn trigger_prob_below_100_rolls_each_death_note_apart_from_its_birth() {
    assert_paired(&mapping(TriggerAction::NoteOn, TriggerAction::None), 2);
    assert_paired(&mapping(TriggerAction::NoteOff, TriggerAction::None), 2);
}

/// Hold Trig strikes a held tile every step, which is still one note for its Off to end.
#[test]
fn hold_trig_notes_end_with_one_note_off() {
    assert_paired(&mapping(TriggerAction::NoteOff, TriggerAction::NoteOn), 0);
    assert_paired(&mapping(TriggerAction::NoteOff, TriggerAction::NoteOn), 2);
}
