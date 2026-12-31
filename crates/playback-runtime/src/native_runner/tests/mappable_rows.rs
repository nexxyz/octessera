//! Rows a mapping may take because they shape the music: the shared picker offers each, a CC
//! mapped through it moves the row to both ends of its range, a bound Aux turn steps it, and a
//! patch saved with it bound loads back.

use super::super::toast::text::fitted_turn_toast;
use super::in_place_menu_actions::press_key;
use super::tempo_modulation::{midi_runner, send_cc};
use super::*;
use crate::native_menu::NativeMenuValue;

/// A mappable row: its picker key, the menu row an Aux binds it from, and the patch it needs.
pub(super) struct MappableRow {
    pub(super) key: &'static str,
    pub(super) row: &'static str,
    pub(super) setup: fn(&mut NativeRunner),
}

pub(super) const fn plain(key: &'static str) -> MappableRow {
    MappableRow {
        key,
        row: key,
        setup: |_| {},
    }
}

const BUILD_ROWS: [MappableRow; 3] = [
    MappableRow {
        key: "layers.0.algorithmStep",
        row: "algorithmStep",
        setup: |_| {},
    },
    MappableRow {
        key: "layers.0.build.listenTo",
        row: "layers.0.build.listenTo",
        setup: |runner| runner.select_layer_behavior(0, "spectrum").unwrap(),
    },
    plain("randomSeed"),
];

const LINK_ROWS: [MappableRow; 9] = [
    plain("instruments.0.velocityCurve"),
    MappableRow {
        key: "linkLfos.0.enabled",
        row: "linkLfos.0.enabled",
        setup: |runner| runner.link_lfos[0].target = Some(volume_binding()),
    },
    plain("linkLfos.0.period"),
    plain("linkLfos.0.depthPct"),
    MappableRow {
        key: "midiCc.1.invert",
        row: "midiCc.1.invert",
        setup: |runner| runner.midi_cc_mappings[1].target = Some(volume_binding()),
    },
    MappableRow {
        key: "layers.0.paramMods.x.0.invert",
        row: "layers.0.paramMods.x.0.invert",
        setup: |runner| {
            runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(volume_binding())
        },
    },
    MappableRow {
        key: "layers.0.link.arp.degrees",
        row: "layers.0.link.arp.degrees",
        setup: custom_arp,
    },
    MappableRow {
        key: "layers.0.link.arp.direction",
        row: "layers.0.link.arp.direction",
        setup: custom_arp,
    },
    MappableRow {
        key: "layers.0.link.arp.length",
        row: "layers.0.link.arp.length",
        setup: custom_arp,
    },
];

/// Layer 1's Arp in Custom, which shows its Pattern rows.
fn custom_arp(runner: &mut NativeRunner) {
    runner.layers[0].link.arp.mode = ArpMode::Custom;
}

const PLAY_ROWS: [MappableRow; 8] = [
    MappableRow {
        key: "play.faders.1.invert",
        row: "play.faders.1.invert",
        setup: |runner| runner.faders.sliders[1][0] = Some(volume_binding()),
    },
    MappableRow {
        key: "play.faders.1.shiftInvert",
        row: "play.faders.1.shiftInvert",
        setup: |runner| runner.faders.sliders[1][1] = Some(volume_binding()),
    },
    plain("play.xy.invertX"),
    plain("play.xy.invertY"),
    plain("play.xy.smoothingMs"),
    plain("play.xy.release"),
    plain("play.transpose.bendGlideMs"),
    plain("play.launch.launchAt"),
];

pub(super) fn row_value(runner: &NativeRunner, key: &str) -> String {
    runner
        .menu
        .number_for_key(key)
        .map(|value| value.to_string())
        .or_else(|| runner.menu.value_for_key(key))
        .unwrap_or_else(|| panic!("no row {key}"))
}

/// The values a row shows at the bottom and the top of its range.
pub(super) fn row_ends(runner: &NativeRunner, key: &str) -> [String; 2] {
    match runner.menu.item_for_key(key).map(|item| item.value) {
        Some(NativeMenuValue::Number { min, max, .. }) => [min.to_string(), max.to_string()],
        Some(NativeMenuValue::Enum { options, .. }) => [
            options.first().cloned().unwrap(),
            options.last().cloned().unwrap(),
        ],
        Some(NativeMenuValue::Bool { .. }) => ["false".into(), "true".into()],
        other => panic!("{key} is not a value row: {other:?}"),
    }
}

