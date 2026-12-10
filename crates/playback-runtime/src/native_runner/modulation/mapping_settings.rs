//! Patch settings outside the layers, instruments and FX that a mapping may still move because
//! they shape the music: Link's Vel Curve, an LFO's Enabled, Period and Depth, and the Invert of
//! a MIDI CC In slot or a layer X/Y slot. A mapped value applies like a menu edit, without
//! restarting a source; an LFO takes its new settings at its next step.

use super::super::velocity_curve::{velocity_curve_from_id, velocity_curve_id};
use super::super::{NativeParamBinding, NativeRunner, Value};
use super::source::ModulationAxis;
use super::target::TargetValueKind;
use super::value::{apply_bool_value, apply_string_value, apply_u8_value};
use crate::timing_units::LFO_PERIOD_OPTIONS;

/// One mapping setting a key names.
enum Setting {
    VelocityCurve,
    LfoEnabled(usize),
    LfoPeriod(usize),
    LfoDepth(usize),
    MidiCcInvert(usize),
    LayerAxisInvert {
        layer: usize,
        axis: ModulationAxis,
        slot: usize,
    },
}

impl Setting {
    fn parse(key: &str) -> Option<Self> {
        if key == "sound.velocityCurve" {
            return Some(Self::VelocityCurve);
        }
        if let Some((index, field)) = indexed(key, "linkLfos.") {
            return match field {
                "enabled" => Some(Self::LfoEnabled(index)),
                "period" => Some(Self::LfoPeriod(index)),
                "depthPct" => Some(Self::LfoDepth(index)),
                _ => None,
            };
        }
        if let Some((slot, "invert")) = indexed(key, "midiCc.") {
            return Some(Self::MidiCcInvert(slot));
        }
        let (layer, lane) = indexed(key, "layers.")?;
        let (axis, rest) = lane.strip_prefix("paramMods.")?.split_once('.')?;
        let axis = match axis {
            "x" => ModulationAxis::X,
            "y" => ModulationAxis::Y,
            _ => return None,
        };
        let slot = rest.strip_suffix(".invert")?.parse().ok()?;
        Some(Self::LayerAxisInvert { layer, axis, slot })
    }

    fn kind(&self) -> TargetValueKind {
        match self {
            Self::VelocityCurve | Self::LfoPeriod(_) => TargetValueKind::Enum,
            Self::LfoDepth(_) => TargetValueKind::Numeric,
            Self::LfoEnabled(_) | Self::MidiCcInvert(_) | Self::LayerAxisInvert { .. } => {
                TargetValueKind::Bool
            }
        }
    }
}

/// `prefix` then a plain index then the field: `linkLfos.2.depthPct` is `(2, "depthPct")`.
fn indexed<'a>(key: &'a str, prefix: &str) -> Option<(usize, &'a str)> {
    let (index, field) = key.strip_prefix(prefix)?.split_once('.')?;
    let parsed = index.parse::<usize>().ok()?;
    (index == parsed.to_string()).then_some((parsed, field))
}

/// The value kind of a mapping setting `key`, none for any other key.
pub(in crate::native_runner) fn mapping_setting_kind(key: &str) -> Option<TargetValueKind> {
    Setting::parse(key).map(|setting| setting.kind())
}

impl NativeRunner {
    /// Applies a mapped `value` to the mapping setting `key`: `None` when `key` names none,
    /// else whether it changed.
    pub(in crate::native_runner) fn apply_mapping_setting(
        &mut self,
        key: &str,
        value: Value,
    ) -> Option<bool> {
        let changed = match Setting::parse(key)? {
            Setting::VelocityCurve => {
                let curve = value
                    .as_str()
                    .map(velocity_curve_from_id)
                    .filter(|curve| value.as_str() == Some(velocity_curve_id(*curve)));
                let changed = curve.is_some_and(|curve| self.global_sound.velocity_curve != curve);
                if let Some(curve) = curve.filter(|_| changed) {
                    self.global_sound.velocity_curve = curve;
                    self.sync_engine_runtime_config();
                }
                changed
            }
            Setting::LfoEnabled(index) => self.link_lfos.get_mut(index).is_some_and(|lfo| {
                let on = value.as_bool().unwrap_or(false) && lfo.target.is_some();
                apply_bool_value(&mut lfo.enabled, Value::Bool(on))
            }),
            Setting::LfoPeriod(index) => self.link_lfos.get_mut(index).is_some_and(|lfo| {
                let previous = lfo.period.clone();
                let changed = apply_string_value(&mut lfo.period, value, LFO_PERIOD_OPTIONS);
                if changed {
                    lfo.phase_pulses = super::super::menu_apply::rescaled_lfo_phase(
                        lfo.phase_pulses,
                        &previous,
                        &lfo.period,
                    );
                }
                changed
            }),
            Setting::LfoDepth(index) => self
                .link_lfos
                .get_mut(index)
                .is_some_and(|lfo| apply_u8_value(&mut lfo.depth_pct, value, 100)),
            Setting::MidiCcInvert(slot) => self
                .midi_cc_mappings
                .get_mut(slot)
                .is_some_and(|mapping| set_invert(mapping.target.as_mut(), &value)),
            Setting::LayerAxisInvert { layer, axis, slot } => {
                self.layers.get_mut(layer).is_some_and(|layer| {
                    let lanes = match axis {
                        ModulationAxis::X => &mut layer.param_mods.x,
                        ModulationAxis::Y => &mut layer.param_mods.y,
                    };
                    lanes
                        .get_mut(slot)
                        .is_some_and(|binding| set_invert(binding.as_mut(), &value))
                })
            }
        };
        Some(changed)
    }
}

/// An Invert needs a binding to flip; without one it stays off.
fn set_invert(binding: Option<&mut NativeParamBinding>, value: &Value) -> bool {
    binding.is_some_and(|binding| apply_bool_value(&mut binding.invert, value.clone()))
}
