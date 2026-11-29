use super::*;

fn engine(behavior: NativeBehavior, random_seed: Option<u64>) -> NativeLayerEngine {
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        random_seed: random_seed.map(RandomSeed::Seeded),
        ..base_config()
    })
    .unwrap()
}

fn run(engine: &mut NativeLayerEngine, ticks: usize) -> Vec<Vec<bool>> {
    (0..ticks)
        .map(|_| engine.tick(120.0).unwrap().model.tiles)
        .collect()
}

#[test]
fn seeded_engines_replay_thread_random_behaviors() {
    for behavior in [NativeBehavior::ForestFire, NativeBehavior::Raindrops] {
        let mut first = engine(behavior, Some(7));
        let mut second = engine(behavior, Some(7));
        assert_eq!(run(&mut first, 24), run(&mut second, 24), "{behavior:?}");
    }
}

#[test]
fn restarting_the_stream_replays_from_the_same_state() {
    let mut engine = engine(NativeBehavior::ForestFire, Some(7));
    let start = engine.serialized_state().unwrap();
    engine.restart_random();
    let first = run(&mut engine, 24);
    let mut replay = NativeLayerEngine::from_serialized_state(
        NativeLayerEngineConfig {
            behavior: NativeBehavior::ForestFire,
            random_seed: Some(RandomSeed::Seeded(7)),
            ..base_config()
        },
        start,
    )
    .unwrap();
    replay.restart_random();
    assert_eq!(run(&mut replay, 24), first);
}

#[test]
fn global_seed_reshapes_hash_random_behaviors() {
    let mut first = engine(NativeBehavior::Coral, Some(7));
    let mut second = engine(NativeBehavior::Coral, Some(8));
    let mut unseeded = engine(NativeBehavior::Coral, None);
    let mut unseeded_again = engine(NativeBehavior::Coral, None);
    assert_ne!(run(&mut first, 48), run(&mut second, 48));
    assert_eq!(run(&mut unseeded, 48), run(&mut unseeded_again, 48));
}

#[test]
fn pattern_phase_reset_draws_from_the_seeded_stream() {
    let mut first = engine(NativeBehavior::Weave, Some(7));
    let mut second = engine(NativeBehavior::Weave, Some(8));
    first.reset_transport_phase();
    second.reset_transport_phase();
    assert_ne!(first.model().unwrap().tiles, second.model().unwrap().tiles);
}

#[test]
fn seeded_twinkle_replays_after_a_transport_reset() {
    let mut engine = engine(NativeBehavior::Twinkle, Some(7));
    engine.restart_random();
    engine.reset_transport_phase();
    let start = engine.serialized_state().unwrap();
    let first = run(&mut engine, 24);
    let mut replay = NativeLayerEngine::from_serialized_state(
        NativeLayerEngineConfig {
            behavior: NativeBehavior::Twinkle,
            random_seed: Some(RandomSeed::Seeded(7)),
            ..base_config()
        },
        start,
    )
    .unwrap();
    replay.reset_transport_phase();
    assert_eq!(run(&mut replay, 24), first);
}

#[test]
fn unseeded_streams_give_hash_only_worlds_a_fresh_start() {
    let unseeded = |behavior, stream| {
        let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior,
            random_seed: Some(RandomSeed::Unseeded(stream)),
            ..base_config()
        })
        .unwrap();
        run(&mut engine, 64)
    };
    for behavior in [
        NativeBehavior::Cracks,
        NativeBehavior::Coral,
        NativeBehavior::CrystalGrowth,
        NativeBehavior::MazeGrowth,
        NativeBehavior::Physarum,
        NativeBehavior::Gravity,
        NativeBehavior::SandRipples,
        NativeBehavior::Rivers,
        NativeBehavior::LavaLamp,
    ] {
        assert_ne!(
            unseeded(behavior, 10),
            unseeded(behavior, 20),
            "{behavior:?}"
        );
        assert_eq!(
            unseeded(behavior, 10),
            unseeded(behavior, 10),
            "{behavior:?}"
        );
    }
}

#[test]
fn unseeded_patterns_follow_only_their_own_seed_option() {
    let unseeded = |behavior, stream| {
        let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior,
            random_seed: Some(RandomSeed::Unseeded(stream)),
            ..base_config()
        })
        .unwrap();
        engine.reset_transport_phase();
        run(&mut engine, 64)
    };
    for behavior in [
        NativeBehavior::Weave,
        NativeBehavior::Polyrhythm,
        NativeBehavior::Breaks,
        NativeBehavior::Fills,
        NativeBehavior::Clave,
        NativeBehavior::Groove,
        NativeBehavior::Euclid,
        NativeBehavior::Ostinato,
        NativeBehavior::Motif,
        NativeBehavior::Canon,
        NativeBehavior::Chords,
        NativeBehavior::Contour,
        NativeBehavior::Cadence,
        NativeBehavior::Phrase,
    ] {
        assert_eq!(
            unseeded(behavior, 10),
            unseeded(behavior, 20),
            "{behavior:?}"
        );
    }
}

/// Kuramoto's starting phases and jitter come from the layer's stream: Seed replays them, and
/// two layers at the same settings, or two unseeded starts, do not flash in unison.
#[test]
fn kuramoto_follows_seed_and_the_unseeded_stream() {
    let kuramoto = |random_seed| {
        let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior: NativeBehavior::Kuramoto,
            random_seed: Some(random_seed),
            ..base_config()
        })
        .unwrap();
        run(&mut engine, 48)
    };
    assert_eq!(
        kuramoto(RandomSeed::Seeded(7)),
        kuramoto(RandomSeed::Seeded(7))
    );
    assert_ne!(
        kuramoto(RandomSeed::Seeded(7)),
        kuramoto(RandomSeed::Seeded(8))
    );
    assert_ne!(
        kuramoto(RandomSeed::Unseeded(10)),
        kuramoto(RandomSeed::Unseeded(20))
    );
}
