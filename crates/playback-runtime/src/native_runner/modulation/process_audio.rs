use super::super::fx_param_specs::fx_field_param;
use super::super::fx_timing_params::{audio_params_for_fx, fixed_row_silenced, live_fx_paths};
use super::super::timing_rows::note_pulses;
use super::super::{NativeParamBinding, NativeRunner, Value};
use super::target::Endpoint;
use crate::native_runner::InstrumentType;
use crate::protocol::RuntimeAudioCommand;
use realtime_engine::synth::FxParamId;
use std::collections::{BTreeMap, BTreeSet};

mod instrument_base;

pub(super) fn queue_changed_instrument_commands(
    runner: &mut NativeRunner,
    resolved: &BTreeMap<String, (NativeParamBinding, Value)>,
    changed_keys: &BTreeSet<String>,
    composed_keys: &BTreeSet<String>,
) {
    let mut affected = BTreeMap::<usize, Vec<(String, Value, Option<RuntimeAudioCommand>)>>::new();
    for key in changed_keys {
        if composed_keys.contains(key) {
            continue;
        }
        let Some((index, field)) = super::keys::parse_instrument_binding_key(key) else {
            continue;
        };
        if !matches!(
            super::target::classify_key(key),
            Some((_, _, Endpoint::InstrumentParameter { .. }))
        ) {
            continue;
        }
        let Some((_, value)) = resolved.get(key) else {
            continue;
        };
        let Some(instrument) = runner.instruments.get(index) else {
            continue;
        };
        if field == "type" {
            runner.queue_instrument_slot_config(index);
            continue;
        }
        if instrument.kind.is_midi()
            || field.starts_with("synth.") && instrument.kind != InstrumentType::Synth
            || field.starts_with("fm.") && instrument.kind != InstrumentType::Fm
            || field.starts_with("pluck.") && instrument.kind != InstrumentType::Pluck
            || field.starts_with("drum.") && instrument.kind != InstrumentType::Drum
            || field.starts_with("sample.") && instrument.kind != InstrumentType::Sampler
        {
            continue;
        }
        // Skipped outright: a field with no command would resend the whole slot config.
        if field == "bend" || instrument.vibrato.silences(field) {
            continue;
        }
        if field == "noteBehavior" {
            if instrument.kind == InstrumentType::Sampler {
                runner.queue_instrument_slot_config(index);
            }
            continue;
        }
        if matches!(
            field,
            "gateMs"
                | "sample.selectedSlot"
                | "sample.baseVelocity"
                | "sample.velocityLevelsEnabled"
                | "sample.velocityLevels.high"
                | "sample.velocityLevels.medium"
                | "sample.velocityLevels.low"
                | "sample.followTranspose"
                | "sample.followPitch"
                | "drum.voice"
                | "drum.followTranspose"
                | "drum.followPitch"
                | "drum.baseVelocity"
                | "drum.velocityLevelsEnabled"
        ) || field.starts_with("midi.")
            || field.starts_with("drum.velocityLevels.")
        {
            continue;
        }
        let command = instrument_audio_command_for_kind(instrument, index, field, value);
        affected
            .entry(index)
            .or_default()
            .push((field.into(), value.clone(), command));
    }
    for (index, fields) in affected {
        if fields.iter().any(|(_, _, command)| command.is_none()) {
            runner.queue_instrument_slot_config(index);
        } else {
            for (_, _, command) in fields {
                if let Some(command) = command {
                    runner.queue_audio_command(command);
                }
            }
        }
    }
}

fn instrument_audio_command_for_kind(
    instrument: &super::super::NativeInstrumentSlot,
    index: usize,
    field: &str,
    value: &Value,
) -> Option<RuntimeAudioCommand> {
    if field.starts_with("synth.") && instrument.kind != InstrumentType::Synth
        || field.starts_with("sample.") && instrument.kind != InstrumentType::Sampler
        || field.starts_with("fm.") && instrument.kind != InstrumentType::Fm
        || field.starts_with("pluck.") && instrument.kind != InstrumentType::Pluck
        || field.starts_with("drum.") && instrument.kind != InstrumentType::Drum
    {
        return None;
    }
    if instrument.vibrato.silences(field) {
        return None;
    }
    let value = super::audio::sounding_sample_value(instrument, field, value);
    super::audio::instrument_modulation_audio_command(index, field, &value)
}

