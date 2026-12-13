use super::super::{NativeParamBinding, NativeRunner, Value};
use super::process_sources::{HeldValue, ModulationProcessState};
use super::target::{TargetMode, TargetValueKind};

pub(super) fn canonical_binding_range(binding: &NativeParamBinding) -> Option<(f64, f64)> {
    let min = binding.min?;
    let max = binding.max?;
    Some((min.min(max), min.max(max)))
}

pub(super) fn user_binding_range(binding: &NativeParamBinding) -> Option<(f64, f64)> {
    let min = binding.user_min.or(binding.min)?;
    let max = binding.user_max.or(binding.max)?;
    Some((min.min(max), min.max(max)))
}

pub(super) fn canonical_clamp(min: Option<f64>, max: Option<f64>, value: f64) -> f64 {
    match (min, max) {
        (Some(min), Some(max)) => value.clamp(min.min(max), min.max(max)),
        _ => value,
    }
}

pub(in crate::native_runner) fn persistent_base_value(
    runner: &NativeRunner,
    binding: &NativeParamBinding,
) -> f64 {
    super::process_audio::audio_base_value(runner, &binding.key)
        .or_else(|| {
            super::keys::parse_layer_behavior_config_binding_key(&binding.key).and_then(
                |(index, field)| {
                    runner
                        .layer_behavior_config(index)
                        .get(field)
                        .and_then(Value::as_f64)
                },
            )
        })
        .or_else(|| runner.menu.number_for_key(&binding.key).map(f64::from))
        .or_else(|| canonical_binding_range(binding).map(|(min, _)| min))
        .unwrap_or(0.0)
}

pub(super) fn current_discrete_value(runner: &NativeRunner, binding: &NativeParamBinding) -> Value {
    if binding.kind == "number" {
        return runner
            .menu
            .number_for_key(&binding.key)
            .map(Value::from)
            .unwrap_or(Value::Null);
    }
    runner
        .menu
        .value_for_key(&binding.key)
        .map(|value| {
            if binding.kind == "bool" {
                Value::Bool(value == "true")
            } else {
                Value::String(value)
            }
        })
        .unwrap_or(Value::Null)
}

pub(super) fn numeric_sample(
    runner: &NativeRunner,
    binding: &NativeParamBinding,
    normalized: f64,
) -> f64 {
    let Some((min, max)) = user_binding_range(binding) else {
        return super::process_audio::audio_base_value(runner, &binding.key).unwrap_or(0.0);
    };
    let curve = runner.menu.curve_for_key(&binding.key);
    super::value::curved_binding_value(normalized, (min, max), curve).clamp(min, max)
}

/// The whole menu step a modulated value is saved as; the engine gets the value itself.
pub(super) fn stepped_binding_value(binding: &NativeParamBinding, value: f64) -> f64 {
    match binding.step.filter(|step| *step > 0.0) {
        Some(step) => canonical_clamp(binding.min, binding.max, (value / step).round() * step),
        None => value,
    }
}

/// The sources on one key, summed: what the held sources add, what the LFOs add, and the held
/// choice of a choice or toggle target, each with the binding of the first source that set it.
pub(super) struct KeySources<'a> {
    pub(super) held: Option<(&'a NativeParamBinding, f64)>,
    pub(super) lfo: Option<(&'a NativeParamBinding, f64)>,
    pub(super) choice: Option<(&'a NativeParamBinding, f64)>,
}

impl ModulationProcessState {
    pub(super) fn key_sources(&self, key: &str) -> KeySources<'_> {
        let mut sums = KeySources {
            held: None,
            lfo: None,
            choice: None,
        };
        for source in self.source_keys.get(key).into_iter().flatten() {
            let Some(source) = self.sources.get(source) else {
                continue;
            };
            let (value_kind, mode, _) = &source.target;
            match source.value {
                HeldValue::NumericDelta(delta)
                    if *mode == TargetMode::Numeric && *value_kind == TargetValueKind::Numeric =>
                {
                    let sum = if source.transient_audio {
                        &mut sums.lfo
                    } else {
                        &mut sums.held
                    };
                    sum.get_or_insert((&source.binding, 0.0)).1 += delta;
                }
                HeldValue::DiscreteNormalized(normalized)
                    if !source.transient_audio
                        && (*mode != TargetMode::Numeric
                            || *value_kind != TargetValueKind::Numeric) =>
                {
                    sums.choice = Some((&source.binding, normalized));
                }
                _ => {}
            }
        }
        sums
    }

    /// The value the held sources on `key` play: their sum over the value they found there.
    pub(super) fn held_sum_value(
        &self,
        runner: &NativeRunner,
        key: &str,
        (binding, delta): (&NativeParamBinding, f64),
    ) -> f64 {
        let base = self
            .base_values
            .get(key)
            .copied()
            .unwrap_or_else(|| persistent_base_value(runner, binding));
        canonical_clamp(binding.min, binding.max, base + delta)
    }

    /// The value `key` plays with its LFOs on top of `held`, the held sources' value, or else of
    /// the value the key is kept at.
    pub(super) fn lfo_sum_value(
        &self,
        runner: &NativeRunner,
        key: &str,
        held: Option<f64>,
        (binding, delta): (&NativeParamBinding, f64),
    ) -> f64 {
        let under = held
            .or_else(|| self.base_values.get(key).copied())
            .or_else(|| {
                self.base_discrete
                    .get(key)
                    .and_then(|(_, value)| value.as_f64())
            })
            .unwrap_or_else(|| super::process_audio::audio_base_value(runner, key).unwrap_or(0.0));
        canonical_clamp(binding.min, binding.max, under + delta)
    }
}
