//! What a bound control sweeps: the choices or the range its setting offers now. For most settings
//! these never change and the binding's own copy stands; the few whose choices follow another
//! setting are asked here, from the settings, since the rows may still wait to catch up.

use super::fx_param_specs::fx_param_spec;
use super::modulation::keys::parse_instrument_binding_key;
use super::sound_listening::parse_listen_to_key;
use super::{NativeParamBinding, NativeRunner};
use crate::native_menu::{drum_voice_labels, fx_param_offered};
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
        } else if let Some(max) = self.dependent_max(key) {
            offered.to_mut().max = Some(max);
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

    fn dependent_max(&self, key: &str) -> Option<f64> {
        if !key.ends_with(".depthMs") {
            return None;
        }
        let (_, slot_type, params, field) = self.fx_slot_for_key(key)?;
        let row = fx_param_offered(slot_type, params, fx_param_spec(slot_type, field)?);
        Some(f64::from(row.max))
    }
}

/// The row whose range the row `key` bounds: a modulation delay's Base sets how far its Depth goes.
pub(super) fn row_bounded_by(key: &str) -> Option<String> {
    let slot = key.strip_suffix(".baseMs")?;
    Some(format!("{slot}.depthMs"))
}
