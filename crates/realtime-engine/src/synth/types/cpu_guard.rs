//! CPU Guard's settings: its modes, and the start loads a board's audio profile gives Auto.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceStealingMode {
    None,
    Fixed32,
    Fixed64,
    AutoSoft,
    AutoBalanced,
    AutoHard,
}

impl VoiceStealingMode {
    /// Every mode, in the CPU Guard row's order.
    pub const ALL: [Self; 6] = [
        Self::Fixed32,
        Self::Fixed64,
        Self::AutoSoft,
        Self::AutoBalanced,
        Self::AutoHard,
        Self::None,
    ];

    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fixed32 => "fixed32",
            Self::Fixed64 => "fixed64",
            Self::AutoSoft => "auto-soft",
            Self::AutoBalanced => "auto-balanced",
            Self::AutoHard => "auto-hard",
        }
    }

    pub fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.wire_name() == value)
    }
}

impl Serialize for VoiceStealingMode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
    }
}

/// What a board's audio profile sets for one Perf. Mode, for the engine's lifetime: the render
/// loads above which CPU Guard Weak, Medium and Strong start shedding voices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoStartLoads {
    pub soft_start: f32,
    pub balanced_start: f32,
    pub hard_start: f32,
}

/// In Latency each board's start loads sit below the render ratio where it first underran in the
/// load ramps: 0.79 on the Raspberry, 0.89 on the Orange. In Capacity all three sit below the
/// worker utilization where the factory patch first missed quanta, about 0.73 on both boards, but
/// heavy-FX patches missed from 0.60: there only Strong starts below the first miss, Medium starts
/// at it and Weak above it, so those two meet a miss first, which cuts at once and lowers the
/// start load.
impl AutoStartLoads {
    /// The Raspberry's Latency start loads, the earliest of every board and mode.
    pub const RASPBERRY_LATENCY: Self = Self {
        soft_start: 0.76,
        balanced_start: 0.66,
        hard_start: 0.62,
    };
    /// The Orange's Latency start loads; the desktop simulator plays as the Orange there.
    pub const ORANGE_LATENCY: Self = Self {
        soft_start: 0.86,
        balanced_start: 0.76,
        hard_start: 0.72,
    };
    /// Both boards' Capacity start loads.
    pub const CAPACITY: Self = Self {
        soft_start: 0.70,
        balanced_start: 0.60,
        hard_start: 0.56,
    };
}
