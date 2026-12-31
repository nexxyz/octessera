use super::super::target_curve::target_curve;
use super::super::{NativeParamBinding, NativeRunner};
use super::process_sources::{HeldValue, ModulationProcessState};
use super::target::{TargetMode, TargetValueKind};

pub(super) fn user_binding_range(binding: &NativeParamBinding) -> Option<(f64, f64)> {
    let min = binding.user_min.or(binding.min)?;
    let max = binding.user_max.or(binding.max)?;
    Some((f64::from(min.min(max)), f64::from(min.max(max))))
}

pub(super) fn canonical_clamp(min: Option<i32>, max: Option<i32>, value: f64) -> f64 {
    match (min, max) {
        (Some(min), Some(max)) => value.clamp(f64::from(min.min(max)), f64::from(min.max(max))),
        _ => value,
    }
}

pub(super) fn numeric_sample(
    runner: &NativeRunner,
    binding: &NativeParamBinding,
    normalized: f64,
) -> f64 {
    let Some((min, max)) = user_binding_range(binding) else {
        return super::process_audio::audio_base_value(runner, &binding.key).unwrap_or(0.0);
    };
    let curve = target_curve(&binding.key);
    super::value::curved_binding_value(normalized, (min, max), curve).clamp(min, max)
}

/// The whole menu step a held value is played and saved as.
fn stepped_binding_value(binding: &NativeParamBinding, value: f64) -> f64 {
    match binding.step.filter(|step| *step > 0).map(f64::from) {
        Some(step) => canonical_clamp(binding.min, binding.max, (value / step).round() * step),
        None => value,
    }
}

/// The sources on one key: the value the held source sets, what the LFOs add, and the held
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
            let numeric = *mode == TargetMode::Numeric && *value_kind == TargetValueKind::Numeric;
            match source.value {
                HeldValue::NumericDelta(delta) if numeric && source.transient_audio => {
                    sums.lfo.get_or_insert((&source.binding, 0.0)).1 += delta;
                }
                HeldValue::Numeric(value) if numeric && !source.transient_audio => {
                    sums.held.get_or_insert((&source.binding, value));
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

    /// The value `key` plays with its LFOs on top of `held`, the held source's value, or else of
    /// the value the key is set to.
    pub(super) fn lfo_sum_value(
        &self,
        runner: &NativeRunner,
        key: &str,
        held: Option<f64>,
        (binding, delta): (&NativeParamBinding, f64),
    ) -> f64 {
        let under = held
            .unwrap_or_else(|| super::process_audio::audio_base_value(runner, key).unwrap_or(0.0));
        canonical_clamp(binding.min, binding.max, under + delta)
    }
}

/// The value a held source plays: what it set, inside its binding's range, on the whole menu
/// step that is saved, so saving, loading or letting go never moves the sound.
pub(super) fn held_played_value((binding, value): (&NativeParamBinding, f64)) -> f64 {
    stepped_binding_value(binding, canonical_clamp(binding.min, binding.max, value))
}
