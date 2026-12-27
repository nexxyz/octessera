use super::*;

const INSTRUMENT_TYPES: [&str; 8] = [
    "none",
    "synth",
    "fm",
    "pluck",
    "drum",
    "sampler",
    "midi",
    "midi_drum",
];
const ROUTES: [&str; 5] = ["direct", "fx_bus_1", "fx_bus_2", "fx_bus_3", "fx_bus_4"];
const WAVEFORMS: [&str; 5] = ["sine", "triangle", "saw", "square", "pulse"];
const FILTER_TYPES: [&str; 4] = ["lowpass", "highpass", "bandpass", "notch"];
const VOICE_STEALING_MODES: [&str; 6] = [
    "none",
    "fixed32",
    "fixed64",
    "auto-soft",
    "auto-balanced",
    "auto-hard",
];
const PLAY_MODES: [&str; 12] = [
    "mix",
    "pan",
    "route",
    "tempo",
    "lfo",
    "faders",
    "fx",
    "xy",
    "transpose",
    "rate",
    "trigger-gate",
    "launch",
];

const AUX_PRIORITIES: [&str; 2] = ["manual", "auto"];
const MIDI_SEND_INSTRUMENTS: [&str; 2] = ["midi", "all"];

const SCAN_MODES: [&str; 2] = ["none", "scanning"];
const LINK_ACTIONS: [&str; 3] = ["none", "note_on", "note_off"];
const LINK_MAPPINGS: [&str; 3] = ["activate", "stable", "deactivate"];
const TRIGGER_PROBABILITY_MODES: [&str; 3] = ["zero", "custom", "full"];
const TILE_PROBABILITIES: [&str; 4] = ["zero", "low", "high", "full"];
const SCAN_AXES: [&str; 2] = ["rows", "columns"];
const SCAN_DIRECTIONS: [&str; 3] = ["forward", "reverse", "ping_pong"];
const OUT_OF_RANGE: [&str; 2] = ["clamp", "wrap"];
const ARP_MODES: [&str; 11] = [
    "none",
    "direct",
    "up",
    "down",
    "bounce",
    "outside_in",
    "rotating",
    "random",
    "octave_spread",
    "chord_strike",
    "strum",
];
const LANE_CURVES: [&str; 2] = ["linear", "curve"];
const VALUE_LANES: [(&str, &str); 6] = [
    ("x", "velocity"),
    ("x", "filterCutoff"),
    ("x", "filterResonance"),
    ("y", "velocity"),
    ("y", "filterCutoff"),
    ("y", "filterResonance"),
];

/// The value a layer's Link field takes in one round; `field` shifts sets of equal length apart.
fn link_value(set: &[&'static str], round: usize, layer: usize, field: usize) -> &'static str {
    set[(round + layer + field) % set.len()]
}

/// Every saved Link value of each layer for one round, as (JSON pointer, value).
fn link_values(round: usize, layer: usize) -> Vec<(String, &'static str)> {
    let mut values = vec![
        ("/scanMode".into(), link_value(&SCAN_MODES, round, layer, 0)),
        ("/scanAxis".into(), link_value(&SCAN_AXES, round, layer, 1)),
        (
            "/scanDirection".into(),
            link_value(&SCAN_DIRECTIONS, round, layer / 2, 0),
        ),
        (
            "/triggerProbabilityMode".into(),
            link_value(&TRIGGER_PROBABILITY_MODES, round, layer, 0),
        ),
        (
            "/pitch/outOfRange".into(),
            link_value(&OUT_OF_RANGE, round, layer / 4, 0),
        ),
        ("/arp/mode".into(), link_value(&ARP_MODES, round, layer, 0)),
    ];
    for (mapping, key) in LINK_MAPPINGS.iter().enumerate() {
        values.push((
            format!("/mapping/{key}/action"),
            link_value(&LINK_ACTIONS, round, layer, mapping),
        ));
    }
    for (lane, (axis, key)) in VALUE_LANES.iter().enumerate() {
        values.push((
            format!("/{axis}/{key}/curve"),
            link_value(&LANE_CURVES, round, layer, lane),
        ));
    }
    for tile in 0..64 {
        values.push((
            format!("/triggerProbabilityMap/{tile}"),
            link_value(&TILE_PROBABILITIES, round, layer, tile),
        ));
    }
    values
}

fn note_behavior(index: usize, kind: &str) -> &'static str {
    if index % 2 == 1 && !matches!(kind, "drum" | "midi_drum") {
        "hold"
    } else {
        "oneshot"
    }
}

fn saved_bytes(runner: &NativeRunner) -> (String, String) {
    let documents = split_system_patch_documents(&runner.config_payload()).unwrap();
    (
        serde_json::to_string_pretty(&documents.system).unwrap(),
        serde_json::to_string_pretty(&documents.patch).unwrap(),
    )
}

fn loaded(full: Value) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(full).unwrap();
    runner
}

