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

impl InstrumentType {
    pub const fn is_midi(self) -> bool {
        matches!(self, Self::Midi | Self::MidiDrum)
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
