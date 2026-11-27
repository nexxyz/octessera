//! The fuzz runner's instruments and layers.

use super::super::*;

pub(super) const KEYS_LAYERS: usize = 4;
/// The last Keys layer, which no change reaches: it plays its own Hold Synth with a pitch of its
/// own on every tile, so each lit tile is exactly one held key.
pub(super) const PLAIN: usize = 3;
pub(super) const PLAIN_SLOT: usize = 7;
pub(super) const LOOPER: usize = 4;
pub(super) const SEQUENCER: usize = 5;
pub(super) const LIFE: usize = 6;
pub(super) const WANDERER: usize = 7;
/// The wanderer's own Hold Synth slot, which no change or Notes In key reaches.
pub(super) const WANDERER_SLOT: usize = 6;
/// Each slot's instrument type and Note Mode, as the menu names them; changes return to them now
/// and then.
pub(super) const INSTRUMENTS: [(&str, &str); 8] = [
    ("synth", "oneshot"),
    ("synth", "hold"),
    ("sampler", "hold"),
    ("drum", "oneshot"),
    ("midi", "hold"),
    ("fm", "oneshot"),
    ("synth", "hold"),
    ("synth", "hold"),
];

pub(super) type Frames = [[bool; GRID_WIDTH * GRID_HEIGHT]; KEYS_LAYERS];

pub(super) struct Rng(pub(super) u64);

impl Rng {
    pub(super) fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }

    pub(super) fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// Behaviors that animate their tiles on their own; each seed gives the last layer one.
const WANDERERS: [NativeBehavior; 12] = [
    NativeBehavior::Bounce,
    NativeBehavior::Bubbles,
    NativeBehavior::Ant,
    NativeBehavior::Boids,
    NativeBehavior::Orbit,
    NativeBehavior::Gravity,
    NativeBehavior::Twinkle,
    NativeBehavior::Raindrops,
    NativeBehavior::Pong,
    NativeBehavior::ForestFire,
    NativeBehavior::Brain,
    NativeBehavior::Cyclic,
];