fn assert_load_save_is_byte_identical(full: Value) -> (String, String) {
    let saved = saved_bytes(&loaded(full));
    let system: Value = serde_json::from_str(&saved.0).unwrap();
    let patch: Value = serde_json::from_str(&saved.1).unwrap();
    let composed = compose_system_patch_documents(&system, &patch).unwrap();
    assert_eq!(saved_bytes(&loaded(composed)), saved);
    saved
}

fn every_enum_fixture(round: usize, voice_stealing: &str, play_mode: &str) -> Value {
    let mut full: Value = crate::desktop_default_config();
    crate::native_runner::typed_slot_documents::fill_type_blocks(&mut full);
    let runtime = &mut full["runtimeConfig"];
    for (index, kind) in INSTRUMENT_TYPES.iter().enumerate() {
        let instrument = &mut runtime["instruments"][index];
        instrument["type"] = json!(kind);
        instrument["noteBehavior"] = json!(note_behavior(index, kind));
        instrument["mixer"]["route"] = json!(ROUTES[(index + round) % ROUTES.len()]);
        instrument["synth"]["osc1"]["waveform"] = json!(WAVEFORMS[index % WAVEFORMS.len()]);
        instrument["synth"]["osc2"]["waveform"] = json!(WAVEFORMS[(index + 2) % WAVEFORMS.len()]);
        instrument["synth"]["filter"]["type"] = json!(FILTER_TYPES[index % FILTER_TYPES.len()]);
        instrument["sample"]["filter"]["type"] =
            json!(FILTER_TYPES[(index + 1) % FILTER_TYPES.len()]);
    }
    for (index, layer) in runtime["layers"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        for (pointer, value) in link_values(round, index) {
            *layer["link"].pointer_mut(&pointer).unwrap() = json!(value);
        }
    }
    runtime["sound"]["voiceStealingMode"] = json!(voice_stealing);
    runtime["playMode"] = json!(play_mode);
    runtime["auxPriority"] = json!(AUX_PRIORITIES[round % AUX_PRIORITIES.len()]);
    runtime["midi"]["sendInstruments"] =
        json!(MIDI_SEND_INSTRUMENTS[round % MIDI_SEND_INSTRUMENTS.len()]);
    full["system"]["playMode"] = json!(play_mode);
    full
}

#[test]
fn shipped_defaults_load_and_save_byte_identically() {
    for source in [crate::desktop_default_config(), crate::pi_default_config()] {
        assert_load_save_is_byte_identical(source);
    }
}

