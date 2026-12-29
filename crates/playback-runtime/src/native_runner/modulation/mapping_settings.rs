//! Patch settings outside the layers, instruments and FX that a mapping may still move because
//! they shape the music: an LFO's Enabled, Period and Depth, the Invert of a
//! MIDI CC In slot, a layer X/Y slot or a Faders side, the XY pad's Inverts, Glide and
//! Release, the Transpose page's Bend Glide and the Launch page's Launch At. A mapped value applies like a menu edit,
//! without restarting a source: an LFO takes its new settings at its next step, a mapping's
//! Invert and the XY pad theirs at the source's next value.

use super::super::launch::LAUNCH_AT_KEY;
use super::super::play_pages::faders::FADER_COUNT;
use super::super::played_bends::{BEND_GLIDE_KEY, MAX_BEND_GLIDE_MS};
use super::super::{normalize_xy_smoothing_ms, LaunchAt, NativeParamBinding, NativeRunner, Value};
use super::source::{ModulationAxis, ModulationSourceId};
use super::target::TargetValueKind;
use super::value::{apply_bool_value, apply_string_value, apply_u8_value};
use crate::timing_units::LFO_PERIOD_OPTIONS;

/// One mapping setting a key names.
enum Setting {
    LfoEnabled(usize),
    LfoPeriod(usize),
    LfoDepth(usize),
    MidiCcInvert(usize),
    LayerAxisInvert {
        layer: usize,
        axis: ModulationAxis,
        slot: usize,
    },
    FaderInvert {
        column: usize,
        shifted: bool,
    },
    XyInvert {
        x_axis: bool,
    },
    XyGlide,
    XyRelease,
    BendGlide,
    LaunchAt,
}

impl Setting {
    fn parse(key: &str) -> Option<Self> {
        if let Some((index, field)) = indexed(key, "linkLfos.") {
            ModulationSourceId::global_lfo(index).ok()?;
            return match field {
                "enabled" => Some(Self::LfoEnabled(index)),
                "period" => Some(Self::LfoPeriod(index)),
                "depthPct" => Some(Self::LfoDepth(index)),
                _ => None,
            };
        }
        if let Some((slot, "invert")) = indexed(key, "midiCc.") {
            return ModulationSourceId::midi_cc(slot)
                .is_ok()
                .then_some(Self::MidiCcInvert(slot));
        }
        match key {
            "play.xy.invertX" => return Some(Self::XyInvert { x_axis: true }),
            "play.xy.invertY" => return Some(Self::XyInvert { x_axis: false }),
            "play.xy.smoothingMs" => return Some(Self::XyGlide),
            "play.xy.release" => return Some(Self::XyRelease),
            BEND_GLIDE_KEY => return Some(Self::BendGlide),
            LAUNCH_AT_KEY => return Some(Self::LaunchAt),
            _ => {}
        }
        if let Some((column, field)) = indexed(key, "play.faders.") {
            let shifted = match field {
                "invert" => false,
                "shiftInvert" => true,
                _ => return None,
            };
            return (column < FADER_COUNT).then_some(Self::FaderInvert { column, shifted });
        }
        let (layer, lane) = indexed(key, "layers.")?;
        let (axis, rest) = lane.strip_prefix("paramMods.")?.split_once('.')?;
        let axis = ModulationAxis::from_wire_name(axis)?;
        let slot = rest.strip_suffix(".invert")?.parse().ok()?;
        ModulationSourceId::layer_axis(layer, axis, slot).ok()?;
        Some(Self::LayerAxisInvert { layer, axis, slot })
    }

    fn kind(&self) -> TargetValueKind {
        match self {
            Self::LfoPeriod(_) | Self::XyRelease | Self::LaunchAt => TargetValueKind::Enum,
            Self::LfoDepth(_) | Self::XyGlide | Self::BendGlide => TargetValueKind::Numeric,
            Self::LfoEnabled(_)
            | Self::MidiCcInvert(_)
            | Self::LayerAxisInvert { .. }
            | Self::FaderInvert { .. }
            | Self::XyInvert { .. } => TargetValueKind::Bool,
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
                    layer
                        .param_mods
                        .slots_mut(axis)
                        .get_mut(slot)
                        .is_some_and(|binding| set_invert(binding.as_mut(), &value))
                })
            }
            Setting::FaderInvert { column, shifted } => set_invert(
                self.faders.sliders[column][usize::from(shifted)].as_mut(),
                &value,
            ),
            Setting::XyInvert { x_axis } => {
                let invert = if x_axis {
                    &mut self.xy.invert_x
                } else {
                    &mut self.xy.invert_y
                };
                apply_bool_value(invert, value)
            }
            Setting::XyGlide => value.as_f64().is_some_and(|ms| {
                let ms = normalize_xy_smoothing_ms(ms.round().max(0.0) as u64);
                let changed = self.xy.smoothing_ms != ms;
                self.xy.smoothing_ms = ms;
                changed
            }),
            Setting::BendGlide => value.as_f64().is_some_and(|ms| {
                let ms = ms.round().clamp(0.0, f64::from(MAX_BEND_GLIDE_MS)) as u16;
                let changed = self.played_bends.glide_ms != ms;
                self.played_bends.glide_ms = ms;
                changed
            }),
            Setting::LaunchAt => {
                let at = value.as_str().and_then(LaunchAt::from_wire_name);
                at.is_some_and(|at| std::mem::replace(&mut self.launch_at, at) != at)
            }
            Setting::XyRelease => apply_string_value(
                &mut self.xy.release,
                value,
                &["sample-hold", "reset-center"],
            ),
        };
        Some(changed)
    }
}

/// An Invert needs a binding to flip; without one it stays off.
fn set_invert(binding: Option<&mut NativeParamBinding>, value: &Value) -> bool {
    binding.is_some_and(|binding| apply_bool_value(&mut binding.invert, value.clone()))
}
