platform_core::wire_name_enum! {
    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    pub enum InstrumentType {
        None => "none",
        Synth => "synth",
        Fm => "fm",
        Pluck => "pluck",
        Drum => "drum",
        Sampler => "sampler",
        Midi => "midi",
        MidiDrum => "midi_drum",
    }
}

/// Each instrument type with the saved block that holds its own settings: its keys are
/// `instruments.N.<block>.*`.
pub(super) const INSTRUMENT_TYPE_BLOCKS: [(InstrumentType, &str); 7] = [
    (InstrumentType::Synth, "synth"),
    (InstrumentType::Fm, "fm"),
    (InstrumentType::Pluck, "pluck"),
    (InstrumentType::Drum, "drum"),
    (InstrumentType::Sampler, "sample"),
    (InstrumentType::Midi, "midi"),
    (InstrumentType::MidiDrum, "midiDrum"),
];

impl InstrumentType {
    pub const fn is_midi(self) -> bool {
        matches!(self, Self::Midi | Self::MidiDrum)
    }

    /// The block holding this type's settings.
    pub(super) fn type_block(self) -> Option<&'static str> {
        INSTRUMENT_TYPE_BLOCKS
            .into_iter()
            .find_map(|(kind, block)| (kind == self).then_some(block))
    }

    /// The type whose block `block` is.
    pub(super) fn from_type_block(block: &str) -> Option<Self> {
        INSTRUMENT_TYPE_BLOCKS
            .into_iter()
            .find_map(|(kind, name)| (name == block).then_some(kind))
    }

    /// Whether this type's notes end on their own, with no note-off from the slot: an internal
    /// voice fades out or is stolen, and a MIDI Drum hit is a drum box's one-shot. Gate `Off` is
    /// offered only where they do; a MIDI Inst. note would hang until its note-off.
    pub const fn notes_end_on_their_own(self) -> bool {
        matches!(
            self,
            Self::Synth | Self::Fm | Self::Pluck | Self::Drum | Self::Sampler | Self::MidiDrum
        )
    }
}
