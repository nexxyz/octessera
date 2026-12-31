//! The fuzz runner's instruments and layers.

use super::super::*;
use crate::native_runner::lane_sources::LaneKind;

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
pub(super) fn instrument(slot: usize) -> (&'static str, &'static str) {
    const INSTRUMENTS: [(&str, &str); 8] = [
        ("synth", "hold"),
        ("synth", "hold"),
        ("sampler", "hold"),
        ("drum", "oneshot"),
        ("midi", "hold"),
        ("fm", "oneshot"),
        ("synth", "hold"),
        ("synth", "hold"),
    ];
    INSTRUMENTS[slot]
}

/// Whether layer 1 scans from the start: in poly lanes on poly seeds, else in mono lanes on even
/// seeds.
fn scans_first_layer(seed: u64) -> bool {
    seed.is_multiple_of(2) || is_poly(seed)
}

/// A seed's own pick among `choices` for its option `option`, drawn apart from every other
/// option, so no two options always meet or never do.
pub(super) fn seed_option(seed: u64, option: u64, choices: u64) -> u64 {
    let mut mixed = seed ^ option.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ mixed >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    (mixed ^ mixed >> 31) % choices
}

/// Whether the seed plays note stamps: one seed in three.
pub(super) fn stamps_notes(seed: u64) -> bool {
    seed_option(seed, 10, 3) == 0
}

/// A random note stamp on `percent` of the draws, none on the others.
pub(super) fn random_note_stamp(rng: &mut Rng, percent: u64) -> Option<u8> {
    rng.chance(percent).then(|| 36 + rng.below(36) as u8)
}

/// Puts some of the changed layers in Stamp mode with part of their tiles stamped, drawn from an
/// option of their own: a poly layer stamps whole rows of one note each, so each lane keeps one
/// pitch.
fn stamp_notes(runner: &mut NativeRunner, seed: u64) {
    let mut rng = Rng(seed_option(seed, 11, u64::MAX) | 1);
    for layer in [0, 1, 2, LOOPER, SEQUENCER] {
        if rng.chance(40) {
            continue;
        }
        let stamps = &mut runner.layers[layer].link.note_stamps;
        stamps.mode = NoteMode::Stamp;
        for y in 0..GRID_HEIGHT {
            let row = random_note_stamp(&mut rng, 70);
            for x in 0..GRID_WIDTH {
                stamps.tiles[y * GRID_WIDTH + x] = if pinned(seed, layer) {
                    row
                } else {
                    random_note_stamp(&mut rng, 60)
                };
            }
        }
    }
}

/// Whether the seed's pulses come from an external MIDI clock: one seed in four.
pub(super) fn is_external(seed: u64) -> bool {
    seed_option(seed, 0, 4) == 0
}

/// How far the script's clock moves on per pulse: a pulse of the seed's external master tempo,
/// 60 to 200 BPM, or on the internal clock one at 120 BPM.
pub(super) fn pulse_length(seed: u64) -> std::time::Duration {
    let bpm = if is_external(seed) {
        60 + seed_option(seed, 9, 141) as u32
    } else {
        120
    };
    std::time::Duration::from_secs(60) / (24 * bpm)
}

/// Every third seed plays poly lanes.
pub(super) fn is_poly(seed: u64) -> bool {
    seed.is_multiple_of(3)
}

/// The layers that scan in poly lanes, which keep each lane on one pitch: the Sequencer, and on
/// poly seeds layer 1.
pub(super) fn pinned(seed: u64, layer: usize) -> bool {
    layer == SEQUENCER || is_poly(seed) && layer == 0
}

pub(super) type Frames<T = bool> = [[T; GRID_WIDTH * GRID_HEIGHT]; KEYS_LAYERS];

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

/// Behaviors that animate their tiles on their own, the listening ones to a made-up sound; each seed gives the last layer one. It plays
/// its slot directly, not scanning, so the pattern behaviors, which redraw their tiles when a
/// resync restarts them, show what a resync does to a direct layer's notes.
const WANDERERS: [NativeBehavior; 19] = [
    NativeBehavior::Euclid,
    NativeBehavior::Groove,
    NativeBehavior::Ostinato,
    NativeBehavior::Clave,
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
    NativeBehavior::Spectrum,
    NativeBehavior::Volumes,
    NativeBehavior::Waveform,
];

