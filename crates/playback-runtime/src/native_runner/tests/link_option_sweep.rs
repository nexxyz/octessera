use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};
use crate::native_runner::link_arp_pattern::PatternStep;
use crate::native_runner::note_stamps::NoteStamp;
use crate::native_runner::StampLevel;
use crate::native_runner::StepVariant::{Flat, FlatOctave, Note, Octave};

const PULSES: u32 = 480;
const PREFIX: &str = "layers.0.link.";

/// The setup an option needs before it can change anything, so each sweep compares like with
/// like: scan rows sweep on a scanning layer, arp rows with the arp on, Custom's Degrees,
/// Direction and Length on a Custom arp with a rest among its steps, lane rows with their lane on, probability
/// rows on a custom map, Delay Stamp rows with every stamp painted and repeating
/// once, note stamp rows in Stamp mode with three tiles in four stamped High, Medium or Low, and
/// every other row on an event layer whose Hold trigger plays and whose notes outlast a
/// step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Context {
    Events,
    Probability,
    Scan,
    RowScan,
    Lanes,
    Arp,
    CustomArp,
    Stamps,
    NoteStamps,
}

const CONTEXTS: [Context; 9] = [
    Context::Events,
    Context::Probability,
    Context::Scan,
    Context::RowScan,
    Context::Lanes,
    Context::Arp,
    Context::CustomArp,
    Context::Stamps,
    Context::NoteStamps,
];

fn context_for(key: &str) -> Context {
    let field = &key[PREFIX.len()..];
    if ["arp.degrees", "arp.direction", "arp.length"].contains(&field) {
        Context::CustomArp
    } else if field.starts_with("arp.") && field != "arp.mode" {
        Context::Arp
    } else if field == "pitch.xRestartEachSection" {
        Context::RowScan
    } else if field.starts_with("delayStamps.") {
        Context::Stamps
    } else if field.starts_with("pitch.tile.") || field.starts_with("pitch.velocityLevels.") {
        Context::NoteStamps
    } else if field.starts_with("triggerProbability") || field == "seeded" {
        Context::Probability
    } else if field.starts_with("scan") || field.ends_with("RestartEachSection") {
        Context::Scan
    } else if [
        ".velocity.",
        ".filterCutoff.",
        ".filterResonance.",
        ".bend.",
    ]
    .iter()
    .any(|lane| field.contains(lane))
        && !field.ends_with(".enabled")
    {
        Context::Lanes
    } else {
        Context::Events
    }
}

fn set(runner: &mut NativeRunner, key: &str, value: &SweepValue) {
    let changed = match value {
        SweepValue::Number(value) => runner.menu.set_number_value_for_key(key, *value),
        SweepValue::Enum(value) => runner.menu.set_enum_value_for_key(key, value),
        SweepValue::Bool(value) => runner.menu.set_bool_value_for_key(key, *value),
    };
    if changed {
        runner.apply_or_schedule_menu_key(key).unwrap();
    }
}