pub(in crate::native_runner) fn audio_base_value(runner: &NativeRunner, key: &str) -> Option<f64> {
    if let Some(value) = runner.tempo_base_value(key) {
        return Some(value);
    }
    if let Some((index, field)) = super::keys::parse_instrument_binding_key(key) {
        let instrument = runner.instruments.get(index)?;
        return match field {
            "mixer.volume" => Some(f64::from(instrument.volume)),
            "mixer.pan" => Some(f64::from(instrument.pan_pos)),
            _ => instrument_base::instrument_numeric_value(instrument, field),
        };
    }
    if let Some((index, slot, field)) = super::keys::parse_fx_bus_binding_key(key) {
        let bus = runner.fx_buses.get(index)?;
        return match (slot, field) {
            ("bus", "volume") => Some(f64::from(bus.volume_pct)),
            ("bus", "pan") => Some(f64::from(bus.pan_pos)),
            (slot, field) => {
                let (fx_type, params) = bus.slot(super::super::NativeFxBus::slot_index(
                    slot.strip_prefix("slot")?,
                )?)?;
                let field = fx_field_param(fx_type, field)?;
                let value = params.get(field)?;
                let value = value
                    .as_f64()
                    .or_else(|| value.as_bool().map(|on| f64::from(u8::from(on))))?;
                Some(super::super::fx_param_codec::storage_to_display(
                    field, value,
                ))
            }
        };
    }
    let (index, field) = super::keys::parse_global_fx_binding_key(key)?;
    let params = runner.global_fx_params.get(index)?;
    let field = fx_field_param(runner.global_fx_slots.get(index)?, field)?;
    params
        .get(field)
        .and_then(Value::as_f64)
        .map(|value| super::super::fx_param_codec::storage_to_display(field, value))
}

pub(in crate::native_runner) fn materialize_endpoint(
    runner: &NativeRunner,
    endpoint: &Endpoint,
    values: &BTreeMap<String, f64>,
) -> Option<RuntimeAudioCommand> {
    match endpoint {
        Endpoint::InstrumentMixer { index } => {
            let instrument = runner.instruments.get(*index)?;
            if instrument.kind.is_midi() {
                return None;
            }
            Some(RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot: *index,
                generation: 0,
                volume_pct: Some(
                    value_or_base(
                        values,
                        &format!("instruments.{index}.mixer.volume"),
                        f64::from(instrument.volume),
                    )
                    .clamp(0.0, 100.0) as f32,
                ),
                pan_pos: Some(
                    value_or_base(
                        values,
                        &format!("instruments.{index}.mixer.pan"),
                        f64::from(instrument.pan_pos),
                    )
                    .clamp(0.0, 32.0) as usize,
                ),
            })
        }
        Endpoint::FxBusMixer { index } => {
            let bus = runner.fx_buses.get(*index)?;
            Some(RuntimeAudioCommand::SetFxBusMixer {
                bus_index: *index,
                generation: 0,
                pan_pos: Some(
                    value_or_base(
                        values,
                        &format!("mixer.buses.{index}.pan"),
                        f64::from(bus.pan_pos),
                    )
                    .clamp(0.0, 32.0) as usize,
                ),
                volume_pct: Some(
                    value_or_base(
                        values,
                        &format!("mixer.buses.{index}.volume"),
                        f64::from(bus.volume_pct),
                    )
                    .clamp(0.0, 100.0) as f32,
                ),
            })
        }
        Endpoint::InstrumentParameter { index, field } => {
            if super::target_table::instrument_field_target(field)
                != Some((
                    super::target::TargetValueKind::Numeric,
                    super::target::TargetMode::Numeric,
                ))
            {
                return None;
            }
            let key = format!("instruments.{index}.{field}");
            let value = values
                .get(&key)
                .copied()
                .or_else(|| audio_base_value(runner, &key))?;
            instrument_audio_command_for_kind(
                runner.instruments.get(*index)?,
                *index,
                field,
                &Value::from(value),
            )
        }
        Endpoint::FxBusSlot { bus_index, slot } => {
            let (fx_type, persistent) = runner.fx_buses.get(*bus_index)?.slot(*slot)?;
            Some(RuntimeAudioCommand::SetFxBusSlot {
                bus_index: *bus_index,
                slot_index: *slot,
                generation: 0,
                fx_type: fx_type.clone(),
                params: fx_slot_audio_params(
                    fx_type,
                    persistent,
                    &format!("mixer.buses.{bus_index}.slot{}.{fx_type}.", slot + 1),
                    values,
                ),
            })
        }
        Endpoint::GlobalFxSlot { slot } => {
            let fx_type = runner.global_fx_slots.get(*slot)?;
            let persistent = runner.global_fx_params.get(*slot)?;
            Some(RuntimeAudioCommand::SetGlobalFxSlot {
                slot_index: *slot,
                generation: 0,
                fx_type: fx_type.clone(),
                params: fx_slot_audio_params(
                    fx_type,
                    persistent,
                    &format!("mixer.master.slots.{slot}.{fx_type}."),
                    values,
                ),
            })
        }
        Endpoint::GlobalControl { .. } | Endpoint::LayerControl { .. } | Endpoint::PlayFx => None,
    }
}

