use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};
use crate::native_runner::lane_sources::LaneKind;
use crate::native_runner::NoteMode;

pub(super) fn editable_keys(node: &NativeMenuItem, out: &mut Vec<String>) {
    if let (
        Some(key),
        NativeMenuValue::Number { .. }
        | NativeMenuValue::Enum { .. }
        | NativeMenuValue::Bool { .. },
    ) = (&node.key, &node.value)
    {
        out.push(key.clone());
    }
    for child in &node.children {
        editable_keys(child, out);
    }
}

fn edit_with_encoder(runner: &mut NativeRunner, key: &str) {
    assert!(runner.menu.focus_item_key(key), "{key} is not in the menu");
    for input in [
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        json!({ "type": "encoder_press", "id": "main" }),
    ] {
        runner
            .send(HostMessage::DeviceInput {
                input,
                request_snapshot: None,
            })
            .unwrap_or_else(|error| panic!("{key}: {error}"));
    }
}

pub(super) fn configured_runner(
    config: &NativeRunnerConfig,
    configure: &dyn Fn(&mut NativeRunner),
) -> NativeRunner {
    let mut runner = NativeRunner::new_with_unbuilt_menu(config.clone()).unwrap();
    configure(&mut runner);
    runner.finish_startup_load();
    runner
}

fn rejected_edits(
    configure: &dyn Fn(&mut NativeRunner),
    seen: &mut std::collections::BTreeSet<String>,
) -> Vec<String> {
    let config = NativeRunnerConfig::default();
    let runner = configured_runner(&config, configure);
    let mut keys = Vec::new();
    editable_keys(&runner.menu.root, &mut keys);
    keys.retain(|key| seen.insert(key.clone()));
    let mut rejected = Vec::new();
    for key in &keys {
        let mut runner = configured_runner(&config, configure);
        for delta in [1, -1] {
            if !runner.menu.focus_item_key(key) || !runner.menu.turn_key(key, delta) {
                continue;
            }
            if let Err(error) = runner.apply_or_schedule_menu_key(key) {
                rejected.push(format!("{key} {delta:+}: {error}"));
            }
            for command in runner.outbox.drain_audio_commands() {
                if let Err(error) = crate::protocol::validate_audio_command(&command) {
                    rejected.push(format!("{key} {delta:+}: the Pi would drop it: {error:?}"));
                }
            }
        }
    }
    rejected
}

type EditContext = Box<dyn Fn(&mut NativeRunner)>;

/// Every modulation source bound to I1 Volume, so its Invert and Enabled rows can turn on.
fn bind_every_source(runner: &mut NativeRunner) {
    for layer in &mut runner.layers {
        let mods = &mut layer.param_mods;
        for source in ModulationAxis::ALL {
            mods.slots_mut(source).fill(Some(volume_binding()));
        }
    }
    for mapping in &mut runner.midi_cc_mappings {
        mapping.target = Some(volume_binding());
    }
    for lfo in &mut runner.link_lfos {
        lfo.target = Some(volume_binding());
    }
    for sides in &mut runner.faders.sliders {
        sides.fill(Some(volume_binding()));
    }
}

/// Layer 1 scanning with every modulation source bound, then each instrument kind on I1, then
/// each FX type in Bus 1 slot 1 and, for the master's types, in master slot 1: together they
/// show every editable row.
pub(super) fn edit_contexts() -> Vec<EditContext> {
    let mut contexts: Vec<EditContext> = vec![Box::new(|runner| {
        runner.layers[0].link.scan_mode = ScanMode::Scanning;
        bind_every_source(runner);
    })];
    for kind in ["fm", "pluck", "drum", "sampler", "midi", "midi_drum"] {
        contexts.push(Box::new(move |runner| {
            runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
        }));
    }
    for fx in [
        "tremolo",
        "delay",
        "vibrato",
        "chorus",
        "flanger",
        "filter_lfo",
        "wah",
        "vinyl",
        "eq",
        "compressor",
        "reverb",
        "glitch",
        "auto_pan",
        "duck",
        "gate",
        "filter_follow",
        "vocoder",
        "saturator",
        "distortion",
        "bitcrusher",
    ] {
        contexts.push(Box::new(move |runner| {
            let mut deltas = std::collections::BTreeMap::new();
            runner.apply_param_binding_value("mixer.buses.0.slot1.type", json!(fx), &mut deltas);
            if ["vinyl", "eq", "compressor", "saturator", "distortion"].contains(&fx) {
                runner.apply_param_binding_value(
                    "mixer.master.slots.0.type",
                    json!(fx),
                    &mut deltas,
                );
            }
        }));
    }
    contexts
}

#[test]
fn every_editable_menu_row_is_accepted_by_the_edit_dispatch() {
    let mut seen = std::collections::BTreeSet::new();
    let mut rejected = Vec::new();
    for configure in edit_contexts() {
        rejected.extend(rejected_edits(&*configure, &mut seen));
    }
    assert!(seen.len() > 100, "{} keys", seen.len());
    assert!(rejected.is_empty(), "{rejected:#?}");
}

