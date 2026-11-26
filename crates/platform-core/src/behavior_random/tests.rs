use super::*;
use rand::Rng;

fn draws(random: &mut LayerRandom) -> Vec<u32> {
    random.scope(|| (0..8).map(|_| rng().gen_range(0..1000)).collect())
}

#[test]
fn seeded_stream_replays_after_restart() {
    let mut random = LayerRandom::new(Some(stream_seed(42, RANDOM_DOMAIN_BUILD, 0)));
    let first = draws(&mut random);
    let continued = draws(&mut random);
    random.restart();
    assert_eq!(draws(&mut random), first);
    assert_ne!(first, continued);
}

#[test]
fn stream_seed_separates_layers_domains_and_global_seeds() {
    let base = stream_seed(42, RANDOM_DOMAIN_BUILD, 0);
    assert_ne!(base, stream_seed(42, RANDOM_DOMAIN_BUILD, 1));
    assert_ne!(base, stream_seed(42, RANDOM_DOMAIN_LINK, 0));
    assert_ne!(base, stream_seed(43, RANDOM_DOMAIN_BUILD, 0));
}

#[test]
fn salt_is_zero_outside_a_layer_stream() {
    assert_eq!(salt(), 0);
    LayerRandom::new(None).scope(|| assert_eq!(salt(), 0));
    LayerRandom::new(Some(8)).scope(|| assert_ne!(salt(), 0));
    LayerRandom::for_seed(Some(RandomSeed::Unseeded(8))).scope(|| assert_ne!(salt(), 0));
    assert_eq!(salt(), 0);
}

#[test]
fn unseeded_streams_vary_hash_choices_and_keep_the_seeded_salt() {
    let hashes = |seed| {
        LayerRandom::for_seed(Some(seed))
            .scope(|| (0..64).map(|i| tile_hash(0, i)).collect::<Vec<_>>())
    };
    assert_ne!(
        hashes(RandomSeed::Unseeded(10)),
        hashes(RandomSeed::Unseeded(20))
    );
    assert_eq!(LayerRandom::new(Some(8)).salt, 9);
    let unseeded = LayerRandom::for_seed(Some(RandomSeed::Unseeded(8)));
    assert_eq!(unseeded.random_seed(), Some(RandomSeed::Unseeded(8)));
    unseeded.clone().scope(|| assert!(!seeded()));
    LayerRandom::new(Some(8)).scope(|| assert!(seeded()));
}

#[test]
fn nested_scopes_restore_the_outer_stream() {
    let mut outer = LayerRandom::new(Some(1));
    let mut reference = LayerRandom::new(Some(1));
    let expected = draws(&mut reference);
    let observed = outer.scope(|| {
        let mut values = vec![rng().gen_range(0..1000)];
        LayerRandom::new(Some(2)).scope(|| rng().gen_range(0..1000));
        values.extend((0..7).map(|_| rng().gen_range(0..1000)));
        values
    });
    assert_eq!(observed, expected);
}

#[test]
fn tile_hash_does_not_fall_into_columns_or_bands() {
    for tick in 0..32 {
        let column_repeats = (0..56)
            .filter(|index| tile_hash(tick, *index) % 8 == tile_hash(tick, index + 8) % 8)
            .count();
        assert!(column_repeats < 24, "tick {tick}: {column_repeats}");
        let next_tick_repeats = (0..64)
            .filter(|index| tile_hash(tick, *index) % 100 == tile_hash(tick + 1, *index) % 100)
            .count();
        assert!(next_tick_repeats < 8, "tick {tick}: {next_tick_repeats}");
    }
}
