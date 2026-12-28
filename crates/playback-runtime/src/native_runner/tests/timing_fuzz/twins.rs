//! Twins: one song told in two ways ends in the same places.

use super::super::tempo_modulation::{map_cc, send_cc, set_menu_enum};
use super::act::{Act, Edit, TILE_LENGTHS};
use super::script::{random_edit, random_script, Rng, UNTOUCHED};
use super::*;
use crate::timing_units::{note_unit_from_pulses, note_unit_to_pulses};

/// Where every layer stands and what it plays, for comparing two runners.
fn places(runner: &NativeRunner) -> Vec<String> {
    let transport = &runner.transport;
    let layers = runner.layers.iter().enumerate();
    layers
        .map(|(index, layer)| {
            let next = transport.swung_ppqn_pulse as i64
                + i64::from(transport.layer_counted_steps[index])
                - i64::from(transport.layer_pulse_accumulators[index]);
            let launch = runner.play_live.launch[index];
            let line = layer.engine.shown_scan_line().collect::<Vec<_>>();
            format!(
                "L{}: next step {next} after {}, from {}, line {} {line:?}, page {:?}, scan {:?} {:?} {:?} {}, \
                 as set {:?} {}, rate {} {}, {:?} paused {} frozen {} waiting {:?} {:?} in time {}",
                index + 1,
                transport.swung_ppqn_pulse,
                transport.layer_origins[index],
                layer.engine.interpretation_tick(),
                layer.engine.state().page_in_view(),
                layer.link.scan_mode,
                layer.link.scan_direction,
                layer.link.scan_axis,
                layer.link.scan_unit,
                layer.link_as_set().scan_direction,
                layer.link_as_set().scan_unit,
                runner.layer_step_rate_pulses(index),
                runner.step_rate_as_set(index),
                (layer.link.scan_sections, layer.link.scan_mapping),
                launch.paused,
                launch.frozen,
                (launch.waiting.pause, launch.waiting.freeze),
                LaunchAction::ALL.map(|action| launch.waiting.holds(action)),
                runner.layer_is_in_time(index),
            )
        })
        .collect()
}

/// Where `script` ends; nothing when it meets the landing in the past the model leaves open.
fn played(script: &[Act], external: bool) -> Option<Vec<String>> {
    let watchdog = Watchdog::new("twin".into());
    let mut rig = Rig::new(external);
    for act in script.iter().chain([&Act::Pulses(1)]) {
        rig.act(*act, &watchdog).unwrap();
    }
    (!rig.model.lands_in_the_past).then(|| places(&rig.runner))
}

/// `script` with its pulses put together as `batch` says.
fn batched(script: &[Act], mut batch: impl FnMut(u32) -> u32) -> Vec<Act> {
    let mut left = 0;
    let mut twin = Vec::new();
    for act in script.iter().chain([&Act::Pulses(0)]) {
        if let Act::Pulses(pulses @ 1..) = act {
            left += pulses;
            continue;
        }
        while left > 0 {
            let next = batch(left).clamp(1, left);
            twin.push(Act::Pulses(next));
            left -= next;
        }
        twin.push(*act);
    }
    twin.pop();
    twin
}

#[test]
fn single_pulses_and_batches_end_in_the_same_places() {
    for seed in 5000..5012 {
        let external = seed % 2 == 0;
        let script = random_script(seed, external);
        let mut rng = Rng::new(seed);
        let single = batched(&script, |_| 1);
        let batches = batched(&script, |_| 1 + rng.below(24) as u32);
        assert_eq!(
            played(&single, external),
            played(&batches, external),
            "seed {seed}"
        );
    }
}

/// An external clock's first pulse is the downbeat, which Play is on the internal clock.
#[test]
fn an_internal_and_an_external_clock_end_in_the_same_places() {
    for seed in 6000..6012 {
        let script = random_script(seed, false).into_iter().filter(|act| {
            !matches!(
                act,
                Act::Swing(..)
                    | Act::PlayKey
                    | Act::Stop
                    | Act::LoadPatch
                    | Act::SingleStep
                    | Act::MidiStart
                    | Act::MidiContinue
                    | Act::MidiStop
                    | Act::Resync
            )
        });
        let mut internal = vec![Act::PlayKey];
        internal.extend(script);
        let mut external = internal.clone();
        external.insert(1, Act::Pulses(1));
        assert_eq!(
            played(&internal, false),
            played(&external, true),
            "seed {seed}"
        );
    }
}

/// The places after an edit by `edit` in the second bar, two bars on.
fn after_an_edit(
    at: ChangeAt,
    setup: impl Fn(&mut NativeRunner),
    edit: impl Fn(&mut NativeRunner),
) -> Vec<String> {
    let watchdog = Watchdog::new("edit".into());
    let mut rig = Rig::new(false);
    for act in [Act::LaunchAt(at), Act::Scan(LAYER, Edit::ChangeAt(at))] {
        rig.act(act, &watchdog).unwrap();
    }
    setup(&mut rig.runner);
    rig.runner.catch_up_menu();
    for pulses in [0, 24, 24, 24, 24, 5] {
        watchdog.call(Act::Pulses(pulses), || match pulses {
            0 => drop(device_input(
                &mut rig.runner,
                json!({ "type": "button_s", "pressed": true }),
            )),
            _ => drop(internal_pulses(&mut rig.runner, pulses)),
        });
    }
    rig.runner.catch_up_menu();
    watchdog.call(Act::Select(LAYER), || edit(&mut rig.runner));
    let mut after = Vec::new();
    for pulses in [7, 12, 24, 24, 24, 24, 24, 24, 24, 5] {
        watchdog.call(Act::Pulses(pulses), || {
            internal_pulses(&mut rig.runner, pulses)
        });
        after.extend(places(&rig.runner));
    }
    after
}

