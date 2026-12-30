//! Arp pool keys for tests: a Synth key as a press puts it in a pool, and what the pools hold.

use super::*;

/// A press of Synth `slot`'s key `note`, held down, as another source's.
pub(crate) fn synth_key(
    slot: u8,
    note: u8,
) -> (
    crate::native_runner::held_keys::KeyPress,
    crate::native_runner::held_keys::Sound,
) {
    let key = crate::native_runner::held_keys::KeyPress {
        slot,
        note,
        pad: note_pad(note),
        velocity: 100,
        transpose: 0,
        shift: 0,
        length_ms: None,
        player: Default::default(),
        turn: None,
    };
    let sound = crate::native_runner::held_keys::Sound::Audio {
        channel: slot,
        note,
        velocity: 100,
    };
    (key, sound)
}

/// A key `note` on Synth `slot`, as a layer's press puts it on its Arp's list.
pub(crate) fn arp_key(slot: u8, note: u8) -> crate::native_runner::link_events::LinkPress {
    let (key, _) = synth_key(slot, note);
    crate::native_runner::link_events::LinkPress {
        key,
        intent: super::drum_routing::intent(0, 0),
        live_tile: None,
        arp_gap: None,
    }
}

/// The pad `synth_key` gives a key `note`, one for each note of any five octaves.
pub(crate) fn note_pad(note: u8) -> crate::native_runner::pad::Pad {
    let tile = usize::from(note) % (GRID_WIDTH * GRID_HEIGHT);
    crate::native_runner::pad::Pad::of_tile(tile % GRID_WIDTH, tile / GRID_WIDTH)
}

/// Puts Synth `slot`'s key `pitch` down in `layer`'s Arp pool, as a press of that layer does.
pub(crate) fn put_arp_key(runner: &mut NativeRunner, layer: usize, slot: u8, pitch: u8) {
    let press = arp_key(slot, pitch);
    let holder = crate::native_runner::link_arp_pool::TurnHolder::Tile(press.key.pad);
    runner.link_arp.pools[layer][usize::from(slot)].keys.push(
        crate::native_runner::link_arp_pool::PoolKey {
            press,
            holder,
            until: None,
        },
    );
}

/// Sets `layer`'s Arp Speed to one turn per layer step.
pub(crate) fn arp_turn_per_step(runner: &mut NativeRunner, layer: usize) {
    let step = u64::from(runner.step_pulses_for_layer(layer))
        * crate::native_runner::link_step_span::POSITIONS_PER_PULSE;
    runner.layers[layer].link.arp.speed = crate::native_runner::ArpSpeed::ALL
        .into_iter()
        .find(|speed| speed.positions() == step)
        .expect("a Speed of one layer step");
}

/// The keys down in `layer`'s Arp pools, as (slot, pitch), in slot and joining order.
pub(crate) fn arp_pool_keys(runner: &NativeRunner, layer: usize) -> Vec<(u8, u8)> {
    runner.link_arp.pools[layer]
        .iter()
        .flat_map(|pool| &pool.keys)
        .map(|key| (key.press.key.slot, key.press.key.note))
        .collect()
}
