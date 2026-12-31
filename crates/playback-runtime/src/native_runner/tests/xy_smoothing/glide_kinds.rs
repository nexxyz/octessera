//! Which settings XY Glide smooths: numbers pass through what lies between, while choices, switches
//! and numbers that only name something, such as a page or a note length, jump.

use super::*;
use crate::native_menu::{FX_BUS_SLOT_OPTIONS, GLOBAL_FX_SLOT_OPTIONS, XY_GLIDE_MAX_MS};
use crate::native_runner::fx_param_specs::fx_param_specs;
use crate::native_runner::modulation::target::{classify_key, TargetValueKind};
use crate::native_runner::play_fx::config::{play_fx_param_specs, play_fx_types};

#[test]
fn a_number_glides_and_a_choice_a_switch_or_a_name_jumps() {
    for (key, glides) in [
        ("layers.0.build.sequencer.pageX", false),
        ("randomSeed", false),
        ("layers.0.link.x.velocity.enabled", false),
        ("instruments.0.type", false),
        ("instruments.0.maxVoices", true),
        ("instruments.0.synth.osc1.octave", true),
        ("instruments.0.velocityScalePct", true),
        ("instruments.0.synth.ampEnv.attackMs", true),
        ("layers.0.link.y.velocity.to", true),
        ("layers.0.link.intensity.amountPct", true),
        ("instruments.0.mixer.volume", true),
    ] {
        let value = |glide: u16, release: bool| {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            select_behavior(&mut runner, "sequencer");
            runner
                .apply_layer_behavior_config_deltas(0, &[("pagesX".into(), json!(4))])
                .unwrap();
            runner.layers[0]
                .link
                .lane_mut(ModulationAxis::Y, LaneKind::Velocity)
                .enabled = true;
            runner.rebuild_menu();
            super::super::in_place_menu_actions::press_key(&mut runner, &format!("xy:x.{key}"));
            assert_eq!(runner.xy.x_binding.as_ref().unwrap().key, key);
            runner.xy.smoothing_ms = glide;
            runner.xy.release = "reset-center".into();
            runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
            let shown = |runner: &NativeRunner| super::super::mappable_rows::row_value(runner, key);
            let before = shown(&runner);
            let grid = |runner: &mut NativeRunner, kind: &str| {
                device_input(runner, json!({ "type": kind, "x": 7, "y": 0 }));
                runner.catch_up_menu();
                shown(runner)
            };
            let tapped = grid(&mut runner, "grid_press");
            assert!(glides || tapped != before, "{key}");
            match release {
                true => grid(&mut runner, "grid_release"),
                false => tapped,
            }
        };
        // A glide let go right after the tap has moved nowhere yet, so only the tap tells.
        for release in [false, true].into_iter().take(if glides { 1 } else { 2 }) {
            let max = XY_GLIDE_MAX_MS.unsigned_abs() as u16;
            let [glided, jumped] = [max, 0].map(|glide| value(glide, release));
            assert_eq!(
                glided != jumped,
                glides,
                "{key}, release {release}: {glided}"
            );
        }
    }
}

#[test]
fn every_page_pattern_mode_and_note_length_number_is_a_name() {
    let mut keys = Vec::new();
    for behavior in platform_core::NativeBehavior::ALL {
        let state = behavior.init(Value::Null).unwrap();
        let rows = state.config_menu();
        let key = |row: platform_core::BehaviorConfigItem| {
            format!("layers.0.build.{}.{}", behavior.id(), row.key)
        };
        keys.extend(rows.into_iter().map(key));
    }
    for fx_type in play_fx_types() {
        let params = play_fx_param_specs(fx_type).iter();
        keys.extend(params.map(|param| format!("play.fx.{fx_type}.{}", param.key)));
    }
    for (types, slot) in [
        (FX_BUS_SLOT_OPTIONS, "mixer.buses.0.slot1"),
        (GLOBAL_FX_SLOT_OPTIONS, "mixer.master.slots.0"),
    ] {
        for fx_type in types {
            let params = fx_param_specs(fx_type).iter();
            keys.extend(params.map(|param| format!("{slot}.{fx_type}.{}", param.key)));
        }
    }
    let mut names = 0;
    for key in keys {
        let kind = classify_key(&key).map(|(kind, _, _)| kind);
        if !matches!(
            kind,
            Some(TargetValueKind::Numeric | TargetValueKind::Named)
        ) {
            continue;
        }
        let field = key.rsplit('.').next().unwrap();
        let name = matches!(field, "pageX" | "pageY" | "pattern")
            || field.ends_with("Mode")
            || field.ends_with("Note");
        assert_eq!(kind == Some(TargetValueKind::Named), name, "{key}");
        names += usize::from(name);
    }
    assert!(names > 20, "{names}");
    for key in [
        "randomSeed",
        "instruments.0.midi.channel",
        "instruments.0.midiDrum.channel",
        "instruments.0.vibrato.rateNote",
    ] {
        assert_eq!(
            classify_key(key).unwrap().0,
            TargetValueKind::Named,
            "{key}"
        );
    }
}
