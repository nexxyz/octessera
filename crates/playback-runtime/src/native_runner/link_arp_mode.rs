use serde::{Serialize, Serializer};

platform_core::wire_name_enum! {
    /// How the Link arp orders and spreads the notes it takes.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum ArpMode {
        None => "none",
        Direct => "direct",
        Up => "up",
        Down => "down",
        Bounce => "bounce",
        OutsideIn => "outside_in",
        Rotating => "rotating",
        Random => "random",
        OctaveSpread => "octave_spread",
        ChordStrike => "chord_strike",
        Strum => "strum",
        Custom => "custom",
    }
}

/// How fast the Arp plays its turns: a note value, counted in half clock pulses so 1/64 fits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ArpSpeed(u8);

impl ArpSpeed {
    pub(crate) const ALL: [Self; 13] = [
        Self(3),
        Self(4),
        Self(6),
        Self(8),
        Self(12),
        Self(16),
        Self(24),
        Self(32),
        Self(48),
        Self(64),
        Self(96),
        Self(128),
        Self(192),
    ];

    pub(crate) const fn wire_name(self) -> &'static str {
        match self.0 {
            3 => "1/64",
            4 => "1/32T",
            6 => "1/32",
            8 => "1/16T",
            16 => "1/8T",
            24 => "1/8",
            32 => "1/4T",
            48 => "1/4",
            64 => "1/2T",
            96 => "1/2",
            128 => "1/1T",
            192 => "1/1",
            _ => "1/16",
        }
    }

    pub(crate) fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|speed| speed.wire_name() == value)
    }

    /// One turn's length on the layer's warped clock, in queue positions.
    pub(super) fn positions(self) -> u64 {
        u64::from(self.0) * super::link_step_span::POSITIONS_PER_PULSE / 2
    }

    /// One turn's length at `bpm`.
    pub(super) fn duration(self, bpm: f64) -> std::time::Duration {
        std::time::Duration::from_secs_f64(
            f64::from(self.0) * 30.0 / (bpm.max(1.0) * crate::runtime::PPQN),
        )
    }
}

impl Default for ArpSpeed {
    fn default() -> Self {
        Self(12)
    }
}

impl Serialize for ArpSpeed {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
    }
}

platform_core::wire_name_enum! {
    /// Where the Arp's turns fall: on the layer's clock, or from the first key into an empty pool.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub(crate) enum ArpTiming {
        #[default]
        Synced => "synced",
        Free => "free",
    }
}