#[test]
fn every_saved_enum_value_loads_and_saves_byte_identically() {
    let rounds = VOICE_STEALING_MODES.len().max(PLAY_MODES.len());
    for round in 0..rounds {
        let voice_stealing = VOICE_STEALING_MODES[round % VOICE_STEALING_MODES.len()];
        let play_mode = PLAY_MODES[round % PLAY_MODES.len()];
        let (system, patch) = assert_load_save_is_byte_identical(every_enum_fixture(
            round,
            voice_stealing,
            play_mode,
        ));
        let system: Value = serde_json::from_str(&system).unwrap();
        let patch: Value = serde_json::from_str(&patch).unwrap();
        let runtime = &patch["runtimeConfig"];
        assert_eq!(
            system["runtimeConfig"]["sound"]["voiceStealingMode"],
            voice_stealing
        );
        assert!(runtime["sound"].get("voiceStealingMode").is_none());
        assert_eq!(runtime["playMode"], play_mode);
        assert!(system["runtimeConfig"].get("playMode").is_none());
        assert_eq!(
            system["runtimeConfig"]["auxPriority"],
            AUX_PRIORITIES[round % AUX_PRIORITIES.len()]
        );
        assert_eq!(
            system["runtimeConfig"]["midi"]["sendInstruments"],
            MIDI_SEND_INSTRUMENTS[round % MIDI_SEND_INSTRUMENTS.len()]
        );
        for (index, layer) in runtime["layers"].as_array().unwrap().iter().enumerate() {
            for (pointer, value) in link_values(round, index) {
                assert_eq!(layer["link"].pointer(&pointer).unwrap(), value, "{pointer}");
            }
        }
        for (index, kind) in INSTRUMENT_TYPES.iter().enumerate() {
            let instrument = &runtime["instruments"][index];
            assert_eq!(instrument["type"], *kind);
            assert_eq!(
                instrument["mixer"]["route"],
                ROUTES[(index + round) % ROUTES.len()]
            );
            assert_eq!(instrument["noteBehavior"], note_behavior(index, kind));
        }
    }
}

/// Every typed instrument value a load reads, set apart per slot, as (JSON pointer, value).
fn typed_instrument_values(index: usize) -> Vec<(String, Value)> {
    let i = index as i64;
    let mut values = vec![
        ("/mixer/volume".into(), json!(30 + i * 9)),
        ("/mixer/pan".into(), json!(i * 4)),
        ("/midi/enabled".into(), json!(index.is_multiple_of(2))),
        ("/midi/channel".into(), json!(i + 3)),
        ("/midi/velocity".into(), json!(60 + i)),
        ("/gateMode".into(), json!(["ms", "note"][index % 2])),
        ("/gateMs".into(), json!(90 + i * 20)),
        (
            "/gateNote".into(),
            json!(crate::timing_units::NOTE_UNIT_OPTIONS[index]),
        ),
        ("/sample/selectedSlot".into(), json!(7 - i)),
        ("/sample/baseVelocity".into(), json!(70 + i)),
        ("/sample/tuneSemis".into(), json!(i - 4)),
        ("/sample/amp/gainPct".into(), json!(55 + i)),
        ("/sample/amp/velocitySensitivityPct".into(), json!(45 + i)),
        (
            "/sample/velocityLevelsEnabled".into(),
            json!(index % 2 == 1),
        ),
        ("/sample/velocityLevels/high".into(), json!(120 - i)),
        ("/sample/velocityLevels/medium".into(), json!(80 - i)),
        ("/sample/velocityLevels/low".into(), json!(40 - i)),
        ("/sample/followPitch".into(), json!(index % 2 == 1)),
        (
            "/sample/followTranspose".into(),
            json!(index.is_multiple_of(3)),
        ),
        (
            "/sample/slots/2/loop".into(),
            json!(crate::native_menu::SAMPLE_LOOP_MODES[index % 3]),
        ),
        ("/sample/slots/2/startPct".into(), json!(5 + i)),
        ("/sample/slots/2/loopStartPct".into(), json!(10 + i)),
        ("/sample/slots/2/loopEndPct".into(), json!(60 + i)),
        (
            "/sample/assignments".into(),
            json!([{
                "x": index, "y": 7 - index, "sampleSlot": index % 4, "level": "low",
                "tuneSemis": -(i + 1), "tuneCents": 12 - i
            }]),
        ),
    ];
    if index == 0 {
        values.push(("/synth/amp/gainPct".into(), json!(64)));
    }
    values
}

