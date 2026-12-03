use super::{Value, INSTRUMENT_COUNT};
use crate::native_runner::midi_drum::NativeMidiDrum;
use crate::native_runner::{
    drum_config::drum_default_config, fm_default_config, pluck_default_config,
};

/// The shipped defaults list only the instrument blocks their slot's type uses; every other
/// block starts from its code default.
pub(super) fn default_missing_instrument_blocks_in_full_config(input: &mut Value) {
    let Some(instruments) = input
        .get_mut("runtimeConfig")
        .and_then(|runtime| runtime.get_mut("instruments"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    if instruments.len() != INSTRUMENT_COUNT {
        return;
    }
    for instrument in instruments {
        if let Some(instrument) = instrument.as_object_mut() {
            instrument.entry("fm").or_insert_with(fm_default_config);
            instrument
                .entry("pluck")
                .or_insert_with(pluck_default_config);
            instrument.entry("drum").or_insert_with(drum_default_config);
            instrument
                .entry("midiDrum")
                .or_insert_with(|| NativeMidiDrum::default().payload());
        }
    }
}
