//! Bindings to rows the menu does not show now: a row its Mode or Enabled hides, one of another
//! type or behavior, a Sampler slot or Drum voice that is not selected.

use super::*;
use crate::native_runner::binding_specs::native_binding_from_spec;
use crate::MidiControlChange;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const PREFIXES: [&str; 6] = [
    "layers.0.link.",
    "layers.0.build.",
    "instruments.0.",
    "instruments.1.",
    "mixer.buses.0.slot1.",
    "play.fx.",
];

pub(super) const CONTEXTS: [&[(&str, &str)]; 6] = [
    &[],
    &[
        ("layers.0.link.scanMode", "scanning"),
        ("layers.0.link.arp.mode", "custom"),
        ("layers.0.link.x.velocity.enabled", "true"),
        ("mixer.buses.0.slot1.type", "delay"),
        ("play.fx.type", "stutter"),
        ("instruments.0.type", "sampler"),
        ("instruments.1.type", "drum"),
    ],
    &[
        ("layers.0.link.pitch.mode", "stamp"),
        ("mixer.buses.0.slot1.type", "delay"),
        ("mixer.buses.0.slot1.delay.timeMode", "ms"),
        ("instruments.0.type", "sampler"),
        ("instruments.0.sample.velocityLevelsEnabled", "true"),
    ],
    &[
        ("mixer.buses.0.slot1.type", "tremolo"),
        ("mixer.buses.0.slot1.tremolo.rateMode", "note"),
        ("instruments.0.type", "fm"),
        ("instruments.0.vibrato.rateMode", "note"),
    ],
    &[
        ("mixer.buses.0.slot1.type", "tremolo"),
        ("mixer.buses.0.slot1.tremolo.rateMode", "hz"),
        ("instruments.0.type", "synth"),
        ("instruments.0.noteBehavior", "hold"),
    ],
    &[("behaviorId", "sequencer")],
];

fn set(runner: &mut NativeRunner, key: &str, value: &str) {
    if key == "behaviorId" {
        select_behavior(runner, value);
        return;
    }
    if matches!(value, "true" | "false") {
        runner.menu.set_bool_value_for_key(key, value == "true");
    } else {
        runner.menu.set_enum_value_for_key(key, value);
    }
    runner.apply_or_schedule_menu_key(key).unwrap();
}

pub(super) fn runner_in(context: &[(&str, &str)]) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.rebuild_menu();
    runner.test_set_midi_enabled(true);
    for (key, value) in context {
        set(&mut runner, key, value);
    }
    runner.flush_pending_deferred_work_now().unwrap();
    runner
}

/// Every target the pickers offer in any context, by key.
pub(super) fn offered() -> BTreeMap<String, NativeParamBinding> {
    let mut offered = Vec::new();
    for context in CONTEXTS {
        offered_bindings(&runner_in(context).menu.browsable_root(), &mut offered);
    }
    offered
        .into_iter()
        .filter(|binding| {
            PREFIXES
                .iter()
                .any(|prefix| binding.key.starts_with(prefix))
        })
        .map(|binding| (binding.key.clone(), native_binding_from_spec(binding)))
        .collect()
}

fn send_cc(runner: &mut NativeRunner, value: u8) {
    let cc = runner.midi_cc_mappings[0].cc;
    let change = MidiControlChange::parse(&[0xB0, cc, value]).unwrap();
    runner.send(change.into()).unwrap();
    runner.catch_up_menu();
}

fn shown(runner: &NativeRunner, key: &str) -> Option<crate::native_menu::NativeMenuValue> {
    runner.menu.item_for_key(key).map(|item| item.value)
}

/// Note Mode is left out: a new value redraws its instrument's rows, which are then looked up anew.
#[test]
fn a_source_moving_a_row_the_menu_does_not_show_searches_for_it_once() {
    let mut offered = offered();
    for (selected, unselected) in [
        (
            "instruments.0.sample.slots.0.startPct",
            "instruments.0.sample.slots.3.startPct",
        ),
        (
            "instruments.1.drum.voices.0.tuneSemis",
            "instruments.1.drum.voices.5.tuneSemis",
        ),
    ] {
        let binding = NativeParamBinding {
            key: unselected.into(),
            ..offered[selected].clone()
        };
        offered.insert(unselected.into(), binding);
    }
    let mut hidden = BTreeSet::new();
    for context in CONTEXTS {
        let mut runner = runner_in(context);
        for (key, binding) in &offered {
            if shown(&runner, key).is_some() || key.ends_with(".noteBehavior") {
                continue;
            }
            runner.midi_cc_mappings[0].target = Some(binding.clone());
            send_cc(&mut runner, 0);
            send_cc(&mut runner, 127);
            let searches = runner.menu.root.tree_searches();
            for value in [10, 100, 30, 90] {
                send_cc(&mut runner, value);
            }
            assert_eq!(runner.menu.root.tree_searches(), searches, "{key}");
            hidden.insert(key);
        }
    }
    for key in [
        "layers.0.link.scanUnit",
        "layers.0.link.x.velocity.from",
        "layers.0.link.pitch.velocityLevels.low",
        "layers.0.link.pitch.xRestartEachSection",
        "layers.0.link.arp.octaveSpread",
        "layers.0.link.arp.length",
        "layers.0.build.life.spawnStep",
        "instruments.0.sample.slots.3.startPct",
        "instruments.0.sample.velocityLevels.low",
        "instruments.0.vibrato.rateHz",
        "instruments.1.drum.voices.5.tuneSemis",
        "mixer.buses.0.slot1.delay.timeMs",
        "play.fx.stutter.rateHz",
    ] {
        assert!(hidden.iter().any(|hidden| *hidden == key), "{key}");
    }
}

/// The row is looked up while hidden, then shown by its Mode or Enabled and moved again.
#[test]
fn a_row_shown_after_it_was_looked_up_hidden_follows_its_source() {
    let offered = offered();
    for (switch, on, off, key) in [
        (
            "layers.0.link.scanMode",
            "scanning",
            "none",
            "layers.0.link.scanSections",
        ),
        (
            "layers.0.link.x.velocity.enabled",
            "true",
            "false",
            "layers.0.link.x.velocity.from",
        ),
        (
            "layers.0.link.arp.mode",
            "custom",
            "up",
            "layers.0.link.arp.length",
        ),
        (
            "layers.0.link.pitch.mode",
            "stamp",
            "scale",
            "layers.0.link.pitch.velocityLevels.low",
        ),
        (
            "instruments.0.type",
            "sampler",
            "synth",
            "instruments.0.sample.tuneSemis",
        ),
    ] {
        let mut runner = runner_in(&[]);
        runner.midi_cc_mappings[0].target = Some(offered[key].clone());
        for _ in 0..2 {
            set(&mut runner, switch, off);
            send_cc(&mut runner, 20);
            assert_eq!(shown(&runner, key), None, "{key}");
            set(&mut runner, switch, on);
            send_cc(&mut runner, 0);
            let low = shown(&runner, key);
            assert!(low.is_some(), "{key}");
            send_cc(&mut runner, 127);
            assert_ne!(shown(&runner, key), low, "{key}");
        }
    }
}