fn runner_in(context: Context) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    for (x, y) in [
        (1, 2),
        (2, 1),
        (0, 0),
        (1, 0),
        (2, 0),
        (5, 2),
        (5, 1),
        (5, 0),
    ] {
        grid_tap(&mut runner, x, y);
    }
    let link = |field: &str| format!("{PREFIX}{field}");
    // The Off rows end notes only on an instrument whose Note Off cuts.
    set(&mut runner, "instruments.0.noteOff", &enumerated("cut"));
    set(&mut runner, &link("pitch.xSteps"), &SweepValue::Number(1));
    set(&mut runner, &link("pitch.outOfRange"), &enumerated("wrap"));
    set(
        &mut runner,
        &link("mapping.stable.action"),
        &enumerated("note_on"),
    );
    match context {
        // Notes outlast a step, so an Off a step or more later still cuts them; an Intensity
        // Offset moves Life's constant intensity off the base velocity, so its Velocity lane
        // plays something of its own.
        Context::Events => {
            set(
                &mut runner,
                "instruments.0.gateMs",
                &SweepValue::Number(500),
            );
            set(
                &mut runner,
                &link("intensity.offset"),
                &SweepValue::Number(-20),
            );
        }
        Context::Probability => {
            set(
                &mut runner,
                &link("triggerProbabilityMode"),
                &enumerated("custom"),
            );
            for (index, tile) in runner.layers[0]
                .trigger_probability_map
                .iter_mut()
                .enumerate()
            {
                *tile = [TileProbability::Low, TileProbability::High][index % 2];
            }
        }
        Context::Scan | Context::RowScan => {
            set(&mut runner, &link("scanMode"), &enumerated("scanning"));
            set(&mut runner, &link("scanSections"), &enumerated("2"));
            set(
                &mut runner,
                &link("mapping.stable.action"),
                &enumerated("note_on"),
            );
            if context == Context::RowScan {
                set(&mut runner, &link("scanAxis"), &enumerated("rows"));
            }
        }
        Context::Lanes => {
            for lane in ["velocity", "filterCutoff", "filterResonance", "bend"] {
                for axis in ["x", "y", "intensity"] {
                    set(
                        &mut runner,
                        &link(&format!("{axis}.{lane}.enabled")),
                        &SweepValue::Bool(true),
                    );
                }
            }
        }
        // A Hold Trig presses every lit tile again at each step, which starts its run over, so
        // the runs go round only with it off.
        Context::Arp => {
            set(&mut runner, &link("arp.mode"), &enumerated("octave_spread"));
            // A Speed off the layer's step grid, so Free plays where Synced does not.
            set(&mut runner, &link("arp.speed"), &enumerated("1/8T"));
            set(
                &mut runner,
                &link("mapping.stable.action"),
                &enumerated("none"),
            );
        }
        Context::CustomArp => {
            set(&mut runner, &link("arp.mode"), &enumerated("custom"));
            set(
                &mut runner,
                &link("mapping.stable.action"),
                &enumerated("none"),
            );
            let variants = [Note, Octave, Flat, FlatOctave];
            let pattern = &mut runner.layers[0].link.arp.pattern;
            for (step, played) in pattern.steps.iter_mut().enumerate() {
                *played = (step != 5).then(|| PatternStep {
                    degree: [3, 1, 6, 2, 8, 7, 4, 5][step],
                    variant: variants[step % 4],
                });
            }
        }
        Context::Stamps => {
            let link = &mut runner.layers[0].link;
            for stamp in 1..=4 {
                link.set_stamp(stamp, "0", 1);
            }
            for (index, tile) in link.delay_stamp_tiles.iter_mut().enumerate() {
                *tile = (index % 4) as u8 + 1;
            }
            runner.rebuild_menu();
        }
        Context::NoteStamps => {
            set(&mut runner, &link("pitch.mode"), &enumerated("stamp"));
            let levels = [StampLevel::High, StampLevel::Medium, StampLevel::Low];
            let stamps = &mut runner.layers[0].link.note_stamps;
            for (index, tile) in stamps.tiles.iter_mut().enumerate() {
                *tile = levels.get(index % 4).map(|level| NoteStamp {
                    note: 40 + (index % 12) as u8,
                    level: *level,
                });
            }
            runner.refresh_active_mapping_config();
        }
    }
    runner
}

fn enumerated(value: &str) -> SweepValue {
    SweepValue::Enum(value.into())
}

#[derive(Clone, Debug, PartialEq)]
enum SweepValue {
    Number(i32),
    Enum(String),
    Bool(bool),
}

/// The values a row is tried at and the value it starts from: numbers at both ends, every enum
/// option, and a flipped bool.
fn sweep_values(item: &NativeMenuItem) -> Option<(Vec<SweepValue>, SweepValue)> {
    match &item.value {
        NativeMenuValue::Number {
            value, min, max, ..
        } => Some((
            vec![SweepValue::Number(*min), SweepValue::Number(*max)],
            SweepValue::Number(*value),
        )),
        NativeMenuValue::Enum { options, selected } if options.len() > 1 => Some((
            options.iter().cloned().map(SweepValue::Enum).collect(),
            SweepValue::Enum(options[*selected].clone()),
        )),
        NativeMenuValue::Bool { value } => {
            Some((vec![SweepValue::Bool(!value)], SweepValue::Bool(*value)))
        }
        _ => None,
    }
}

/// The Link rows with a value, once per key: leaves, and parents such as `Set` whose folders pick
/// the parent's value.
fn link_rows(item: &NativeMenuItem, out: &mut Vec<NativeMenuItem>) {
    if item
        .key
        .as_deref()
        .is_some_and(|key| key.starts_with(PREFIX))
        && (item.children.is_empty() || matches!(item.value, NativeMenuValue::Enum { .. }))
        && !out.iter().any(|row| row.key == item.key)
    {
        out.push(item.clone());
    }
    for child in &item.children {
        link_rows(child, out);
    }
}

/// Every note, tile hit and CC the layer plays over `PULSES` pulses, one line per sounding pulse.
fn played(mut runner: NativeRunner) -> Vec<String> {
    runner.transport.transport = RuntimeTransportState::Playing;
    (1..=PULSES)
        .filter_map(|pulse| {
            let messages = internal_pulses(&mut runner, 1);
            let events = routed_events(&messages, false);
            (!events.is_empty()).then(|| format!("{pulse} {events:?}"))
        })
        .collect()
}

