use super::super::{NativeParamBinding, NativeRunner, Value};
use super::audio::is_live_link_lfo_target;
use super::keys::parse_layer_behavior_config_binding_key;
use super::process_values::{current_discrete_value, numeric_sample, persistent_base_value};
use super::source::ModulationSourceId;
use crate::native_runner::modulation::target::{
    classify_key, Endpoint, TargetMode, TargetValueKind,
};
use crate::timing_units::lfo_period_pulses;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
pub(in crate::native_runner) struct ModulationProcessState {
    pub(super) sources: BTreeMap<ModulationSourceId, HeldSource>,
    pub(super) source_keys: BTreeMap<String, BTreeSet<ModulationSourceId>>,
    pub(super) dirty_keys: BTreeSet<String>,
    pub(super) dirty_persistent_keys: BTreeSet<String>,
    pub(super) base_values: BTreeMap<String, f64>,
    pub(super) base_bindings: BTreeMap<String, NativeParamBinding>,
    pub(in crate::native_runner) base_discrete: BTreeMap<String, (NativeParamBinding, Value)>,
    pub(super) audio_commands: BTreeMap<Endpoint, Vec<crate::protocol::RuntimeAudioCommand>>,
    pub(super) active_endpoints: BTreeSet<Endpoint>,
    active_keys: BTreeSet<String>,
    active_endpoint_keys: BTreeMap<Endpoint, BTreeSet<String>>,
    yielded: BTreeMap<ModulationSourceId, (String, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum HeldValue {
    NumericDelta(f64),
    DiscreteNormalized(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct HeldSource {
    pub(super) binding: NativeParamBinding,
    /// The binding's key classified when the source bound it.
    pub(super) target: (TargetValueKind, TargetMode, Endpoint),
    pub(super) value: HeldValue,
    pub(super) normalized: Option<f64>,
    pub(super) transient_audio: bool,
}

impl ModulationProcessState {
    pub(super) fn set_sample(
        &mut self,
        runner: &NativeRunner,
        source: ModulationSourceId,
        binding: NativeParamBinding,
        normalized: f64,
    ) -> bool {
        let Some(target) = classify_key(&binding.key) else {
            return self.clear_source(source);
        };
        let (value_kind, mode, _) = target;
        let normalized = normalized.clamp(0.0, 1.0);
        self.yielded.remove(&source);
        let value = if mode == TargetMode::Numeric && value_kind == TargetValueKind::Numeric {
            let base = *self
                .base_values
                .entry(binding.key.clone())
                .or_insert_with(|| persistent_base_value(runner, &binding));
            self.base_bindings
                .entry(binding.key.clone())
                .or_insert_with(|| binding.clone());
            HeldValue::NumericDelta(numeric_sample(runner, &binding, normalized) - base)
        } else {
            self.base_discrete
                .entry(binding.key.clone())
                .or_insert_with(|| (binding.clone(), current_discrete_value(runner, &binding)));
            HeldValue::DiscreteNormalized(normalized)
        };
        let next = HeldSource {
            binding,
            target,
            value,
            normalized: Some(normalized),
            transient_audio: false,
        };
        let key = next.binding.key.clone();
        let rivals = self.held_sources(&key, Some(source));
        for rival in &rivals {
            self.clear_source(*rival);
        }
        if self.sources.get(&source) == Some(&next) {
            return !rivals.is_empty();
        }
        let previous = self.sources.get(&source).cloned();
        self.mark_source_change(previous.as_ref(), Some(&next));
        if let Some(previous) = previous.as_ref() {
            self.remove_source_key(previous.binding.key.as_str(), source);
        }
        self.sources.insert(source, next);
        self.source_keys
            .entry(key.clone())
            .or_default()
            .insert(source);
        self.mark_key_active(&key);
        true
    }

    pub(super) fn set_lfo(
        &mut self,
        source: ModulationSourceId,
        lfo: &super::super::NativeLinkLfo,
        sub_pulse: u8,
    ) -> Result<bool, String> {
        let Some(binding) = lfo.target.as_ref().filter(|_| lfo.enabled) else {
            return Ok(self.clear_source(source));
        };
        let bound = self
            .sources
            .get(&source)
            .is_some_and(|held| held.binding == *binding);
        if !bound && !is_live_link_lfo_target(&binding.key) {
            return Ok(self.clear_source(source));
        }
        let (min, max) = super::process_values::user_binding_range(binding)
            .ok_or_else(|| format!("LFO target `{}` has no numeric range", binding.key))?;
        let period = lfo_period_pulses(&lfo.period).max(1);
        let steps = super::super::lfo_sub_pulse::lfo_steps_per_pulse(period);
        let sub_pulse = if steps > 1 { u32::from(sub_pulse) } else { 0 };
        let phase = f64::from(lfo.phase_pulses * steps + sub_pulse) / f64::from(period * steps);
        let mut delta = f64::from(realtime_engine::sine::sin_turns(phase as f32))
            * 0.5
            * f64::from(lfo.depth_pct)
            / 100.0
            * (max - min);
        if binding.invert {
            delta = -delta;
        }
        let value = HeldValue::NumericDelta(delta);
        if let Some(held) = self.sources.get_mut(&source).filter(|_| bound) {
            if held.value == value {
                return Ok(false);
            }
            held.value = value;
            self.dirty_keys.insert(binding.key.clone());
            return Ok(true);
        }
        let Some(target) = classify_key(&binding.key) else {
            return Ok(self.clear_source(source));
        };
        let next = HeldSource {
            binding: binding.clone(),
            target,
            value,
            normalized: None,
            transient_audio: true,
        };
        let key = next.binding.key.clone();
        let changed = self.sources.get(&source) != Some(&next);
        if changed {
            let previous = self.sources.get(&source).cloned();
            self.mark_source_change(previous.as_ref(), Some(&next));
            if let Some(previous) = previous.as_ref() {
                self.remove_source_key(previous.binding.key.as_str(), source);
            }
        }
        self.sources.insert(source, next);
        self.source_keys
            .entry(key.clone())
            .or_default()
            .insert(source);
        self.mark_key_active(&key);
        Ok(changed)
    }

    pub(super) fn clear_source(&mut self, source: ModulationSourceId) -> bool {
        let Some(previous) = self.sources.remove(&source) else {
            return false;
        };
        self.mark_source_change(Some(&previous), None);
        self.remove_source_key(previous.binding.key.as_str(), source);
        true
    }

    fn mark_source_change(&mut self, previous: Option<&HeldSource>, next: Option<&HeldSource>) {
        for held in previous.into_iter().chain(next) {
            self.dirty_keys.insert(held.binding.key.clone());
            if !held.transient_audio {
                self.dirty_persistent_keys.insert(held.binding.key.clone());
            }
        }
    }

    /// Where `key` lands: as its sources classified it when they bound it, else classified now.
    pub(super) fn key_endpoint(&self, key: &str) -> Option<Endpoint> {
        self.source_keys
            .get(key)
            .into_iter()
            .flatten()
            .find_map(|source| self.sources.get(source))
            .map(|held| held.target.2.clone())
            .or_else(|| classify_key(key).map(|(_, _, endpoint)| endpoint))
    }

    /// The share of its range a held (non-LFO) source sits at.
    pub(in crate::native_runner) fn held_normalized(
        &self,
        source: ModulationSourceId,
    ) -> Option<f64> {
        self.sources.get(&source).and_then(|held| held.normalized)
    }

    pub(in crate::native_runner) fn has_source(&self, source: ModulationSourceId) -> bool {
        self.sources.contains_key(&source)
    }

    pub(super) fn active_keys_for_endpoint(
        &self,
        endpoint: &Endpoint,
    ) -> Option<&BTreeSet<String>> {
        self.active_endpoint_keys.get(endpoint)
    }

    /// A manual edit owns `key` from now on: the held sources on it let go and the value they
    /// held over is forgotten, so the edit is what plays; LFOs keep adding on top. True when an
    /// LFO still rides the key, so recomposing it sends the edited value.
    pub(in crate::native_runner) fn yield_key_to_edit(&mut self, key: &str) -> bool {
        for held in self.held_sources(key, None) {
            if let Some(normalized) = self.sources.get(&held).and_then(|held| held.normalized) {
                self.yielded.insert(held, (key.into(), normalized));
            }
            self.clear_source(held);
        }
        self.base_values.remove(key);
        self.base_bindings.remove(key);
        self.base_discrete.remove(key);
        self.remove_key_if_unused(key);
        let lfo = self.source_keys.contains_key(key);
        if lfo {
            self.dirty_keys.insert(key.into());
        }
        lfo
    }

    /// Marks the keys with a source under `prefix` dirty, so the next dirty step plays them again.
    pub(super) fn mark_source_keys_under_dirty(&mut self, prefix: &str) {
        for key in self
            .source_keys
            .keys()
            .filter(|key| key.starts_with(prefix))
        {
            self.dirty_keys.insert(key.clone());
            self.dirty_persistent_keys.insert(key.clone());
        }
    }

    pub(super) fn keys_under(&self, prefix: &str) -> Vec<String> {
        let mut keys = self
            .source_keys
            .keys()
            .chain(self.base_values.keys())
            .chain(self.base_discrete.keys())
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect::<Vec<_>>();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// The held (non-LFO) sources on `key`, other than `except`.
    fn held_sources(
        &self,
        key: &str,
        except: Option<ModulationSourceId>,
    ) -> Vec<ModulationSourceId> {
        self.source_keys
            .get(key)
            .into_iter()
            .flatten()
            .copied()
            .filter(|source| Some(*source) != except)
            .filter(|source| {
                self.sources
                    .get(source)
                    .is_some_and(|held| !held.transient_audio)
            })
            .collect()
    }

    /// The value the held source on `key` plays, LFOs aside; None when nothing holds it.
    pub(in crate::native_runner) fn held_value(
        &self,
        key: &str,
        curve: crate::native_menu::NumberCurve,
    ) -> Option<Value> {
        let source = self.held_sources(key, None).pop()?;
        let held = self.sources.get(&source)?;
        Some(match held.value {
            HeldValue::NumericDelta(delta) => Value::from(super::process_values::canonical_clamp(
                held.binding.min,
                held.binding.max,
                self.base_values.get(key).copied()? + delta,
            )),
            HeldValue::DiscreteNormalized(normalized) => {
                super::value::quantize_binding_value(normalized as f32, &held.binding, curve)
            }
        })
    }

    pub(in crate::native_runner) fn persistent_behavior_config_overrides(
        &self,
        layer_index: usize,
    ) -> BTreeMap<String, Value> {
        self.base_discrete
            .iter()
            .filter_map(|(key, (_, value))| {
                let (index, field) = parse_layer_behavior_config_binding_key(key)?;
                (index == layer_index).then(|| (field.into(), value.clone()))
            })
            .collect()
    }

    #[cfg(test)]
    pub(super) fn overlay_for_key(&self, key: &str) -> bool {
        self.sources.values().any(|held| {
            held.binding.key == key
                && matches!(held.value, HeldValue::NumericDelta(_))
                && held.transient_audio
                && is_live_link_lfo_target(key)
        })
    }

    pub(super) fn sync_lfos(&mut self, runner: &NativeRunner) -> Result<bool, String> {
        let mut changed = false;
        for (index, lfo) in runner.link_lfos.iter().enumerate() {
            let source = ModulationSourceId::global_lfo(index)
                .map_err(|error| format!("invalid global LFO source: {error:?}"))?;
            if runner.transport.transport == super::super::RuntimeTransportState::Stopped {
                changed |= self.clear_source(source);
                continue;
            }
            let should_refresh = runner.transport.transport
                == super::super::RuntimeTransportState::Playing
                || self.sources.get(&source).is_some_and(|held| {
                    lfo.target
                        .as_ref()
                        .is_some_and(|target| target.key == held.binding.key)
                });
            if should_refresh {
                changed |= self.set_lfo(source, lfo, runner.transport.lfo_sub_pulse)?;
            } else {
                changed |= self.clear_source(source);
            }
        }
        Ok(changed)
    }

    pub(super) fn clear_lfo_sources(&mut self) {
        let lfo_sources = self
            .sources
            .keys()
            .copied()
            .filter(|source| source.is_global_lfo())
            .collect::<Vec<_>>();
        for source in lfo_sources {
            self.clear_source(source);
        }
    }

    /// True when `source` last let go of `key` to a manual edit while sitting at `normalized`.
    pub(in crate::native_runner) fn yielded_at(
        &self,
        source: ModulationSourceId,
        key: &str,
        normalized: f64,
    ) -> bool {
        self.yielded
            .get(&source)
            .is_some_and(|(yielded_key, at)| yielded_key == key && *at == normalized)
    }

    fn remove_source_key(&mut self, key: &str, source: ModulationSourceId) {
        let remove_key = self.source_keys.get_mut(key).is_some_and(|sources| {
            sources.remove(&source);
            sources.is_empty()
        });
        if remove_key {
            self.source_keys.remove(key);
            self.remove_key_if_unused(key);
        }
    }

    pub(super) fn remove_key_if_unused(&mut self, key: &str) {
        if !self.source_keys.contains_key(key)
            && !self.base_values.contains_key(key)
            && !self.base_discrete.contains_key(key)
        {
            self.remove_active_key(key);
        }
    }

    fn mark_key_active(&mut self, key: &str) {
        if !self.active_keys.insert(key.into()) {
            return;
        }
        let Some((_, _, endpoint)) = classify_key(key) else {
            return;
        };
        self.active_endpoint_keys
            .entry(endpoint.clone())
            .or_default()
            .insert(key.into());
        self.active_endpoints.insert(endpoint);
    }

    fn remove_active_key(&mut self, key: &str) {
        if !self.active_keys.remove(key) {
            return;
        }
        let Some((_, _, endpoint)) = classify_key(key) else {
            return;
        };
        let remove_endpoint = self
            .active_endpoint_keys
            .get_mut(&endpoint)
            .is_some_and(|keys| {
                keys.remove(key);
                keys.is_empty()
            });
        if remove_endpoint {
            self.active_endpoint_keys.remove(&endpoint);
            self.active_endpoints.remove(&endpoint);
        }
    }
}
