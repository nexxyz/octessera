//! Every behavior that runs on its own, built from its default config on one seeded stream, and
//! Life once more with spawning on, ticked `TICKS` times with two taps between ticks, must render exactly the frames recorded in
//! `golden.txt`: one hash per tick of the lit tiles, triggers, colors and live tiles, plus the full
//! frame at the first tap and at the end. A change to neighbour order, random draws or init order
//! shows up as the first tick whose hash differs.
use super::{get_native_behavior, list_native_behavior_ids, NativeBehavior, NativeBehaviorState};
use crate::behavior::{BehaviorContext, BehaviorRenderModel, DeviceInput, TileTriggerType};
use crate::behavior_random::{stream_seed, LayerRandom, RandomSeed, RANDOM_DOMAIN_BUILD};
use crate::grid::GRID_WIDTH;
use serde_json::{json, Value};
use std::fmt::Write;

const GOLDEN: &str = include_str!("seeded_behavior_golden_frames/golden.txt");
const TICKS: usize = 96;
const HASHES_PER_LINE: usize = 16;
const PLAY_FAMILY: &[&str] = &["none", "keys", "looper", "sequencer"];
/// Before these ticks a tile goes down, and before the next one it comes up again.
const TAPS: [(usize, (usize, usize)); 2] = [(8, (3, 4)), (24, (6, 1))];
const FRAME_TICKS: [usize; 2] = [8, TICKS];

struct Run {
    hashes: Vec<u32>,
    frames: Vec<(usize, String)>,
}

fn fnv1a(bytes: &[u8], mut hash: u64) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

fn trigger_code(trigger: TileTriggerType) -> u8 {
    match trigger {
        TileTriggerType::Activate => 1,
        TileTriggerType::Stable => 2,
        TileTriggerType::Deactivate => 3,
        TileTriggerType::None => 4,
    }
}

fn model_bytes(model: &BehaviorRenderModel, context: &BehaviorContext, bytes: &mut Vec<u8>) {
    bytes.extend(model.tiles.iter().map(|lit| u8::from(*lit)));
    match &model.trigger_types {
        Some(triggers) => bytes.extend(triggers.iter().map(|trigger| trigger_code(*trigger))),
        None => bytes.push(0xFF),
    }
    match &model.tile_colors {
        Some(colors) => bytes.extend(colors.iter().flatten()),
        None => bytes.push(0xFF),
    }
    let palette = &model.palette;
    bytes.extend(
        palette
            .active
            .iter()
            .chain(&palette.inactive)
            .chain(&palette.stable),
    );
    for (x, y, down) in &context.live_tiles {
        bytes.extend([*x as u8, *y as u8, u8::from(*down)]);
    }
}

/// The tiles in index order, eight to a group: `A`/`S`/`D` lit with that trigger and lowercase
/// unlit with it, otherwise `#` lit and `.` unlit.
fn full_frame(model: &BehaviorRenderModel) -> String {
    let mut text = String::new();
    for (index, lit) in model.tiles.iter().enumerate() {
        if index > 0 && index % GRID_WIDTH == 0 {
            text.push(' ');
        }
        let trigger = model
            .trigger_types
            .as_ref()
            .and_then(|triggers| triggers.get(index).copied());
        let symbol = match trigger {
            Some(TileTriggerType::Activate) => 'A',
            Some(TileTriggerType::Stable) => 'S',
            Some(TileTriggerType::Deactivate) => 'D',
            Some(TileTriggerType::None) | None => '#',
        };
        text.push(match (lit, symbol) {
            (true, symbol) => symbol,
            (false, '#') => '.',
            (false, symbol) => symbol.to_ascii_lowercase(),
        });
    }
    text
}

fn apply_input(
    behavior: NativeBehavior,
    state: NativeBehaviorState,
    input: DeviceInput,
    bytes: &mut Vec<u8>,
) -> NativeBehaviorState {
    let mut context = BehaviorContext::new(120.0);
    let state = behavior.on_input(state, input, &mut context).unwrap();
    model_bytes(&behavior.render_model(&state).unwrap(), &context, bytes);
    state
}

fn run(behavior: NativeBehavior, config: Value) -> Run {
    let seed = RandomSeed::Seeded(stream_seed(7, RANDOM_DOMAIN_BUILD, 0));
    let mut random = LayerRandom::for_seed(Some(seed));
    random.scope(|| {
        let mut state = behavior.init(config).unwrap();
        let mut bytes = Vec::new();
        let mut run = Run {
            hashes: Vec::with_capacity(TICKS),
            frames: Vec::new(),
        };
        for tick in 1..=TICKS {
            bytes.clear();
            for (tap_tick, (x, y)) in TAPS {
                if tick == tap_tick {
                    let input = DeviceInput::GridPress { x, y };
                    state = apply_input(behavior, state, input, &mut bytes);
                } else if tick == tap_tick + 1 {
                    let input = DeviceInput::GridRelease { x, y };
                    state = apply_input(behavior, state, input, &mut bytes);
                }
            }
            let mut context = BehaviorContext::new(120.0);
            state = behavior.on_tick(state, &mut context).unwrap();
            let model = behavior.render_model(&state).unwrap();
            model_bytes(&model, &context, &mut bytes);
            let hash = fnv1a(&bytes, 0xCBF2_9CE4_8422_2325);
            run.hashes.push((hash ^ (hash >> 32)) as u32);
            if FRAME_TICKS.contains(&tick) {
                run.frames.push((tick, full_frame(&model)));
            }
        }
        run
    })
}

fn golden_block(id: &str, run: &Run) -> String {
    let mut text = format!("{id}\n");
    for (line, hashes) in run.hashes.chunks(HASHES_PER_LINE).enumerate() {
        let first = line * HASHES_PER_LINE + 1;
        let last = first + hashes.len() - 1;
        write!(text, "  ticks {first:>2}-{last:>2}:").unwrap();
        for hash in hashes {
            write!(text, " {hash:08x}").unwrap();
        }
        text.push('\n');
    }
    for (tick, frame) in &run.frames {
        writeln!(text, "  tick {tick:>2} frame: {frame}").unwrap();
    }
    text.push('\n');
    text
}

#[test]
fn seeded_behaviors_render_their_golden_frames() {
    let mut actual: String = list_native_behavior_ids()
        .iter()
        .filter(|id| !PLAY_FAMILY.contains(id))
        .map(|id| golden_block(id, &run(get_native_behavior(id).unwrap(), Value::Null)))
        .collect();
    let spawning =
        json!({"randomCellsPerTick": 3, "randomTickInterval": 4, "gliderSpawnInterval": 16});
    actual += &golden_block("life spawning", &run(NativeBehavior::Life, spawning));
    let golden = GOLDEN.replace("\r\n", "\n");
    for (expected, actual) in golden
        .split_inclusive("\n\n")
        .zip(actual.split_inclusive("\n\n"))
    {
        assert_eq!(expected.trim_end(), actual.trim_end());
    }
    assert_eq!(golden.trim_end(), actual.trim_end());
}