/// Slots as `instrument` lists them: the Sampler and Drum stamp most tiles with one of four pads
/// and leave the rightmost column unstamped, the MIDI Inst. plays channel 6, the FM cuts at a
/// note-off, slot 7 is the wanderer's and slot 8 the plain layer's, whose On waits and repeats on
/// some seeds; the Drum also has MIDI Drum notes stamped for when it turns one. Layers 2 and 3
/// play Keys on slots 2 and 3, layer 4 the plain Keys layer, 5 an overdubbing Looper on the MIDI
/// Inst., 6 a two-page Sequencer scanning slot 1 in poly lanes, 7 a dark, unspawning Life on the
/// FM with Note Preview off, so its next step plays what a press changed, and 8 a seed's
/// self-animating behavior on slot 7, whose Y Bend lane bends the slot by each tile's row, and
/// the MIDI Inst. while a Stop points its taps there. Layer 2 is the only layer on its Hold
/// Synth. Layer 1 scans
/// slot 1 with Note Preview at step quantize, in poly lanes on poly seeds, else in mono lanes with
/// a seed's Sections on even seeds, a seed's Delay Stamp waiting on two tiles in three of its scan;
/// on the other seeds it plays Keys on the FM, whose Off waits
/// three quarters of a step on seeds 1 and 5. The poly lanes scan the columns with their pitch
/// varying only from lane to lane, so a scan's Off, from another tile of its lane, names the note
/// the lane started. Every layer is seeded, so each draws its own random stream
/// whichever layer is selected. On a seed in three some of layers 1, 2, 3, the Looper and the
/// Sequencer play note stamps on part of their tiles. Returns the runner, stopped, and what its
/// Stop and the lane's menu edit sent, for the sinks to hear.
pub(super) fn fuzz_runner(seed: u64) -> (NativeRunner, Vec<RunnerMessage>) {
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
    for slot in 0..INSTRUMENT_COUNT {
        let (kind, mode) = instrument(slot);
        instruments[slot]["type"] = json!(kind);
        instruments[slot]["noteBehavior"] = json!(mode);
    }
    instruments[2]["sample"]["assignments"] = json!(stamps("sampleSlot"));
    for pad in 0..4 {
        instruments[2]["sample"]["slots"][pad]["loop"] = json!("forward");
    }
    instruments[3]["drum"]["assignments"] = json!(stamps("voice"));
    let notes = (0..GRID_HEIGHT)
        .flat_map(|y| (0..GRID_WIDTH - 1).map(move |x| (x, y)))
        .map(|(x, y)| json!({ "x": x, "y": y, "note": 36 + (x + y) % 4, "velocity": 100 }))
        .collect::<Vec<_>>();
    for (key, value) in [
        ("enabled", json!(true)),
        ("channel", json!(9)),
        ("assignments", json!(notes)),
    ] {
        instruments[3]["midiDrum"][key] = value;
    }
    for (key, value) in [
        ("channel", json!(5)),
        ("enabled", json!(true)),
        ("velocity", json!(100)),
    ] {
        instruments[4]["midi"][key] = value;
    }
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
    let dark = json!({ "cells": vec![false; GRID_WIDTH * GRID_HEIGHT], "randomCellsPerTick": 0 });
    new_behavior(&mut runner, LIFE, NativeBehavior::Life, dark);
    set_rows(&mut runner.layers[LIFE].link, 5, TriggerAction::NoteOn);
    let wanderer = WANDERERS[seed as usize % WANDERERS.len()];
    new_behavior(&mut runner, WANDERER, wanderer, json!({}));
    if wanderer.hears().is_some() {
        runner.sound_listening = crate::native_runner::sound_listening::SoundListening::scripted();
    }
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
    // The keyboards' wheels move a lane of each kind, the plain layer's none.
    for layer in (0..WANDERER).filter(|layer| *layer != PLAIN) {
        let link = &mut runner.layers[layer].link;
        link.lane_mut(ModulationAxis::ModWheel, LaneKind::FilterCutoff)
            .enabled = true;
        link.lane_mut(ModulationAxis::ModWheel, LaneKind::Bend)
            .enabled = true;
        link.lane_mut(ModulationAxis::Pressure, LaneKind::Velocity)
            .enabled = true;
        link.lane_mut(ModulationAxis::Pressure, LaneKind::FilterResonance)
            .enabled = true;
    }
    runner.layers[LIFE].link.note_preview = false;
    let plain = &mut runner.layers[PLAIN].link;
    plain.scale = "chromatic".into();
    (plain.lowest_note, plain.highest_note, plain.starting_note) = (0, 127, 36);
    (plain.x_steps, plain.y_steps) = (1, 8);
    let delays = crate::timing_units::LinkDelay::ALL;
    let delay = delays[(seed_option(seed, 1, 4) * 3) as usize];
    plain.stamp_every_tile(delay.wire_name(), 0);
    // On some seeds some tiles carry a second stamp whose hits wait and repeat, so Offs meet
    // hits still to come.
    let waits = seed_option(seed, 2, 3) == 2;
    let repeats = seed_option(seed, 4, 2) == 1;
    if waits || repeats {
        let delay = if waits {
            delays[seed_option(seed, 3, 12) as usize]
        } else {
            delay
        };
        let retrigger_count = if repeats {
            1 + seed_option(seed, 5, 4) as u8
        } else {
            0
        };
        plain.set_stamp(2, delay.wire_name(), retrigger_count);
        for tile in 0..GRID_WIDTH * GRID_HEIGHT {
            if (tile as u64 + seed).is_multiple_of(2) {
                plain.paint_tile(tile % GRID_WIDTH, tile / GRID_WIDTH, 2);
            }
        }
    }
    runner.transpose.enabled[PLAIN] = false;
    runner.instruments[5].note_off_cuts = true;
    let link = &mut runner.layers[0].link;
    if scans_first_layer(seed) {
        link.scan_mode = ScanMode::Scanning;
        link.scan_sections = [1, 2, 4][seed_option(seed, 6, 3) as usize];
        // A scan's Off takes the dark tile's stamp, so a stamp that waits on some tiles only
        // lets an Off land before a delayed On of its key.
        let pick = seed_option(seed, 9, 11 * 3);
        link.set_stamp(1, delays[1 + (pick % 11) as usize].wire_name(), 0);
        for tile in (0..GRID_WIDTH * GRID_HEIGHT)
            .filter(|tile| !(*tile as u64 + pick / 11).is_multiple_of(3))
        {
            link.paint_tile(tile % GRID_WIDTH, tile / GRID_WIDTH, 1);
        }
    } else {
        set_rows(link, 5, TriggerAction::NoteOn);
        if seed_option(seed, 7, 4) == 1 {
            link.stamp_every_tile("3/4", 0);
        }
    }
    for layer in (0..LAYER_COUNT).filter(|layer| pinned(seed, *layer)) {
        let link = &mut runner.layers[layer].link;
        set_rows(link, 0, TriggerAction::NoteOn);
        link.scan_mode = ScanMode::Scanning;
        link.scan_lanes = ScanLanes::Poly;
        link.scan_axis = ScanAxis::Columns;
        link.scan_sections = 1;
        link.x_steps = 0;
    }
    if stamps_notes(seed) {
        stamp_notes(&mut runner, seed);
    }
    // Every engine takes the Link set above, as a menu edit would hand it over.
    runner.refresh_all_layer_links();
    runner.skip_startup_splash();
    let mut messages = runner.send(HostMessage::TransportStop).unwrap();
    // The wanderer bends its slot by each tile's row, so Stop has a lane bend to take back.
    runner.select_active_layer(WANDERER).unwrap();
    let lane = format!("layers.{WANDERER}.link.y.bend.enabled");
    super::menu_edits::menu_bool(&mut runner, &lane, true);
    runner.select_active_layer(0).unwrap();
    messages.extend(runner.messages_without_snapshot().unwrap());
    runner.rebuild_menu();
    (runner, messages)
}

fn new_behavior(runner: &mut NativeRunner, layer: usize, behavior: NativeBehavior, config: Value) {
    runner.layers[layer].behavior_id = behavior.id().into();
    runner
        .replace_layer_engine_with_config(layer, behavior, config.clone(), None)
        .unwrap();
    runner.set_layer_behavior_config(layer, config);
}

fn set_rows(link: &mut NativeLinkLayer, slot: usize, on: TriggerAction) {
    link.activate.slot = slot;
    link.stable.slot = slot;
    link.deactivate.slot = slot;
    link.activate.action = on;
    link.stable.action = TriggerAction::None;
    link.deactivate.action = TriggerAction::NoteOff;
}
