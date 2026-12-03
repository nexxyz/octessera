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
}