#[test]
fn auto_label_rows_rename_instruments_and_buses_from_the_encoder() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].name = "manual inst".into();
    runner.instruments[0].auto_name = false;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].name = "manual bus".into();
    runner.fx_buses[0].auto_name = false;
    runner.rebuild_menu();

    edit_with_encoder(&mut runner, "instruments.0.autoName");
    edit_with_encoder(&mut runner, "mixer.buses.0.autoName");

    assert!(runner.instruments[0].auto_name);
    assert_eq!(runner.instruments[0].name, "Synth");
    assert_eq!(
        runner.menu.value_for_key("instruments.0.name").as_deref(),
        Some("Synth")
    );
    assert!(runner.fx_buses[0].auto_name);
    assert_eq!(runner.fx_buses[0].name, "Delay");
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["instruments"][0]["autoName"],
        true
    );
}

#[test]
fn link_axis_invert_and_recording_max_time_apply_from_the_encoder() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(NativeParamBinding {
        key: "instruments.0.mixer.volume".into(),
        label: None,
        kind: "number".into(),
        min: Some(0),
        max: Some(100),
        step: Some(1),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    });
    runner.rebuild_menu();
    let max_minutes = runner.audio_io.recording_max_minutes;

    edit_with_encoder(&mut runner, "layers.0.paramMods.x.0.invert");
    edit_with_encoder(&mut runner, "recording.maxMinutes");

    assert!(
        runner.layers[0].param_mods.slots(ModulationAxis::X)[0]
            .as_ref()
            .unwrap()
            .invert
    );
    assert!(runner.audio_io.recording_max_minutes > max_minutes);
    assert_eq!(
        runner.menu.number_for_key("recording.maxMinutes"),
        Some(i32::from(runner.audio_io.recording_max_minutes))
    );
}

#[test]
fn an_lfo_without_a_target_stays_off_and_its_row_says_so() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    edit_with_encoder(&mut runner, "linkLfos.0.enabled");
    assert!(!runner.link_lfos[0].enabled);
    assert_eq!(
        runner.menu.value_for_key("linkLfos.0.enabled").as_deref(),
        Some("false")
    );
}

#[test]
fn a_link_axis_invert_without_a_target_stays_off_and_its_row_says_so() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = None;
    runner.rebuild_menu();
    edit_with_encoder(&mut runner, "layers.0.paramMods.x.0.invert");
    assert!(runner.layers[0].param_mods.slots(ModulationAxis::X)[0].is_none());
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.0.paramMods.x.0.invert")
            .as_deref(),
        Some("false")
    );
}

#[test]
fn an_edit_applies_its_own_row_and_no_neighbor() {
    for (edited, neighbor) in [
        (
            "instruments.0.synth.osc1.waveform",
            "instruments.0.synth.osc2.waveform",
        ),
        (
            "instruments.0.synth.filter.type",
            "instruments.0.synth.osc1.octave",
        ),
        (
            "instruments.0.synth.osc1.octave",
            "instruments.0.synth.filter.type",
        ),
        ("instruments.1.midi.velocity", "instruments.1.midi.channel"),
        ("instruments.1.midi.channel", "instruments.1.midi.velocity"),
        ("layers.0.link.scanUnit", "layers.0.link.scanAxis"),
        ("layers.1.link.pitch.lowestNote", "layers.1.link.pitch.root"),
        ("layers.0.link.pitch.tile.note", "layers.0.link.pitch.mode"),
        ("layers.0.link.arp.speed", "layers.0.link.arp.gatePct"),
        (
            "layers.0.link.x.velocity.from",
            "layers.0.link.x.velocity.to",
        ),
        (
            "layers.0.link.delayStamps.0.delay",
            "layers.0.link.delayStamps.1.delay",
        ),
    ] {
        let mut runner = runner_with_neighbor_rows();
        let mut alone = runner_with_neighbor_rows();
        let before = settings(&alone);
        assert!(runner.menu.focus_item_key(neighbor), "{neighbor}");
        let shown = runner.menu.value_for_key(neighbor);
        let number = runner.menu.number_for_key(neighbor);
        for delta in [1, -1] {
            runner.menu.turn_key(neighbor, delta);
            if (
                runner.menu.value_for_key(neighbor),
                runner.menu.number_for_key(neighbor),
            ) != (shown.clone(), number)
            {
                break;
            }
        }
        for runner in [&mut runner, &mut alone] {
            for delta in [1, -1] {
                if settings(runner) == before {
                    runner.test_turn_menu_key(edited, delta);
                }
            }
        }

        assert_ne!(settings(&alone), before, "{edited} changes nothing");
        assert_eq!(
            settings(&runner),
            settings(&alone),
            "{edited} took {neighbor}"
        );
        assert_ne!(
            (
                runner.menu.value_for_key(neighbor),
                runner.menu.number_for_key(neighbor)
            ),
            (shown, number),
            "{neighbor} was not turned"
        );
    }
}

fn runner_with_neighbor_rows() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[1].kind = InstrumentType::Midi;
    let link = &mut runner.layers[0].link;
    link.note_stamps.mode = NoteMode::Stamp;
    link.scan_mode = ScanMode::Scanning;
    link.arp.mode = ArpMode::Up;
    link.lane_mut(ModulationAxis::X, LaneKind::Velocity).enabled = true;
    runner.rebuild_menu();
    runner
}

fn settings(runner: &NativeRunner) -> Value {
    runner.config_payload()["runtimeConfig"].clone()
}
