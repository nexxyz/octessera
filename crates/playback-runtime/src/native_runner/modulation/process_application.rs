use super::super::{NativeParamBinding, NativeRunner, Value, LAYER_COUNT};
use super::keys::parse_behavior_setting_key;
use super::process::ModulationProcessState;
use super::process_audio::queue_changed_instrument_commands;
use super::target::Endpoint;
use crate::protocol::RuntimeAudioCommand;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct ComposedAudioApplication<'a> {
    pub(super) endpoints: BTreeSet<Endpoint>,
    pub(super) transient_endpoints: &'a BTreeSet<Endpoint>,
    pub(super) audio_values: &'a BTreeMap<String, f64>,
    pub(super) resolved: &'a BTreeMap<String, (NativeParamBinding, Value)>,
    pub(super) changed_keys: &'a BTreeSet<String>,
    pub(super) force: bool,
}

pub(super) fn apply_persistent_modulation_values(
    runner: &mut NativeRunner,
    resolved: &BTreeMap<String, (NativeParamBinding, Value)>,
    dirty_persistent_keys: &BTreeSet<String>,
    mark_persistent_dirty: bool,
) -> BTreeSet<String> {
    let mut behavior_deltas = BTreeMap::<usize, Vec<(String, Value)>>::new();
    let mut behavior_keys = BTreeMap::<usize, Vec<String>>::new();
    let mut changed_keys = BTreeSet::new();
    let mut changed_links = [false; LAYER_COUNT];
    for (key, (_, value)) in resolved {
        if !dirty_persistent_keys.contains(key)
            || !runner.apply_param_binding_value(key, value.clone(), &mut behavior_deltas)
        {
            continue;
        }
        if let Some((index, _, _)) = parse_behavior_setting_key(key) {
            behavior_keys.entry(index).or_default().push(key.clone());
        } else {
            changed_keys.insert(key.clone());
            if let Some((index, _)) = super::keys::parse_link_binding_key(key) {
                changed_links[index] = true;
            }
        }
    }
    for (index, deltas) in behavior_deltas {
        match runner.apply_layer_behavior_config_deltas_from_modulation(index, &deltas) {
            Ok(true) => changed_keys.extend(behavior_keys.remove(&index).unwrap_or_default()),
            Ok(false) => {}
            Err(error) => runner.show_toast(error),
        }
    }
    // A held source sets its target the way a menu edit does, so the row shows what the setting is
    // now and the encoder steps from there. LFOs never reach here: their rows keep the set value.
    for key in &changed_keys {
        if let Some((_, value)) = resolved.get(key) {
            let kept = parse_behavior_setting_key(key)
                .and_then(|(index, _, field)| runner.layers[index].behavior_config.get(field))
                .cloned();
            runner.show_value(key, kept.as_ref().unwrap_or(value));
            if super::parse_layer_algorithm_step_binding_key(key) == Some(runner.active_layer_index)
            {
                runner.show_value("algorithmStep", value);
            }
        }
    }
    for index in (0..LAYER_COUNT).filter(|index| changed_links[*index]) {
        runner.refresh_layer_link(index);
    }
    if mark_persistent_dirty
        && changed_keys.iter().any(|key| {
            !super::keys::parse_instrument_binding_key(key)
                .is_some_and(|(_, field)| field == "bend")
        })
    {
        runner.mark_fast_autosave_dirty();
    }
    changed_keys
}

pub(super) fn apply_composed_audio_commands(
    state: &mut ModulationProcessState,
    runner: &mut NativeRunner,
    application: ComposedAudioApplication<'_>,
) {
    let mut composed_keys = BTreeSet::new();
    let mut bend_moved = application
        .changed_keys
        .iter()
        .any(|key| key.ends_with(".bend"));
    for endpoint in application.endpoints {
        if let Endpoint::InstrumentParameter { index, field } = &endpoint {
            if field == "bend" {
                let lfo = application
                    .audio_values
                    .get(&format!("instruments.{index}.bend"))
                    .copied()
                    .filter(|_| application.transient_endpoints.contains(&endpoint));
                runner.set_bend_row_lfo(*index, lfo);
                bend_moved = true;
                continue;
            }
        }
        let Some(commands) = super::process_audio::materialize_endpoint_commands(
            runner,
            &endpoint,
            application.audio_values,
            state.active_keys_for_endpoint(&endpoint),
        ) else {
            continue;
        };
        if let Endpoint::InstrumentParameter { index, field } = &endpoint {
            if !application.changed_keys.is_empty()
                && commands.iter().any(|command| {
                    matches!(
                        command,
                        RuntimeAudioCommand::SetSynthParam { .. }
                            | RuntimeAudioCommand::SetFmParam { .. }
                            | RuntimeAudioCommand::SetPluckParam { .. }
                            | RuntimeAudioCommand::SetDrumParam { .. }
                            | RuntimeAudioCommand::SetSampleBankParam { .. }
                            | RuntimeAudioCommand::SetVibratoParam { .. }
                            | RuntimeAudioCommand::SetGlideUnisonParam { .. }
                    )
                })
            {
                composed_keys.insert(format!("instruments.{index}.{field}"));
            }
        }
        if (application.transient_endpoints.contains(&endpoint) && application.force)
            || state.audio_commands.get(&endpoint) != Some(&commands)
        {
            state.audio_commands.insert(endpoint, commands.clone());
            for command in commands {
                runner.queue_audio_command(command);
            }
        }
    }
    if bend_moved {
        runner.queue_slot_bends();
    }
    queue_changed_instrument_commands(
        runner,
        application.resolved,
        application.changed_keys,
        &composed_keys,
    );
    state
        .audio_commands
        .retain(|endpoint, _| state.active_endpoints.contains(endpoint));
}