fn mapped_runner(row: &MappableRow) -> NativeRunner {
    let mut runner = midi_runner();
    (row.setup)(&mut runner);
    runner.rebuild_menu();
    super::rows_in_effect::bring_into_effect(&mut runner, row.row);
    runner
}

/// A CC mapped through the picker moves the row to both ends, and the patch reloads the mapping.
pub(super) fn assert_cc_moves_row_to_both_ends(row: &MappableRow) {
    let mut runner = mapped_runner(row);
    let ends = row_ends(&runner, row.row);
    press_key(&mut runner, &format!("midiCc.0.target.{}", row.key));
    let bound = |runner: &NativeRunner| {
        runner.midi_cc_mappings[0]
            .target
            .as_ref()
            .map(|binding| binding.key.clone())
    };
    assert_eq!(bound(&runner).as_deref(), Some(row.key));
    runner.midi_cc_mappings[0].cc = 1;
    for (value, end) in [(127, &ends[1]), (0, &ends[0]), (127, &ends[1])] {
        send_cc(&mut runner, 1, value);
        runner.rebuild_menu();
        assert_eq!(
            &row_value(&runner, row.row),
            end,
            "{} at CC {value}",
            row.key
        );
    }

    let documents = split_system_patch_documents(&runner.config_payload()).unwrap();
    let mut reloaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    reloaded
        .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
            payload: Some(documents.patch),
        })
        .unwrap();
    assert_eq!(
        bound(&reloaded).as_deref(),
        Some(row.key),
        "{} reloads",
        row.key
    );
}

/// Fn + Aux binds the row, and the bound turn steps it to both ends with a toast naming it.
pub(super) fn assert_aux_turn_steps_row(row: &MappableRow) {
    let mut runner = mapped_runner(row);
    let ends = row_ends(&runner, row.row);
    assert!(runner.menu.focus_item_key(row.row), "{}", row.row);
    let label = runner.menu.item_for_key(row.row).unwrap().label;
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some(row.key)
    );
    for (delta, end) in [(-1, &ends[0]), (1, &ends[1])] {
        for _ in 0..200 {
            if &row_value(&runner, row.row) == end {
                break;
            }
            device_input(
                &mut runner,
                json!({ "type": "encoder_turn", "id": "aux1", "delta": delta * 100 }),
            );
        }
        let toast = runner.display.toast.as_ref().unwrap().message.clone();
        runner.rebuild_menu();
        assert_eq!(
            &row_value(&runner, row.row),
            end,
            "{} turned {delta}",
            row.key
        );
        let target = runner.aux_key_label_with_target(row.key);
        assert!(target.contains(&label), "{}: {target}", row.key);
        match toast.rsplit_once(": ") {
            Some((_, value)) if !toast.starts_with("Trn-") => assert!(
                shown_for_a_value_this_wide_or_wider(&format!("{target}: "), value, &toast),
                "{}: {toast}",
                row.key
            ),
            _ => assert!(toast.contains(&target), "{}: {toast}", row.key),
        }
    }
}

/// A held turn toast keeps the head an earlier, wider value shortened it to.
fn shown_for_a_value_this_wide_or_wider(head: &str, value: &str, toast: &str) -> bool {
    (value.chars().count()..=17).any(|width| {
        let fitted = fitted_turn_toast(head, &"0".repeat(width));
        format!("{}{value}", &fitted[..fitted.len() - width]) == toast
    })
}

#[test]
fn build_step_rate_listen_to_and_seed_follow_cc_and_aux_turns() {
    for row in &BUILD_ROWS {
        assert_cc_moves_row_to_both_ends(row);
        assert_aux_turn_steps_row(row);
    }
}

#[test]
fn a_seed_change_from_a_mapping_moves_the_seeded_layers_streams() {
    let mut runner = midi_runner();
    runner.layers[0].seeded = true;
    runner.sync_layer_random_seeds();
    let before = runner.layer_random_seed(0);
    let mut deltas = std::collections::BTreeMap::new();
    assert!(runner.apply_param_binding_value("randomSeed", json!(42), &mut deltas));
    assert_eq!(runner.random_seed, 42);
    assert_ne!(runner.layer_random_seed(0), before);
}

#[test]
fn link_vel_curve_lfo_settings_mapping_inverts_and_arp_pattern_follow_cc_and_aux_turns() {
    for row in &LINK_ROWS {
        assert_cc_moves_row_to_both_ends(row);
        assert_aux_turn_steps_row(row);
    }
    let runner = midi_runner();
    for (key, toast) in [
        ("layers.0.paramMods.x.0.invert", "L1 X Slot 1 Invert"),
        ("layers.2.paramMods.y.1.invert", "L3 Y Slot 2 Invert"),
        ("linkLfos.3.depthPct", "LFO4 Depth"),
    ] {
        assert_eq!(runner.aux_key_label_with_target(key), toast);
    }
}

