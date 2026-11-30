use serde::{Serialize, Serializer};

/// How the Link arp orders and spreads the notes it takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ArpMode {
    None,
    Direct,
    Up,
    Down,
    Bounce,
    OutsideIn,
    Rotating,
    Random,
    OctaveSpread,
    ChordStrike,
    Strum,
}

impl ArpMode {
    pub(crate) const ALL: [Self; 11] = [
        Self::None,
        Self::Direct,
        Self::Up,
        Self::Down,
        Self::Bounce,
        Self::OutsideIn,
        Self::Rotating,
        Self::Random,
        Self::OctaveSpread,
        Self::ChordStrike,
        Self::Strum,
    ];

    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Direct => "direct",
            Self::Up => "up",
            Self::Down => "down",
            Self::Bounce => "bounce",
            Self::OutsideIn => "outside_in",
            Self::Rotating => "rotating",
            Self::Random => "random",
            Self::OctaveSpread => "octave_spread",
            Self::ChordStrike => "chord_strike",
            Self::Strum => "strum",
        }
    }

    pub(crate) fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.wire_name() == value)
    }
}

impl Serialize for ArpMode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
    }
}

/// How fast the Arp plays its turns: a note value, counted in half clock pulses so 1/64 fits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ArpSpeed(u8);

impl ArpSpeed {
    pub(crate) const ALL: [Self; 11] = [
        Self(3),
        Self(4),
        Self(6),
        Self(8),
        Self(12),
        Self(16),
        Self(24),
        Self(32),
        Self(48),
        Self(96),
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
            96 => "1/2",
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

/// Where the Arp's turns fall: on the layer's clock, or from the first key into an empty pool.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum ArpTiming {
    #[default]
    Synced,
    Free,
}

impl ArpTiming {
    pub(crate) const ALL: [Self; 2] = [Self::Synced, Self::Free];

    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::Synced => "synced",
            Self::Free => "free",
        }
    }

    pub(crate) fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|timing| timing.wire_name() == value)
    }
}

impl Serialize for ArpTiming {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
    }
}