fn note_ons(played: &[String]) -> usize {
    played
        .iter()
        .map(|step| step.matches("NoteOn").count())
        .sum()
}

/// The rows whose minimum, default and maximum all play exactly what the default plays.
fn dead_rows(context: Context) -> Vec<String> {
    let base = runner_in(context);
    let steps = PULSES / base.step_pulses_for_layer(0);
    let mut rows = Vec::new();
    link_rows(&base.menu.root, &mut rows);
    let baseline = played(runner_in(context));
    assert!(note_ons(&baseline) > 0, "{context:?} plays nothing");
    assert!(
        note_ons(&baseline) < steps as usize * GRID_WIDTH * GRID_HEIGHT,
        "{context:?} plays every tile on every step"
    );
    let mut dead = Vec::new();
    for row in rows {
        let key = row.key.clone().unwrap();
        // Note Preview and Live Inst act on live presses only, and the tile sequence is pressed
        // before it plays; Tile Note and Tile Level only pick what Assign stamps next.
        if context_for(&key) != context
            || key == format!("{PREFIX}notePreview")
            || key == format!("{PREFIX}liveInst")
            || key.starts_with(&format!("{PREFIX}pitch.tile."))
        {
            continue;
        }
        let Some((values, start)) = sweep_values(&row) else {
            continue;
        };
        for value in values.iter().filter(|value| **value != start) {
            let mut runner = runner_in(context);
            set(&mut runner, &key, value);
            if played(runner) == baseline {
                dead.push(format!("{key} = {value:?}"));
            }
        }
    }
    dead
}

fn assert_every_row_changes_what_plays(context: Context) {
    let dead = dead_rows(context);
    assert!(dead.is_empty(), "{context:?}: {dead:#?}");
}

fn saved_keys(prefix: &str, value: &Value, out: &mut std::collections::BTreeSet<String>) {
    match value {
        Value::Object(fields) => {
            for (field, value) in fields {
                saved_keys(&format!("{prefix}{field}."), value, out);
            }
        }
        Value::Array(items) if items.iter().all(Value::is_object) => {
            for (index, item) in items.iter().enumerate() {
                saved_keys(&format!("{prefix}{index}."), item, out);
            }
        }
        _ => {
            out.insert(prefix.trim_end_matches('.').to_string());
        }
    }
}

#[test]
pub(crate) fn every_saved_link_key_is_swept_in_some_context() {
    let runner = runner_in(Context::Events);
    let mut unswept = std::collections::BTreeSet::new();
    saved_keys(
        PREFIX,
        &crate::native_runner::link_payload::link_layer_payload(
            &runner.layers[0].link,
            &runner.layers[0].trigger_probability_map,
        ),
        &mut unswept,
    );
    // The painted grids are not rows; the Probability, CustomArp, Stamps and NoteStamps
    // contexts paint them. The Tile Note and Level Assign stamps save as `tileStamp` and play
    // nothing.
    unswept.retain(|key| !key.starts_with(&format!("{PREFIX}arp.customSteps.")));
    unswept.remove(&format!("{PREFIX}triggerProbabilityMap"));
    unswept.remove(&format!("{PREFIX}delayStampTiles"));
    unswept.remove(&format!("{PREFIX}pitch.noteStamps"));
    unswept.remove(&format!("{PREFIX}pitch.tileStamp.note"));
    unswept.remove(&format!("{PREFIX}pitch.tileStamp.level"));
    for context in CONTEXTS {
        let mut rows = Vec::new();
        link_rows(&runner_in(context).menu.root, &mut rows);
        for row in rows {
            let key = row.key.clone().unwrap();
            if context_for(&key) == context && sweep_values(&row).is_some() {
                unswept.remove(&key);
            }
        }
    }
    assert!(unswept.is_empty(), "{unswept:#?}");
}

#[test]
pub(crate) fn every_event_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::Events);
}

#[test]
pub(crate) fn every_note_stamp_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::NoteStamps);
}

#[test]
pub(crate) fn every_probability_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::Probability);
}

#[test]
pub(crate) fn every_scan_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::Scan);
}

#[test]
pub(crate) fn every_row_scan_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::RowScan);
}

#[test]
pub(crate) fn every_lane_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::Lanes);
}

#[test]
pub(crate) fn every_arp_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::Arp);
}

#[test]
pub(crate) fn every_delay_stamp_row_changes_what_a_fixed_tile_sequence_plays() {
    assert_every_row_changes_what_plays(Context::Stamps);
}
