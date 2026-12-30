use super::*;

const LAYER: usize = 2;
const KEY: u8 = 60;

fn tiles(set: TileSet) -> Vec<usize> {
    (0..TILE_COUNT).filter(|tile| set[*tile]).collect()
}

#[test]
fn a_finger_lets_go_once_and_only_on_the_layer_that_took_its_press() {
    let mut holders = TileHolders::default();
    for (layer, tile) in [(0, 0), (7, 63), (2, 63), (2, 5)] {
        holders.finger_down(layer, tile);
    }
    let up = |holders: &mut TileHolders, tile| {
        let layers = (0..LAYER_COUNT).filter(|layer| holders.finger_up(*layer, tile));
        layers.collect::<Vec<_>>()
    };
    assert_eq!(up(&mut holders, 63), [2, 7]);
    assert!(up(&mut holders, 63).is_empty());
    assert!(up(&mut holders, 1).is_empty());
    assert!(holders.any_finger());
    assert_eq!(up(&mut holders, 0), [0]);
    assert_eq!(up(&mut holders, 5), [2]);
    assert!(!holders.any_finger());
    assert_eq!(holders, TileHolders::default());
}

/// A finger and two keys on one tile, let go in every order: only the last one lets the tile go.
#[test]
fn the_last_holder_lets_the_tile_go_in_every_order() {
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut holders = TileHolders::default();
        holders.finger_down(LAYER, 9);
        assert_eq!(holders.key(LAYER, KEY, Some(9)), None);
        assert_eq!(holders.key(LAYER, KEY + 1, Some(9)), None);
        let left = order.map(|holder| match holder {
            0 => holders.finger_up(LAYER, 9),
            key => holders.key(LAYER, KEY + key - 1, None) == Some(9),
        });
        assert_eq!(left, [false, false, true], "{order:?}");
        assert_eq!(holders, TileHolders::default());
    }
}

#[test]
fn a_key_struck_again_lets_the_tile_it_leaves_go() {
    let mut holders = TileHolders::default();
    holders.key(LAYER, KEY, Some(3));
    assert_eq!(holders.key(LAYER, KEY, Some(3)), None, "the same tile");
    assert_eq!(holders.key(LAYER, KEY, Some(4)), Some(3));
    holders.finger_down(LAYER, 4);
    assert_eq!(holders.key(LAYER, KEY, Some(5)), None, "a finger holds it");
    assert_eq!(holders.key(LAYER, KEY, None), Some(5));
    assert_eq!(holders.key(LAYER, KEY, None), None);
}

#[test]
fn the_pedal_keeps_what_is_let_go_until_it_comes_up() {
    let mut holders = TileHolders::default();
    holders.finger_down(LAYER, 1);
    holders.key(LAYER, KEY, Some(2));
    holders.key(LAYER, KEY + 1, Some(3));
    holders.pedal_down(LAYER);
    assert!(!holders.finger_up(LAYER, 1));
    assert_eq!(holders.key(LAYER, KEY, None), None);
    assert!([1, 2, 3].iter().all(|tile| holders.holds(LAYER, *tile)));
    assert!(!holders.holds(LAYER + 1, 1), "its own layer only");
    holders.finger_down(LAYER, 2);
    assert_eq!(tiles(holders.pedal_up(LAYER)), [1], "2 and 3 are held");
    assert!(holders.finger_up(LAYER, 2));
    assert_eq!(holders.key(LAYER, KEY + 1, None), Some(3));
    assert_eq!(holders, TileHolders::default());
}

#[test]
fn a_keyboard_gone_leaves_only_what_fingers_hold() {
    let mut holders = TileHolders::default();
    holders.pedal_down(LAYER);
    holders.finger_down(LAYER, 1);
    holders.finger_down(LAYER, 2);
    holders.key(LAYER, KEY, Some(2));
    holders.key(LAYER, KEY + 1, Some(3));
    holders.key(LAYER, KEY + 2, Some(4));
    holders.key(LAYER, KEY + 2, None);
    let mut all = holders;
    assert_eq!(tiles(holders.keyboard_up(LAYER)), [3, 4]);
    assert!(tiles(holders.keyboard_up(LAYER)).is_empty());
    assert!(holders.finger_up(LAYER, 1) && holders.finger_up(LAYER, 2));
    assert_eq!(tiles(all.all_up(LAYER)), [1, 2, 3, 4]);
    assert_eq!(all, TileHolders::default());
}
