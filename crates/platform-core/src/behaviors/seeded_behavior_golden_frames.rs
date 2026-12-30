//! Every run in `cases`, built on one seeded stream and ticked `TICKS` times with its script's
//! taps, actions and Play notes between ticks, must render exactly the frames recorded in
//! `golden.txt`: hashes of the lit tiles, triggers, colors, intensities and live tiles, one per
//! tick plus the full frame at the first tap and at the end, or for an option or action run one
//! per 16 ticks. Run the same way through a layer engine, each tick's and input's intents (with
//! any intensity other than the default), events and live tiles must hash as recorded in
//! `engine_golden.txt`. A change to neighbor order, random draws,
//! init order, an option's effect, an action or the interpretation of a step shows up as the
//! first hash that differs; a failing test prints the whole actual file, to paste over the
//! golden once the change is intended. Every option run must also render unlike its base config.
use super::{NativeBehavior, NativeBehaviorState};
use crate::behavior::{
    BehaviorContext, BehaviorRenderModel, DeviceInput, StepPhase, TileTriggerType,
};
use crate::behavior_random::{stream_seed, LayerRandom, RandomSeed, RANDOM_DOMAIN_BUILD};
use crate::grid::GRID_WIDTH;
use crate::interpretation::{
    AxisStrategy, InterpretationEventProfile, InterpretationProfile, InterpretationStateProfile,
    TickStrategy, TileTriggerIntent,
};
use crate::mapping::{default_mapping_config, TriggerAction};
use crate::DEFAULT_TILE_INTENSITY;
use crate::{MusicalEvent, NativeLayerEngine, NativeLayerEngineConfig};
use cases::{base_of, cases, Case, Detail};
use serde_json::Value;
use std::fmt::Write;

mod cases;

const GOLDEN: &str = include_str!("seeded_behavior_golden_frames/golden.txt");
const ENGINE_GOLDEN: &str = include_str!("seeded_behavior_golden_frames/engine_golden.txt");
const TICKS: usize = 96;
const HASHES_PER_LINE: usize = 16;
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
    if let Some(intensities) = &model.tile_intensities {
        bytes.extend(intensities);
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
    phase: StepPhase,
    input: DeviceInput,
    bytes: &mut Vec<u8>,
) -> NativeBehaviorState {
    let mut context = BehaviorContext::new();
    context.step_phase = phase;
    let state = behavior.on_input(state, input, &mut context).unwrap();
    model_bytes(&behavior.render_model(&state).unwrap(), &context, bytes);
    state
}

/// What a behavior that listens to the sound hears at `tick`: every column swings on its own.
fn heard_at(tick: usize) -> [u8; GRID_WIDTH] {
    std::array::from_fn(|column| ((tick * (3 * column + 7) + 16 * column) % 128) as u8)
}

fn seed() -> RandomSeed {
    RandomSeed::Seeded(stream_seed(7, RANDOM_DOMAIN_BUILD, 0))
}

fn inputs_before(case: &Case, tick: usize) -> impl Iterator<Item = (StepPhase, DeviceInput)> + '_ {
    case.script
        .iter()
        .filter(move |(at, _, _)| *at == tick)
        .map(|(_, phase, input)| (*phase, input.clone()))
}

