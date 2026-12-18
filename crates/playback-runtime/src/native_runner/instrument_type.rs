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

    /// Whether this type plays a pitch bend: every type but Off and MIDI Drum. A MIDI Inst.
    /// bends only while its MIDI output is on; callers check that.
    pub const fn can_bend(self) -> bool {
        match self {
            Self::Synth | Self::Fm | Self::Pluck | Self::Drum | Self::Sampler | Self::Midi => true,
            Self::None | Self::MidiDrum => false,
        }
    }

    /// Whether this type strikes: its notes are hits with no hold, a Drum or MIDI Drum.
    pub const fn strikes(self) -> bool {
        match self {
            Self::Drum | Self::MidiDrum => true,
            Self::None | Self::Synth | Self::Fm | Self::Pluck | Self::Sampler | Self::Midi => false,
        }
    }

    /// Whether this type is an internal pitched oscillator voice: Synth, FM or Pluck.
    pub const fn is_pitched_voice(self) -> bool {
        match self {
            Self::Synth | Self::Fm | Self::Pluck => true,
            Self::None | Self::Drum | Self::Sampler | Self::Midi | Self::MidiDrum => false,
        }
    }

    /// Whether this type sounds in the internal engine, through its mixer and bus FX: every type
    /// but Off and the MIDI ones.
    pub const fn sounds_internally(self) -> bool {
        match self {
            Self::Synth | Self::Fm | Self::Pluck | Self::Drum | Self::Sampler => true,
            Self::None | Self::Midi | Self::MidiDrum => false,
        }
    }

    /// Whether this type plays a pad per tile (a drum voice, a sample, a drum note) rather than
    /// a pitch: Drum, Sampler or MIDI Drum.
    pub const fn plays_pads(self) -> bool {
        match self {
            Self::Drum | Self::Sampler | Self::MidiDrum => true,
            Self::None | Self::Synth | Self::Fm | Self::Pluck | Self::Midi => false,
        }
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

    /// The type a voice field (`fm.ratio`, `sample.slots.0.loop`, `midi.channel`) belongs to.
    pub(super) fn from_voice_field(field: &str) -> Option<Self> {
        Self::from_type_block(field.split_once('.')?.0)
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
