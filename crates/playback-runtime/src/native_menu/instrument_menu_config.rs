use super::voice::InstrumentMenuConfig;
use super::NativeMenuConfig;

pub(super) fn instrument_menu_config<'a>(
    config: &NativeMenuConfig<'a>,
    index: usize,
    label: String,
) -> InstrumentMenuConfig<'a> {
    InstrumentMenuConfig {
        index,
        label,
        slot: &config.instruments[index],
        sample_availability: &config.instrument_sample_availability[index],
        drum_voice: config.instrument_drum_selected_voices[index],
        sample_favourite_dirs: config.sample_favourite_dirs,
        sample_builtin_favourite_dirs: config.sample_builtin_favourite_dirs,
        sample_browser: config.sample_browser,
    }
}