/// Slots as `INSTRUMENTS` lists them: the Sampler and Drum stamp most tiles with one of four pads
/// and leave the rightmost column unstamped, the MIDI Inst. plays channel 6, slot 7 is the
/// wanderer's and slot 8 the plain layer's. Layers 1-3 play Keys on slots 1-3, layer 4 the plain
/// Keys layer, 5 an overdubbing Looper on the MIDI Inst., 6 a two-page Sequencer scanning on
/// slot 3, 7 a dark, unspawning Life on slot 2 with Note Preview off, so its next step plays what
/// a press changed, and 8 a seed's self-animating behavior on slot 7. On even seeds layer 2 scans
/// in mono lanes with a seed's Sections, so its presses preview; on seeds 2, 6, 10 slot 1 cuts at
/// a note-off and layer 1's Off waits two steps. With `poly` the Sequencer plays slot 2 in poly
/// lanes along the columns with its pitch varying only from lane to lane, so a scan's Off, from
/// another tile of its lane, names the note the lane started. Every layer is seeded, so each draws
/// its own random stream whichever layer is selected.
pub(super) fn fuzz_runner(poly: bool, seed: u64) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.test_set_midi_enabled(true);
    runner.midi.notes_in = true;
    let mut payload = runner.config_payload();
    let instruments = &mut payload["runtimeConfig"]["instruments"];
    let stamps = |pad: &str| {
        (0..GRID_HEIGHT)
            .flat_map(|y| (0..GRID_WIDTH - 1).map(move |x| (x, y)))
            .map(|(x, y)| match pad {
                "voice" => json!({ "x": x, "y": y, "voice": (x + y) % 4 }),
                _ => json!({
                    "x": x, "y": y, "sampleSlot": (x * 3 + y) % 4, "tuneSemis": 0, "tuneCents": 0
                }),
            })
            .collect::<Vec<_>>()
    };
    for (slot, (kind, mode)) in INSTRUMENTS.iter().enumerate() {
        instruments[slot]["type"] = json!(kind);
        instruments[slot]["noteBehavior"] = json!(mode);
    }
    instruments[2]["sample"]["assignments"] = json!(stamps("sampleSlot"));
    for pad in 0..4 {
        instruments[2]["sample"]["slots"][pad]["loop"] = json!("forward");
    }
    instruments[3]["drum"]["assignments"] = json!(stamps("voice"));
    instruments[4]["midi"] = json!({ "channel": 5, "enabled": true, "velocity": 100 });
    runner.apply_config_payload(payload).unwrap();
    for layer in &mut runner.layers {
        layer.seeded = true;
    }
    for layer in 0..KEYS_LAYERS {
        let quantize = if layer == 2 { "immediate" } else { "step" };
        let config = json!({ "quantize": quantize });
        new_behavior(&mut runner, layer, NativeBehavior::Keys, config);
        let slot = if layer == PLAIN { PLAIN_SLOT } else { layer };
        set_rows(&mut runner.layers[layer].link, slot, TriggerAction::NoteOn);
    }
    let looper = json!({ "mode": "overdub", "lengthSteps": 8 });
    new_behavior(&mut runner, LOOPER, NativeBehavior::Looper, looper);
    set_rows(&mut runner.layers[LOOPER].link, 4, TriggerAction::NoteOn);
    let pages = json!({ "pagesX": 2, "advanceSteps": 8 });
    new_behavior(&mut runner, SEQUENCER, NativeBehavior::Sequencer, pages);
    let link = &mut runner.layers[SEQUENCER].link;
    set_rows(link, 2, TriggerAction::NoteOn);
    link.scan_mode = ScanMode::Scanning;
    let dark = json!({ "cells": vec![false; GRID_WIDTH * GRID_HEIGHT], "randomCellsPerTick": 0 });
    new_behavior(&mut runner, LIFE, NativeBehavior::Life, dark);
    set_rows(&mut runner.layers[LIFE].link, 1, TriggerAction::NoteOn);
    let wanderer = WANDERERS[seed as usize % WANDERERS.len()];
    new_behavior(&mut runner, WANDERER, wanderer, json!({}));
    let rows = &mut runner.layers[WANDERER].link;
    set_rows(rows, WANDERER_SLOT, TriggerAction::NoteOn);
    for link in runner
        .layers
        .iter_mut()
        .take(WANDERER + 1)
        .map(|layer| &mut layer.link)
    {
        link.note_preview = true;
        // A poly scan's Off names the dark tile's own pitch and pad, so along a lane with Pitch
        // Steps or other pads it leaves notes sounding by design; mono lanes always close.
        link.scan_lanes = ScanLanes::Mono;
        link.seeded = true;
    }
    runner.layers[LIFE].link.note_preview = false;
    let plain = &mut runner.layers[PLAIN].link;
    plain.scale = "chromatic".into();
    (plain.lowest_note, plain.highest_note, plain.starting_note) = (0, 127, 36);
    (plain.x_pitch_steps, plain.y_pitch_steps) = (1, 8);
    plain.deactivate_timing.delay_steps = (seed % 4 * 2) as u8;
    runner.transpose.enabled[PLAIN] = false;
    if seed.is_multiple_of(2) {
        let link = &mut runner.layers[1].link;
        link.scan_mode = ScanMode::Scanning;
        link.scan_sections = [1, 2, 4][(seed / 2 % 3) as usize];
    }
    if seed % 4 == 2 {
        runner.instruments[0].note_off_cuts = true;
        runner.layers[0].link.deactivate_timing.delay_steps = 2;
    }
    if poly {
        let link = &mut runner.layers[SEQUENCER].link;
        set_rows(link, 1, TriggerAction::NoteOn);
        link.scan_lanes = ScanLanes::Poly;
        link.scan_axis = ScanAxis::Columns;
        link.x_pitch_enabled = false;
    }
    runner.sync_engine_runtime_config();
    runner.skip_startup_splash();
    runner.send(HostMessage::TransportStop).unwrap();
    runner.menu.rebuild(runner.menu_config());
    runner
}

fn new_behavior(runner: &mut NativeRunner, layer: usize, behavior: NativeBehavior, config: Value) {
    runner.layers[layer].behavior_id = behavior.id().into();
    runner
        .replace_layer_engine_with_config(layer, behavior, config, None)
        .unwrap();
}

fn set_rows(link: &mut NativeLinkLayer, slot: usize, on: TriggerAction) {
    link.activate_slot = slot;
    link.stable_slot = slot;
    link.deactivate_slot = slot;
    link.activate_action = on;
    link.stable_action = TriggerAction::None;
    link.deactivate_action = TriggerAction::NoteOff;
    link.activate_timing.delay_steps = 1;
}
