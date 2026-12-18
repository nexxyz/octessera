use super::*;

/// A direct pattern layer that plays every On and Off.
fn direct_pattern(behavior: NativeBehavior) -> NativeLayerEngine {
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        mapping_config: {
            let mut mapping = default_mapping_config();
            mapping.deactivate.action = TriggerAction::NoteOff;
            mapping
        },
        ..base_config()
    })
    .unwrap()
}

fn played(step: &NativeTickResult, kind: TileTriggerKind) -> Vec<usize> {
    step.event_intents
        .iter()
        .flatten()
        .filter(|intent| intent.kind == kind)
        .map(|intent| intent.y * GRID_WIDTH + intent.x)
        .collect()
}

/// A Rate resync starts a direct pattern's cycle over between steps; the next step plays each
/// tile's change since before the restart, as it plays a press: an Off for a tile lit before it
/// and dark after the step, an On for one the other way round, and no second strike for a tile
/// lit throughout.
#[test]
fn the_step_after_a_restart_plays_each_tiles_change_since_before_it() {
    for behavior in [NativeBehavior::Euclid, NativeBehavior::Polyrhythm] {
        let mut ended = 0;
        for steps in 1..64 {
            let mut engine = direct_pattern(behavior);
            for _ in 0..steps {
                engine.tick().unwrap();
            }
            let before = engine.model().unwrap().tiles;
            engine.restart_transport_phase();
            let step = engine.tick().unwrap();
            let after = &step.model.tiles;
            let offs = played(&step, TileTriggerKind::Deactivate);
            let ons = played(&step, TileTriggerKind::Activate);
            for tile in 0..before.len() {
                let label = format!("{behavior:?} after {steps} steps, tile {tile}");
                assert_eq!(
                    offs.contains(&tile),
                    before[tile] && !after[tile],
                    "{label}"
                );
                assert_eq!(ons.contains(&tile), !before[tile] && after[tile], "{label}");
                ended += usize::from(before[tile] && !after[tile]);
            }
        }
        assert!(ended > 0, "{behavior:?}: some restart darkens a lit tile");
    }
}
