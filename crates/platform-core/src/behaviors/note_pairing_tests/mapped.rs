//! The notes a layer's mapping plays stay paired with Tile Off, Stays On and Trigger Prob set
//! as a player sets them.

use super::*;
use crate::interpretation::TileTriggerIntent;
use crate::mapping::TriggerAction;
use crate::MusicalEvent;

fn mapping(deactivate: TriggerAction, stable: TriggerAction) -> MappingConfig {
    let mut mapping = default_mapping_config();
    mapping.deactivate.action = deactivate;
    mapping.stable.action = stable;
    mapping
}

/// Notes in `sounding` the tiles whose step's note `events` start and end, one a tile at most, and
/// returns the tiles whose note-off came with none sounding. A live press ends its own note.
fn note_step(
    sounding: &mut [bool; TILE_COUNT],
    events: &[MusicalEvent],
    intents: &[TileTriggerIntent],
) -> Vec<usize> {
    let mut unmatched = Vec::new();
    for (event, intent) in events.iter().zip(intents) {
        let tile = intent.y * GRID_WIDTH + intent.x;
        match event {
            MusicalEvent::NoteOn { .. } => sounding[tile] = true,
            MusicalEvent::NoteOff { .. } if !std::mem::take(&mut sounding[tile]) => {
                unmatched.push(tile)
            }
            MusicalEvent::NoteOff { .. } | MusicalEvent::Cc { .. } => {}
        }
    }
    unmatched
}

/// Steps of one run with random taps and actions, the trigger roll dropping every `drop_every`th
/// Activate and every `drop_offs_every`th Deactivate (none at 0): a Deactivate the roll passed that the mapping plays as a note and that
/// did not play (a note-on always, a note-off while its tile's note sounds), or a note-off with
/// no note sounding.
fn mapped_mismatches(
    behavior: NativeBehavior,
    seed: u64,
    mapping: &MappingConfig,
    [drop_every, drop_offs_every]: [usize; 2],
) -> Vec<String> {
    let mut engine = engine_mapped(behavior, seed, mapping.clone());
    let mut roll = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut sounding = [false; TILE_COUNT];
    let (mut activates, mut deactivates) = (0, 0);
    let mut mismatches = Vec::new();
    for step in 0..STEPS {
        roll ^= roll << 13;
        roll ^= roll >> 7;
        roll ^= roll << 17;
        if roll.is_multiple_of(3) {
            for input in input(behavior, &engine, roll) {
                engine.on_input_result(input, None).unwrap();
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
                    deactivates += 1;
                    if drop_offs_every > 0 && deactivates % drop_offs_every == 0 {
                        return false;
                    }
                    passed.push(intent.y * GRID_WIDTH + intent.x);
                }
                true
            })
            .unwrap();
        let intents: Vec<_> = result.event_intents.iter().flatten().cloned().collect();
        for tile in passed {
            let plays = match mapping.deactivate.action {
                TriggerAction::NoteOn => true,
                TriggerAction::NoteOff => sounding[tile],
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
        for tile in note_step(&mut sounding, &result.events, &intents) {
            mismatches.push(format!("step {step} tile {tile}: note-off without a note"));
        }
    }
    mismatches
}

fn assert_paired(mapping: &MappingConfig, drop_every: usize) {
    assert_paired_dropping(mapping, [drop_every, 0]);
}

fn assert_paired_dropping(mapping: &MappingConfig, drops: [usize; 2]) {
    for id in list_native_behavior_ids() {
        let behavior = get_native_behavior(id).unwrap();
        for seed in 0..SEEDS {
            let mismatches = mapped_mismatches(behavior, seed, mapping, drops);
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

/// Stays On strikes a held tile every step, which is still one note for its Off to end.
#[test]
fn hold_trig_notes_end_with_one_note_off() {
    assert_paired(&mapping(TriggerAction::NoteOff, TriggerAction::NoteOn), 0);
    assert_paired(&mapping(TriggerAction::NoteOff, TriggerAction::NoteOn), 2);
}

/// With Always Note Off switched off the roll drops note-offs too: a note left sounding still
/// takes one note-off, and none plays for a tile whose note ended.
#[test]
fn note_offs_the_roll_drops_leave_no_stray_note_off_later() {
    assert_paired_dropping(
        &mapping(TriggerAction::NoteOff, TriggerAction::None),
        [2, 3],
    );
    assert_paired_dropping(
        &mapping(TriggerAction::NoteOff, TriggerAction::None),
        [3, 2],
    );
}