fn run(case: &Case) -> Run {
    let behavior = case.behavior;
    let mut random = LayerRandom::for_seed(Some(seed()));
    random.scope(|| {
        let mut state = behavior.init(case.config.clone()).unwrap();
        let mut bytes = Vec::new();
        let mut run = Run {
            hashes: Vec::with_capacity(TICKS),
            frames: Vec::new(),
        };
        for tick in 1..=TICKS {
            bytes.clear();
            for (phase, input) in inputs_before(case, tick) {
                state = apply_input(behavior, state, phase, input, &mut bytes);
            }
            let mut context = BehaviorContext::new();
            context.heard = heard_at(tick);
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

fn intent_bytes(intent: &TileTriggerIntent, bytes: &mut Vec<u8>) {
    bytes.extend([intent.x as u8, intent.y as u8, intent.kind as u8]);
    bytes.extend(intent.degree.to_le_bytes());
    if intent.intensity != DEFAULT_TILE_INTENSITY {
        bytes.push(intent.intensity);
    }
}

fn engine_bytes(
    events: &[MusicalEvent],
    event_intents: &[Option<TileTriggerIntent>],
    mapped_intents: &[TileTriggerIntent],
    live_tiles: &[TileTriggerIntent],
    bytes: &mut Vec<u8>,
) {
    for event in events {
        bytes.extend(format!("{event:?};").bytes());
    }
    for intent in event_intents {
        match intent {
            Some(intent) => intent_bytes(intent, bytes),
            None => bytes.push(0xFF),
        }
    }
    bytes.push(0xFE);
    for intent in mapped_intents.iter().chain(live_tiles) {
        intent_bytes(intent, bytes);
    }
    bytes.push(0xFE);
}

/// A layer engine that plays every change and, where a behavior reports them, its stable tiles.
fn engine(behavior: NativeBehavior, behavior_config: Value) -> NativeLayerEngine {
    let mut mapping_config = default_mapping_config();
    mapping_config.stable.action = TriggerAction::NoteOn;
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        behavior_config,
        interpretation_profile: InterpretationProfile {
            id: "golden".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: true,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        mapping_config,
        layer_index: 0,
        random_seed: Some(seed()),
    })
    .unwrap()
}

fn engine_run(case: &Case) -> Run {
    let mut engine = engine(case.behavior, case.config.clone());
    let mut bytes = Vec::new();
    let mut hashes = Vec::with_capacity(TICKS);
    for tick in 1..=TICKS {
        bytes.clear();
        for (phase, input) in inputs_before(case, tick) {
            engine.set_step_phase(phase);
            let result = engine.on_input_result(input, None).unwrap();
            let (events, offs): (Vec<_>, Vec<_>) = result.waiting_offs.into_iter().unzip();
            let pressed: Vec<_> = result
                .live_tiles
                .iter()
                .filter(|tile| tile.kind == crate::TileTriggerKind::Activate)
                .cloned()
                .collect();
            engine_bytes(&[], &[], &pressed, &result.live_tiles, &mut bytes);
            engine_bytes(&events, &offs, &[], &[], &mut bytes);
        }
        engine.set_heard(heard_at(tick));
        let result = engine.tick().unwrap();
        engine_bytes(
            &result.events,
            &result.event_intents,
            &result.mapped_intents,
            &[],
            &mut bytes,
        );
        let hash = fnv1a(&bytes, 0xCBF2_9CE4_8422_2325);
        hashes.push((hash ^ (hash >> 32)) as u32);
    }
    Run {
        hashes,
        frames: Vec::new(),
    }
}

fn golden_block(case: &Case, run: &Run) -> String {
    let mut text = format!("{}\n", case.label);
    if case.detail == Detail::Compact {
        write!(text, "  ticks 1-{TICKS} by {HASHES_PER_LINE}:").unwrap();
        for hashes in run.hashes.chunks(HASHES_PER_LINE) {
            let bytes: Vec<u8> = hashes.iter().flat_map(|hash| hash.to_le_bytes()).collect();
            let hash = fnv1a(&bytes, 0xCBF2_9CE4_8422_2325);
            write!(text, " {:08x}", (hash ^ (hash >> 32)) as u32).unwrap();
        }
        text.push_str("\n\n");
        return text;
    }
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

fn golden_text(run: fn(&Case) -> Run) -> String {
    cases()
        .iter()
        .map(|case| golden_block(case, &run(case)))
        .collect()
}

fn assert_golden(file: &str, golden: &str, actual: &str) {
    let golden = golden.replace("\r\n", "\n");
    if golden.trim_end() != actual.trim_end() {
        eprintln!("whole actual {file}:\n{actual}");
    }
    for (expected, actual) in golden
        .split_inclusive("\n\n")
        .zip(actual.split_inclusive("\n\n"))
    {
        assert_eq!(expected.trim_end(), actual.trim_end());
    }
    assert_eq!(golden.trim_end(), actual.trim_end());
}

#[test]
fn seeded_behaviors_render_their_golden_frames() {
    assert_golden("golden.txt", GOLDEN, &golden_text(run));
}

#[test]
fn seeded_behaviors_play_their_golden_engine_steps() {
    assert_golden("engine_golden.txt", ENGINE_GOLDEN, &golden_text(engine_run));
}

#[test]
fn every_option_block_renders_unlike_its_base_config() {
    let all = cases();
    let options = all
        .iter()
        .filter(|case| case.detail == Detail::Compact && case.label.contains('='));
    for case in options {
        let base = run(&base_of(case)).hashes;
        assert_ne!(run(case).hashes, base, "{} renders as its base", case.label);
    }
}
