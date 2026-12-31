use super::super::{NativeParamBinding, NativeRunner, Value};
use super::audio::is_live_link_lfo_target;
use super::process_values::numeric_sample;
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
    pub(super) audio_commands: BTreeMap<Endpoint, Vec<crate::protocol::RuntimeAudioCommand>>,
    pub(super) endpoint_keys: BTreeMap<Endpoint, BTreeSet<String>>,
    yielded: BTreeMap<ModulationSourceId, (String, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum HeldValue {
    Numeric(f64),
    /// What an LFO adds; the other two are what a held source sets.
    NumericDelta(f64),
    DiscreteNormalized(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct HeldSource {
    pub(super) binding: NativeParamBinding,
    /// Where the binding's key lands, looked up when the source bound it.
    pub(super) endpoint: Endpoint,
    pub(super) value: HeldValue,
    pub(super) normalized: Option<f64>,
}

impl HeldSource {
    fn is_lfo(&self) -> bool {
        matches!(self.value, HeldValue::NumericDelta(_))
    }
}

impl ModulationProcessState {
    pub(super) fn set_sample(
        &mut self,
        runner: &NativeRunner,
        source: ModulationSourceId,
        binding: NativeParamBinding,
        normalized: f64,
    ) -> bool {
        let Some((value_kind, mode, endpoint)) = classify_key(&binding.key) else {
            return self.clear_source(source);
        };
        let normalized = normalized.clamp(0.0, 1.0);
        self.yielded.remove(&source);
        let value = if mode == TargetMode::Numeric && value_kind == TargetValueKind::Numeric {
            HeldValue::Numeric(numeric_sample(runner, &binding, normalized))
        } else {
            HeldValue::DiscreteNormalized(normalized)
        };
        let next = HeldSource {
            binding,
            endpoint,
            value,
            normalized: Some(normalized),
        };
        let rivals = self.held_sources(&next.binding.key, Some(source));
        for rival in &rivals {
            self.clear_source(*rival);
        }
        if self.sources.get(&source) == Some(&next) {
            return !rivals.is_empty();
        }
        self.bind_source(source, next);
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
        let Some((_, _, endpoint)) = classify_key(&binding.key) else {
            return Ok(self.clear_source(source));
        };
        let next = HeldSource {
            binding: binding.clone(),
            endpoint,
            value,
            normalized: None,
        };
        self.bind_source(source, next);
        Ok(true)
    }

    /// Puts `source` where `next` holds it, off the key it was on.
    fn bind_source(&mut self, source: ModulationSourceId, next: HeldSource) {
        self.clear_source(source);
        self.mark_source_dirty(&next);
        let key = &next.binding.key;
        self.source_keys
            .entry(key.clone())
            .or_default()
            .insert(source);
        self.endpoint_keys
            .entry(next.endpoint.clone())
            .or_default()
            .insert(key.clone());
        self.sources.insert(source, next);
    }

    pub(super) fn clear_source(&mut self, source: ModulationSourceId) -> bool {
        let Some(previous) = self.sources.remove(&source) else {
            return false;
        };
        self.mark_source_dirty(&previous);
        let key = &previous.binding.key;
        if remove_member(&mut self.source_keys, key, &source) {
            remove_member(&mut self.endpoint_keys, &previous.endpoint, key);
        }
        true
    }

    fn mark_source_dirty(&mut self, held: &HeldSource) {
        self.dirty_keys.insert(held.binding.key.clone());
        if !held.is_lfo() {
            self.dirty_persistent_keys.insert(held.binding.key.clone());
        }
    }

    /// Where `key` lands: as its sources classified it when they bound it, else classified now.
    pub(super) fn key_endpoint(&self, key: &str) -> Option<Endpoint> {
        self.source_keys
            .get(key)
            .into_iter()
            .flatten()
            .find_map(|source| self.sources.get(source))
            .map(|held| held.endpoint.clone())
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

    /// A manual edit owns `key` from now on: the held sources on it let go, so the edit is what
    /// plays; LFOs keep adding on top. True when an
    /// LFO still rides the key, so recomposing it sends the edited value.
    pub(in crate::native_runner) fn yield_key_to_edit(&mut self, key: &str) -> bool {
        for held in self.held_sources(key, None) {
            if let Some(normalized) = self.sources.get(&held).and_then(|held| held.normalized) {
                self.yielded.insert(held, (key.into(), normalized));
            }
            self.clear_source(held);
        }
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
        self.source_keys
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect()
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
            .filter(|source| self.sources.get(source).is_some_and(|held| !held.is_lfo()))
            .collect()
    }

    /// The value the held source on `key` plays, LFOs aside; None when nothing holds it.
    pub(in crate::native_runner) fn held_value(
        &self,
        runner: &NativeRunner,
        key: &str,
        curve: crate::native_menu::NumberCurve,
    ) -> Option<Value> {
        let source = self.held_sources(key, None).pop()?;
        let held = self.sources.get(&source)?;
        Some(match held.value {
            HeldValue::Numeric(value) => Value::from(super::process_values::canonical_clamp(
                held.binding.min,
                held.binding.max,
                value,
            )),
            HeldValue::NumericDelta(_) => return None,
            HeldValue::DiscreteNormalized(normalized) => {
                let offered = runner.binding_as_offered(&held.binding);
                super::value::quantize_binding_value(normalized as f32, &offered, curve)
            }
        })
    }

    #[cfg(test)]
    pub(super) fn overlay_for_key(&self, key: &str) -> bool {
        self.sources
            .values()
            .any(|held| held.binding.key == key && held.is_lfo() && is_live_link_lfo_target(key))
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
}

/// Takes `member` out of the set at `key`, and the set with its last one; true when that was it.
fn remove_member<K: Ord, V: Ord>(sets: &mut BTreeMap<K, BTreeSet<V>>, key: &K, member: &V) -> bool {
    let emptied = sets.get_mut(key).is_some_and(|members| {
        members.remove(member);
        members.is_empty()
    });
    if emptied {
        sets.remove(key);
    }
    emptied
}