/// Every typed Link value and layer build field a load reads, set apart per layer.
fn typed_layer_values(index: usize) -> Vec<(String, Value)> {
    let i = index as i64;
    let slot = if index.is_multiple_of(3) {
        json!("none")
    } else {
        json!(i % 8)
    };
    let unit = ["1/8", "1/16", "1/4"][index % 3];
    let mut values = vec![
        ("/link/scanSections".into(), json!([1, 2, 4, 8][index % 4])),
        ("/link/scanUnit".into(), json!(unit)),
        ("/link/seeded".into(), json!(index.is_multiple_of(2))),
        ("/link/notePreview".into(), json!(index % 2 == 1)),
        (
            "/link/changeAt".into(),
            json!(["bar", "step", "beat"][index % 3]),
        ),
        ("/link/triggerProbabilityLowPct".into(), json!(10 + i)),
        ("/link/triggerProbabilityHighPct".into(), json!(70 + i)),
        ("/link/alwaysNoteOff".into(), json!(index % 3 == 2)),
        ("/link/mapping/activate/slot".into(), slot),
        (
            "/link/delayStamps/0/delay".into(),
            json!(crate::timing_units::LinkDelay::ALL[index % 12].wire_name()),
        ),
        ("/link/delayStamps/2/retriggerCount".into(), json!(i % 3)),
        ("/link/delayStampTiles/9".into(), json!(i % 5)),
        ("/link/pitch/lowestNote".into(), json!(30 + i)),
        ("/link/pitch/highestNote".into(), json!(90 + i)),
        ("/link/pitch/startingNote".into(), json!(50 + i)),
        (
            "/link/pitch/root".into(),
            json!(["C", "F#", "A"][index % 3]),
        ),
        (
            "/link/arp/speed".into(),
            json!(crate::native_runner::ArpSpeed::ALL
                [index % crate::native_runner::ArpSpeed::ALL.len()]
            .wire_name()),
        ),
        (
            "/link/arp/timing".into(),
            json!(crate::native_runner::ArpTiming::ALL[index % 2].wire_name()),
        ),
        ("/link/arp/gatePct".into(), json!(40 + i)),
        ("/link/arp/octaveSpread".into(), json!(i % 4)),
        ("/link/pitch/xSteps".into(), json!(i - 4)),
        (
            "/link/scanMapping".into(),
            json!(["continue", "repeat"][index % 2]),
        ),
        ("/link/y/velocity/enabled".into(), json!(index % 2 == 1)),
        ("/link/y/velocity/from".into(), json!(5 + i)),
        ("/link/y/velocity/to".into(), json!(100 + i)),
        ("/link/y/velocity/gridOffset".into(), json!(i - 3)),
        ("/build/seeded".into(), json!(index % 2 == 1)),
    ];
    if index < 6 {
        values.push(("/build/stepRate".into(), json!(unit)));
    }
    values
}

#[test]
fn typed_instrument_and_layer_values_load_and_save_byte_identically() {
    let mut full: Value = crate::desktop_default_config();
    let runtime = &mut full["runtimeConfig"];
    for index in 0..INSTRUMENT_COUNT {
        for (pointer, value) in typed_instrument_values(index) {
            *runtime["instruments"][index].pointer_mut(&pointer).unwrap() = value;
        }
    }
    for index in 0..LAYER_COUNT {
        for (pointer, value) in typed_layer_values(index) {
            let layer = &mut runtime["layers"][index];
            *pointer
                .split('/')
                .skip(1)
                .fold(layer, |value, key| match key.parse::<usize>() {
                    Ok(index) if value.is_array() => &mut value[index],
                    _ => &mut value[key],
                }) = value;
        }
    }
    let (_, patch) = assert_load_save_is_byte_identical(full);
    let patch = crate::native_runner::with_added_keys(&serde_json::from_str(&patch).unwrap());
    let runtime = &patch["runtimeConfig"];
    for index in 0..INSTRUMENT_COUNT {
        for (pointer, value) in typed_instrument_values(index) {
            let saved = runtime["instruments"][index].pointer(&pointer);
            assert_eq!(saved, Some(&value), "instrument {index} {pointer}");
        }
    }
    for index in 0..LAYER_COUNT {
        for (pointer, value) in typed_layer_values(index) {
            let saved = runtime["layers"][index].pointer(&pointer);
            assert_eq!(saved, Some(&value), "layer {index} {pointer}");
        }
    }
}