#[test]
fn a_mapping_never_offers_or_takes_its_own_invert() {
    let mut runner = midi_runner();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(volume_binding());
    runner.rebuild_menu();
    let offers = |runner: &NativeRunner, target: &str, key: &str| {
        let mut offered = Vec::new();
        offered_bindings(&runner.menu.item_for_key(target).unwrap(), &mut offered);
        offered.iter().any(|binding| binding.key == key)
    };
    assert!(!offers(&runner, "midiCc.0.target", "midiCc.0.invert"));
    assert!(offers(&runner, "midiCc.0.target", "midiCc.1.invert"));
    assert!(!offers(
        &runner,
        "param:0:x:0",
        "layers.0.paramMods.x.0.invert"
    ));
    assert!(offers(
        &runner,
        "param:0:x:0",
        "layers.0.paramMods.x.1.invert"
    ));
    assert!(!offers(&runner, "xy:x", "play.xy.invertY"));
    assert!(offers(&runner, "midiCc.0.target", "play.xy.invertY"));
    assert!(!offers(
        &runner,
        "play.faders.2.target",
        "play.faders.2.shiftInvert"
    ));
    assert!(offers(
        &runner,
        "play.faders.2.target",
        "play.faders.3.invert"
    ));
    for target in ["linkLfos.0.target", "linkLfos.1.target"] {
        assert!(!offers(&runner, target, "linkLfos.0.depthPct"));
        assert!(!offers(&runner, target, "midiCc.0.invert"));
    }

    let own = crate::native_menu::NativeParamBinding {
        key: "midiCc.0.invert".into(),
        label: None,
        kind: "bool".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    };
    runner
        .execute_menu_action(NativeMenuAction::SetParamBinding {
            target: "midiCc.0.target".into(),
            binding: own,
        })
        .unwrap();
    assert!(runner.midi_cc_mappings[0].target.is_none());
}

/// Shift + a grid tile assigns the row under the cursor to an X/Y slot; a slot's own Invert
/// is refused there as in the picker, while another slot's Invert is taken.
#[test]
fn a_grid_press_never_assigns_a_slot_its_own_invert() {
    let mut runner = midi_runner();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(volume_binding());
    runner.rebuild_menu();
    let shift_press = |runner: &mut NativeRunner, x: usize, y: usize| {
        device_input(runner, json!({ "type": "button_shift", "pressed": true }));
        grid_tap(runner, x, y);
        device_input(runner, json!({ "type": "button_shift", "pressed": false }));
    };
    assert!(runner.menu.focus_item_key("layers.0.paramMods.x.0.invert"));
    shift_press(&mut runner, 2, 0);
    assert_eq!(
        runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0]
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.mixer.volume")
    );
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "That setting can't be assigned."
    );
    shift_press(&mut runner, 2, 1);
    assert_eq!(
        runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[1]
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("layers.0.paramMods.x.0.invert")
    );
}

#[test]
fn faders_inverts_and_the_xy_pad_settings_follow_cc_and_aux_turns() {
    for row in &PLAY_ROWS {
        assert_cc_moves_row_to_both_ends(row);
        assert_aux_turn_steps_row(row);
    }
}

/// A mapping setting names an LFO, CC In slot, layer, X/Y slot or Fader that exists; a key past
/// the last one is no target, so a saved binding to it does not load.
#[test]
fn mapping_settings_past_the_last_lfo_cc_slot_layer_or_fader_are_no_targets() {
    for (last, past) in [
        ("linkLfos.7.enabled", "linkLfos.8.enabled"),
        ("linkLfos.7.period", "linkLfos.99.period"),
        ("linkLfos.7.depthPct", "linkLfos.8.depthPct"),
        ("midiCc.7.invert", "midiCc.8.invert"),
        (
            "layers.7.paramMods.x.1.invert",
            "layers.8.paramMods.x.1.invert",
        ),
        (
            "layers.7.paramMods.y.1.invert",
            "layers.0.paramMods.y.2.invert",
        ),
        ("play.faders.7.invert", "play.faders.8.invert"),
    ] {
        assert!(binding_payload::supported_param_binding_key(last), "{last}");
        assert!(
            !binding_payload::supported_param_binding_key(past),
            "{past}"
        );
    }
}
