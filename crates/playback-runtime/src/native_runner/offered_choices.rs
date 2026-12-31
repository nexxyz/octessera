//! What a bound control sweeps: the choices or the range its setting offers now. For most settings
//! these never change and the binding's own copy stands; the few whose choices follow another
//! setting are asked here, from the settings, since the rows may still wait to catch up.

use super::fx_param_specs::{fx_param_spec, fx_slot_param_key};
use super::modulation::keys::parse_instrument_binding_key;
use super::sound_listening::parse_listen_to_key;
use super::{NativeParamBinding, NativeRunner};
use crate::native_menu::{drum_voice_labels, fx_param_offered, gate_ms_offered, NOTE_GATE_MS};
use std::borrow::Cow;

impl NativeRunner {
    pub(super) fn binding_as_offered<'a>(
        &self,
        binding: &'a NativeParamBinding,
    ) -> Cow<'a, NativeParamBinding> {
        let key = binding.key.as_str();
        let mut offered = Cow::Borrowed(binding);
        if binding.kind == "enum" {
            if let Some(options) = self.dependent_choices(key) {
                offered.to_mut().options = options;
            }
        } else if let Some((min, max)) = self.dependent_range(key) {
            let offered = offered.to_mut();
            (offered.min, offered.max) = (Some(min), Some(max));
        }
        offered
    }

    fn dependent_choices(&self, key: &str) -> Option<Vec<String>> {
        if let Some(layer) = parse_listen_to_key(key) {
            return self.listen_to_choices(layer);
        }
        let (index, field) = parse_instrument_binding_key(key)?;
        let instrument = self.instruments.get(index)?;
        (field == "drum.voice").then(|| drum_voice_labels(&instrument.drum_config))
    }

    fn dependent_range(&self, key: &str) -> Option<(f64, f64)> {
        if let Some((index, "gateMs")) = parse_instrument_binding_key(key) {
            let (min, max) = gate_ms_offered(self.instruments.get(index)?.kind);
            return Some((f64::from(min), f64::from(max)));
        }
        if !key.ends_with(".depthMs") {
            return None;
        }
        let (_, slot_type, params, field) = self.fx_slot_for_key(key)?;
        let row = fx_param_offered(slot_type, params, fx_param_spec(slot_type, field)?);
        Some((f64::from(row.min), f64::from(row.max)))
    }
}

/// The widest range the row `key` ever offers, for a row whose range follows another setting and
/// for every FX number: what its binding keeps, so Range Min and Range Max reach all of it.
pub(super) fn whole_range(key: &str) -> Option<(f64, f64)> {
    if let Some((_, "gateMs")) = parse_instrument_binding_key(key) {
        return Some((0.0, f64::from(NOTE_GATE_MS.1)));
    }
    let (fx_type, field) = fx_slot_param_key(key)?;
    let spec = fx_param_spec(fx_type, field)?;
    Some((f64::from(spec.min), f64::from(spec.max)))
}

/// The row whose range the row `key` bounds: a modulation delay's Base sets how far its Depth goes.
pub(super) fn row_bounded_by(key: &str) -> Option<String> {
    let slot = key.strip_suffix(".baseMs")?;
    Some(format!("{slot}.depthMs"))
}
