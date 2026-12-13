use super::super::NativeRunner;
use super::process_application::{apply_composed_audio_commands, ComposedAudioApplication};
use super::process_audio::audio_base_value;
use super::process_sources::{HeldValue, ModulationProcessState};
use super::process_values::{canonical_clamp, persistent_base_value};
use super::target::{TargetMode, TargetValueKind};
use super::tempo::{is_tempo_key, TEMPO_KEYS};
use std::collections::{BTreeMap, BTreeSet};

impl ModulationProcessState {
    /// A step in which only LFOs moved: their keys play again on top of what the held sources
    /// hold. Nothing held changed, so nothing is saved, shown on a row or applied to a behavior.
    pub(super) fn process_transient(&mut self, runner: &mut NativeRunner) {
        let dirty_keys = std::mem::take(&mut self.dirty_keys);
        let mut endpoints = BTreeSet::new();
        let mut audio_values = BTreeMap::new();
        let mut tempo_lfo = Vec::new();
        for key in &dirty_keys {
            let Some(endpoint) = self.key_endpoint(key) else {
                continue;
            };
            let mut held = None;
            let mut lfo = None;
            for source in self.source_keys.get(key).into_iter().flatten() {
                let Some(source) = self.sources.get(source) else {
                    continue;
                };
                let (value_kind, mode, _) = &source.target;
                let HeldValue::NumericDelta(delta) = source.value else {
                    continue;
                };
                if *mode != TargetMode::Numeric || *value_kind != TargetValueKind::Numeric {
                    continue;
                }
                let sum = if source.transient_audio {
                    &mut lfo
                } else {
                    &mut held
                };
                sum.get_or_insert((&source.binding, 0.0)).1 += delta;
            }
            let held = held.map(|(binding, delta)| {
                let base = self
                    .base_values
                    .get(key)
                    .copied()
                    .unwrap_or_else(|| persistent_base_value(runner, binding));
                canonical_clamp(binding.min, binding.max, base + delta)
            });
            let played = match lfo {
                Some((binding, delta)) => {
                    let persistent = held
                        .or_else(|| self.base_values.get(key).copied())
                        .or_else(|| {
                            self.base_discrete
                                .get(key)
                                .and_then(|(_, value)| value.as_f64())
                        })
                        .unwrap_or_else(|| audio_base_value(runner, key).unwrap_or(0.0));
                    let value = canonical_clamp(binding.min, binding.max, persistent + delta);
                    if is_tempo_key(key) {
                        tempo_lfo.push((key.as_str(), value));
                    }
                    Some(value)
                }
                None => held,
            };
            if let Some(value) = played {
                audio_values.insert(key.clone(), value);
            }
            endpoints.insert(endpoint);
        }
        for key in TEMPO_KEYS {
            if dirty_keys.contains(key) {
                let value = tempo_lfo.iter().find(|(lfo_key, _)| *lfo_key == key);
                runner.set_tempo_lfo(key, value.map(|(_, value)| *value));
            }
        }
        self.cleanup_base_state(false, &dirty_keys);
        apply_composed_audio_commands(
            self,
            runner,
            ComposedAudioApplication {
                endpoints,
                transient_endpoints: &BTreeSet::new(),
                audio_values: &audio_values,
                resolved: &BTreeMap::new(),
                changed_keys: &BTreeSet::new(),
                force: false,
            },
        );
    }
}
