//! What a script can do: every input that has a say in when a layer steps and where it is.

use super::*;

/// Every length a Step Rate and a Scan Unit can have, in 24ths of a quarter.
pub(super) const LENGTHS: [u64; 12] = [2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96];
/// The lengths the Rate page's columns set.
pub(super) const TILE_LENGTHS: [u64; 8] = [3, 4, 6, 8, 12, 16, 24, 48];
pub(super) const WORLDS: [&str; 8] = [
    "sequencer",
    "euclid",
    "looper",
    "raindrops",
    "keys",
    "none",
    "volumes",
    "waveform",
];

/// A layer's scan settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scan {
    pub(super) on: bool,
    pub(super) columns: bool,
    pub(super) unit: u64,
    pub(super) dir: ScanDirection,
    pub(super) sections: usize,
    pub(super) repeat: bool,
}

/// One edit of a layer's scan settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Edit {
    On(bool),
    Columns(bool),
    Unit(u64),
    Dir(ScanDirection),
    Sections(usize),
    Repeat(bool),
}

impl Edit {
    pub(super) fn put_in(self, scan: &mut Scan) {
        match self {
            Self::On(on) => scan.on = on,
            Self::Columns(columns) => scan.columns = columns,
            Self::Unit(unit) => scan.unit = unit,
            Self::Dir(dir) => scan.dir = dir,
            Self::Sections(sections) => scan.sections = sections,
            Self::Repeat(repeat) => scan.repeat = repeat,
        }
    }
}

/// What makes a Launch action: its tile, with All held, an Aux click or a Faders tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum By {
    Tile,
    All,
    Aux,
    Fader,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Pulses(u32),
    Rate(usize, u64),
    Scan(usize, Edit),
    LaunchAt(LaunchAt),
    Launch(usize, LaunchAction, By),
    /// The Scan Dir tile of the Launch page, with Shift one back, and with All held.
    DirTile(usize, bool, bool),
    /// A Rate page tile, in the Shift view for the Scan Unit.
    RateTile(usize, u64, bool),
    Pick(usize, &'static str),
    Restart(usize),
    /// A Build setting of the world the layer plays.
    Setting(usize, &'static str, i32),
    Prepare(usize, bool),
    Select(usize),
    Bpm(i32),
    Swing(u8, u8),
    PlayKey,
    Stop,
    SingleStep,
    LoadPatch,
    MidiStart,
    MidiContinue,
    MidiStop,
    Resync,
    /// System's Sync: on for an external clock.
    Sync(bool),
}

impl Act {
    /// The one layer the act is about.
    pub(super) fn layer(self) -> Option<usize> {
        match self {
            Self::Launch(_, _, By::All) | Self::DirTile(_, _, true) => None,
            Self::Rate(layer, _)
            | Self::Scan(layer, _)
            | Self::Launch(layer, ..)
            | Self::DirTile(layer, ..)
            | Self::RateTile(layer, ..)
            | Self::Pick(layer, _)
            | Self::Restart(layer)
            | Self::Setting(layer, ..)
            | Self::Prepare(layer, _)
            | Self::Select(layer) => Some(layer),
            _ => None,
        }
    }
}
