use super::{bool_item, group, number_item, InstrumentMenuConfig, NativeMenuItem};

pub(super) fn midi_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    group(
        "MIDI Inst.",
        vec![
            bool_item(
                "Enabled",
                format!("{prefix}.midi.enabled"),
                config.slot.midi_enabled,
            ),
            number_item(
                "Channel",
                format!("{prefix}.midi.channel"),
                i32::from(config.slot.midi_channel),
                1,
                16,
                1,
            ),
            number_item(
                "Velocity",
                format!("{prefix}.midi.velocity"),
                i32::from(config.slot.midi_velocity),
                1,
                127,
                1,
            ),
        ],
    )
}
