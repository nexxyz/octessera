use platform_core::{BUS_COUNT as FX_BUS_COUNT, INSTRUMENT_COUNT};

pub(crate) const FX_BUS_SLOT_OPTIONS: &[&str] = &[
    "none",
    "tremolo",
    "delay",
    "vibrato",
    "chorus",
    "flanger",
    "filter_lfo",
    "wah",
    "vinyl",
    "eq",
    "compressor",
    "reverb",
    "glitch",
    "auto_pan",
    "duck",
    "gate",
    "filter_follow",
    "vocoder",
    "saturator",
    "distortion",
    "bitcrusher",
];

pub(crate) const GLOBAL_FX_SLOT_OPTIONS: &[&str] = &[
    "none",
    "vinyl",
    "eq",
    "compressor",
    "saturator",
    "distortion",
    "bitcrusher",
];

pub(crate) fn is_valid_fx_bus_slot_type(slot_type: &str) -> bool {
    FX_BUS_SLOT_OPTIONS.contains(&slot_type)
}

pub(crate) fn is_valid_global_fx_slot_type(slot_type: &str) -> bool {
    GLOBAL_FX_SLOT_OPTIONS.contains(&slot_type)
}

pub(super) fn fx_source_options(bus_index: usize) -> Vec<String> {
    let mut options: Vec<String> = (0..INSTRUMENT_COUNT)
        .map(|index| format!("I{}", index + 1))
        .collect();
    options.extend(
        (0..FX_BUS_COUNT)
            .filter(|index| *index != bus_index)
            .map(|index| format!("B{}", index + 1)),
    );
    options
}
