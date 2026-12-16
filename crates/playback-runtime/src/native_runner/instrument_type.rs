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

/// The saved blocks that hold one instrument type's own settings, each type's under its name.
pub(super) const INSTRUMENT_TYPE_BLOCKS: [&str; 7] =
    ["synth", "fm", "pluck", "drum", "sample", "midi", "midiDrum"];

impl InstrumentType {
    pub const fn is_midi(self) -> bool {
        matches!(self, Self::Midi | Self::MidiDrum)
    }

    /// The block holding this type's settings: its keys are `instruments.N.<block>.*`.
    pub(super) const fn type_block(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Synth => Some("synth"),
            Self::Fm => Some("fm"),
            Self::Pluck => Some("pluck"),
            Self::Drum => Some("drum"),
            Self::Sampler => Some("sample"),
            Self::Midi => Some("midi"),
            Self::MidiDrum => Some("midiDrum"),
        }
    }

    /// The type whose block `block` is.
    pub(super) fn from_type_block(block: &str) -> Option<Self> {
        [
            Self::Synth,
            Self::Fm,
            Self::Pluck,
            Self::Drum,
            Self::Sampler,
            Self::Midi,
            Self::MidiDrum,
        ]
        .into_iter()
        .find(|kind| kind.type_block() == Some(block))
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
