use super::canonical::{
    enum_field, number_field, object_field, object_value, signed_value, unsigned_field,
};
use super::device_io;
use super::faders;
use super::instruments;
use super::layers;
use super::mapping_bindings;
use super::mixer_fx;
use super::modulation;
use super::Value;
use crate::native_menu::HOME_VISUALS;
use crate::native_runner::play_fx::config::{play_fx_param_specs, play_fx_targets, play_fx_types};
use crate::native_runner::play_pages::PlayMode;
use crate::native_runner::played_bends::MAX_BEND_GLIDE_MS;
use crate::native_runner::{AuxPriority, LaunchAt};
use realtime_engine::synth::DspRuntimeConfig;
use serde_json::Map;

pub(super) fn validate_runtime(runtime: &Map<String, Value>) -> Result<(), String> {
    super::canonical::behavior_field(runtime, "activeBehavior", "runtimeConfig")?;
    unsigned_field(
        runtime,
        "activeLayerIndex",
        "runtimeConfig",
        0,
        (platform_core::LAYER_COUNT - 1) as u64,
    )?;
    enum_field(
        runtime,
        "numericDisplayMode",
        "runtimeConfig",
        DISPLAY_MODES,
    )?;
    enum_field(runtime, "mainFont", "runtimeConfig", FONT_SETS)?;
    enum_field(runtime, "smallFont", "runtimeConfig", FONT_SETS)?;
    enum_field(runtime, "homeVisual", "runtimeConfig", HOME_VISUALS)?;
    play_mode_field(runtime, "runtimeConfig")?;
    enum_field(
        runtime,
        "auxPriority",
        "runtimeConfig",
        &AuxPriority::ALL.map(AuxPriority::wire_name),
    )?;
    enum_field(runtime, "xyRelease", "runtimeConfig", XY_RELEASES)?;
    validate_dsp(runtime)?;
    instruments::validate_sound(runtime)?;
    modulation::validate_global_modulation(runtime)?;
    layers::validate_layers(runtime)?;
    validate_transport(runtime)?;
    unsigned_field(runtime, "randomSeed", "runtimeConfig", 1, 9999)?;
    unsigned_field(
        runtime,
        "bendGlideMs",
        "runtimeConfig",
        0,
        MAX_BEND_GLIDE_MS as u64,
    )?;
    enum_field(
        runtime,
        "launchAt",
        "runtimeConfig",
        &LaunchAt::ALL.map(LaunchAt::wire_name),
    )?;
    validate_play(runtime)?;
    faders::validate_faders(runtime)?;
    instruments::validate_instruments(runtime)?;
    mixer_fx::validate_mixer(runtime)?;
    mapping_bindings::validate_bindings(runtime)?;
    device_io::validate_midi(runtime)?;
    device_io::validate_audio_outputs(runtime)?;
    device_io::validate_usb(runtime)?;
    device_io::validate_hdmi(runtime)?;
    device_io::validate_bluetooth(runtime)?;
    device_io::validate_wifi(runtime)?;
    device_io::validate_recording(runtime)
}

fn validate_dsp(runtime: &Map<String, Value>) -> Result<(), String> {
    let Some(dsp) = object_field(runtime, "dsp", "runtimeConfig")? else {
        return Ok(());
    };
    DspRuntimeConfig::from_value(&Value::Object(dsp.clone()))
        .map(|_| ())
        .map_err(|error| format!("runtimeConfig.dsp is invalid: {error}"))
}

fn play_mode_field(object: &Map<String, Value>, path: &str) -> Result<(), String> {
    enum_field(
        object,
        "playMode",
        path,
        &PlayMode::ALL.map(PlayMode::wire_name),
    )
}

pub(super) fn validate_system(root: &Map<String, Value>) -> Result<(), String> {
    if let Some(system) = object_field(root, "system", "configuration")? {
        play_mode_field(system, "configuration.system")?;
    }
    Ok(())
}

fn validate_transport(runtime: &Map<String, Value>) -> Result<(), String> {
    if let Some(transport) = object_field(runtime, "transport", "runtimeConfig")? {
        number_field(transport, "bpm", "runtimeConfig.transport", 40.0, 240.0)?;
        unsigned_field(transport, "swingA", "runtimeConfig.transport", 1, 7)?;
        unsigned_field(transport, "swingB", "runtimeConfig.transport", 1, 7)?;
    }
    Ok(())
}

fn validate_play(runtime: &Map<String, Value>) -> Result<(), String> {
    let Some(play_fx) = object_field(runtime, "playFx", "runtimeConfig")? else {
        return Ok(());
    };
    if let Some(selected) = play_fx.get("selected") {
        let path = "runtimeConfig.playFx.selected";
        validate_play_config(selected, path)?;
        for (fx_type, params) in object_value(selected, path)?
            .iter()
            .filter(|(key, _)| !matches!(key.as_str(), "fxType" | "targetKey"))
        {
            if play_fx_param_specs(fx_type).is_empty() {
                return Err(format!("{path}.{fx_type} is not a Play FX type"));
            }
            validate_play_params(fx_type, params, &format!("{path}.{fx_type}"))?;
        }
    }
    if let Some(assignments) =
        super::canonical::array_field(play_fx, "assignments", "runtimeConfig.playFx", usize::MAX)?
    {
        for (index, value) in assignments.iter().enumerate() {
            let path = format!("runtimeConfig.playFx.assignments[{index}]");
            let assignment = object_value(value, &path)?;
            unsigned_field(assignment, "x", &path, 0, 7)?;
            unsigned_field(assignment, "y", &path, 0, 7)?;
            let config = object_field(assignment, "config", &path)?
                .ok_or_else(|| format!("{path}.config must be an object"))?;
            validate_play_config(&Value::Object(config.clone()), &format!("{path}.config"))?;
        }
    }
    Ok(())
}

fn validate_play_config(value: &Value, path: &str) -> Result<(), String> {
    let object = object_value(value, path)?;
    enum_field(object, "fxType", path, &play_fx_types().collect::<Vec<_>>())?;
    let targets = play_fx_targets();
    enum_field(
        object,
        "targetKey",
        path,
        &targets.iter().map(String::as_str).collect::<Vec<_>>(),
    )?;
    if let Some(params) = object.get("params") {
        let fx_type = object
            .get("fxType")
            .and_then(Value::as_str)
            .unwrap_or("none");
        validate_play_params(fx_type, params, &format!("{path}.params"))?;
    }
    Ok(())
}

fn validate_play_params(fx_type: &str, params: &Value, path: &str) -> Result<(), String> {
    for (key, value) in object_value(params, path)? {
        let Some((min, max)) = play_param_range(fx_type, key) else {
            return Err(format!("{path}.{key} is not valid for {fx_type}"));
        };
        signed_value(value, &format!("{path}.{key}"), min, max)?;
    }
    Ok(())
}

fn play_param_range(fx_type: &str, key: &str) -> Option<(i64, i64)> {
    play_fx_param_specs(fx_type)
        .iter()
        .find(|spec| spec.key == key)
        .map(|spec| (i64::from(spec.min), i64::from(spec.max)))
}

const DISPLAY_MODES: &[&str] = &["bar", "numbers"];
const FONT_SETS: &[&str] = &["octessera", "original"];
const XY_RELEASES: &[&str] = &["sample-hold", "reset-center"];