const LAYER: usize = 1;

/// The last two values an Enum row offers.
fn last_two(key: &str) -> [String; 2] {
    let mut runner = Rig::new(false).runner;
    // Mapping has a row with more than one section.
    set_menu_enum(
        &mut runner,
        &format!("layers.{LAYER}.link.scanSections"),
        "2",
    );
    runner.catch_up_menu();
    let row = runner.menu.item_for_key(key).expect(key);
    let crate::native_menu::NativeMenuValue::Enum { options, .. } = row.value else {
        panic!("{key} is no list");
    };
    [&options[options.len() - 2], &options[options.len() - 1]].map(String::clone)
}

/// CC 127 gives the last value a row offers, and one detent of an Aux goes to it from the one
/// before.
#[test]
fn an_edit_from_the_menu_an_aux_and_a_cc_ends_in_the_same_places() {
    for row in [
        "link.scanUnit",
        "link.scanDirection",
        "link.scanAxis",
        "link.scanMode",
        "link.scanSections",
        "link.scanMapping",
        "algorithmStep",
    ] {
        let key = format!("layers.{LAYER}.{row}");
        let [before, last] = last_two(&key);
        for at in ChangeAt::ALL {
            let setup = |runner: &mut NativeRunner| {
                if row == "algorithmStep" {
                    set_menu_enum(runner, &format!("layers.{LAYER}.link.scanMode"), "none");
                } else if row == "link.scanMapping" {
                    set_menu_enum(runner, &format!("layers.{LAYER}.link.scanSections"), "2");
                    runner.catch_up_menu();
                }
                set_menu_enum(runner, &key, &before);
                map_cc(runner, 0, &key);
                runner.aux_bindings[0] = Some(NativeAuxBinding {
                    turn_key: Some(key.clone()),
                    press_action: None,
                });
            };
            let menu = after_an_edit(at, setup, |runner| set_menu_enum(runner, &key, &last));
            let still = after_an_edit(at, setup, |_| {});
            assert_ne!(menu, still, "{row} at {at:?} changes nothing");
            let aux = after_an_edit(at, setup, |runner| {
                let turn = json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 });
                device_input(runner, turn);
            });
            assert_eq!(menu, aux, "{row} at {at:?} by Aux");
            let cc = after_an_edit(at, setup, |runner| drop(send_cc(runner, 1, 127)));
            assert_eq!(menu, cc, "{row} at {at:?} by CC");
        }
    }
}

fn tap_page(runner: &mut NativeRunner, page: PlayMode, column: usize, shift: bool) {
    runner.active_play_mode = ActivePlayMode::Page(page);
    match shift {
        true => held(runner, "button_shift", |runner| {
            grid_tap(runner, column, LAYER)
        }),
        false => grid_tap(runner, column, LAYER),
    }
    runner.active_play_mode = ActivePlayMode::None;
}

/// With Launch At on the same moment as Change At, the pages edit as the menu does.
#[test]
fn an_edit_from_the_menu_and_a_play_page_ends_in_the_same_places() {
    let unit = format!("layers.{LAYER}.link.scanUnit");
    let rate = format!("layers.{LAYER}.algorithmStep");
    let dir = format!("layers.{LAYER}.link.scanDirection");
    let band = Rig::new(false).runner;
    let scans_at = band.layers[LAYER].link.scan_unit.clone();
    let steps_at = band.layer_step_rate_pulses(LAYER);
    for at in ChangeAt::ALL {
        let same = |key: &str, value: &str, page: PlayMode, column: usize, shift: bool| {
            let setup = |runner: &mut NativeRunner| {
                if key == rate {
                    set_menu_enum(runner, &format!("layers.{LAYER}.link.scanMode"), "none");
                }
            };
            let menu = after_an_edit(at, setup, |runner| set_menu_enum(runner, key, value));
            let tile = after_an_edit(at, setup, |runner| tap_page(runner, page, column, shift));
            assert_eq!(menu, tile, "{key} to {value} at {at:?}");
        };
        // A tile that is lit syncs instead.
        for (column, length) in TILE_LENGTHS.into_iter().enumerate() {
            let value = note_unit_from_pulses(length as u32);
            if length != u64::from(note_unit_to_pulses(&scans_at)) {
                same(&unit, value, PlayMode::Rate, column, true);
            }
            if length != u64::from(steps_at) {
                same(&rate, value, PlayMode::Rate, column, false);
            }
        }
        same(&dir, "reverse", PlayMode::Launch, 6, false);
        same(&dir, "ping_pong", PlayMode::Launch, 7, false);
    }
}

/// A layer nobody touched plays what it plays with nobody touching any.
#[test]
fn edits_on_other_layers_leave_a_layer_alone() {
    for seed in 7000..7012 {
        let mut rng = Rng::new(seed);
        let mut script = vec![Act::PlayKey];
        let mut alone = script.clone();
        for _ in 0..80 {
            let pulses = Act::Pulses(1 + rng.below(20) as u32);
            let layer = rng.below(UNTOUCHED);
            script.extend([Act::Scan(layer, random_edit(&mut rng)), pulses]);
            let action = LaunchAction::ALL[rng.below(LaunchAction::ALL.len())];
            script.push(Act::Launch(layer, action, false));
            alone.push(pulses);
        }
        let last = |script: &[Act]| played(script, false).unwrap().pop();
        assert_eq!(last(&script), last(&alone), "seed {seed}");
    }
}