pub(super) fn materialize_endpoint_commands(
    runner: &NativeRunner,
    endpoint: &Endpoint,
    values: &BTreeMap<String, f64>,
    active_keys: Option<&BTreeSet<String>>,
) -> Option<Vec<RuntimeAudioCommand>> {
    let live_commands = active_keys.and_then(|keys| match endpoint {
        Endpoint::FxBusSlot { bus_index, slot } => live_fx_param_commands(
            runner,
            values,
            keys,
            &format!(
                "mixer.buses.{bus_index}.slot{}.{}.",
                slot + 1,
                runner.fx_buses.get(*bus_index)?.slots.get(*slot)?.fx_type
            ),
            runner
                .fx_buses
                .get(*bus_index)
                .and_then(|bus| bus.slot(*slot))
                .map(|(_, params)| params),
            |param, value| RuntimeAudioCommand::SetFxBusParam {
                bus_index: *bus_index,
                slot_index: *slot,
                generation: 0,
                param,
                value,
            },
        ),
        Endpoint::GlobalFxSlot { slot } => live_fx_param_commands(
            runner,
            values,
            keys,
            &format!(
                "mixer.master.slots.{slot}.{}.",
                runner.global_fx_slots.get(*slot)?
            ),
            runner.global_fx_params.get(*slot),
            |param, value| RuntimeAudioCommand::SetGlobalFxParam {
                slot_index: *slot,
                generation: 0,
                param,
                value,
            },
        ),
        _ => None,
    });
    match live_commands {
        Some(commands) => Some(commands),
        None => Some(vec![materialize_endpoint(runner, endpoint, values)?]),
    }
}

/// An FX slot's stored params with the modulated `values` under `prefix` laid over them.
fn fx_slot_audio_params(
    fx_type: &str,
    persistent: &Value,
    prefix: &str,
    values: &BTreeMap<String, f64>,
) -> BTreeMap<String, Value> {
    let mut params = persistent.clone();
    for (key, value) in values {
        if let Some(field) = key.strip_prefix(prefix) {
            if fixed_row_silenced(fx_type, persistent, field) {
                continue;
            }
            if let Some(params) = params.as_object_mut() {
                params.insert(
                    field.into(),
                    super::super::fx_param_codec::display_to_storage(field, *value),
                );
            }
        }
    }
    audio_params_for_fx(fx_type, &params)
}

/// One live param command per active key under `prefix`, `None` unless every key is a realtime-safe
/// FX param with a value, so the slot is resent whole instead.
fn live_fx_param_commands(
    runner: &NativeRunner,
    values: &BTreeMap<String, f64>,
    keys: &BTreeSet<String>,
    prefix: &str,
    slot_params: Option<&Value>,
    command: impl Fn(FxParamId, f32) -> RuntimeAudioCommand,
) -> Option<Vec<RuntimeAudioCommand>> {
    let mut commands = Vec::new();
    let mut skipped = false;
    let fx_type = prefix.trim_end_matches('.').rsplit('.').next()?;
    for key in keys {
        let field = key.strip_prefix(prefix)?;
        if slot_params.is_some_and(|params| fixed_row_silenced(fx_type, params, field)) {
            skipped = true;
            continue;
        }
        for (row, audio) in live_fx_paths(fx_type, field) {
            let param = super::audio::realtime_safe_fx_param_id(audio)?;
            let value = |key: &str| {
                values
                    .get(key)
                    .copied()
                    .or_else(|| audio_base_value(runner, key))
            };
            let value = if row == field {
                value(key)
            } else {
                value(&format!("{prefix}{row}"))
            }?;
            let value = if row == audio {
                super::super::fx_param_codec::display_to_live_value(row, value)
            } else {
                f64::from(note_pulses(value.round() as i64))
            };
            commands.push(command(param, value as f32));
        }
    }
    (skipped || !commands.is_empty()).then_some(commands)
}

fn value_or_base(values: &BTreeMap<String, f64>, key: &str, base: f64) -> f64 {
    values.get(key).copied().unwrap_or(base)
}
