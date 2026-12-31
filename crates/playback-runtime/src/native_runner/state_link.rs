use super::delay_stamps::{DelayStamp, DelayStampTiles, DELAY_STAMP_COUNT, NO_DELAY_STAMP_TILES};
use super::lane_sources::{LANE_KIND_COUNT, LANE_SOURCE_COUNT};
use super::link_arp_pattern::ArpPattern;
use super::modulation::source::ModulationAxis;
use super::note_stamps::NoteStamps;
use super::*;
use platform_core::IntensityScale;

impl Default for NativeLinkLayer {
    fn default() -> Self {
        Self {
            scan_mode: ScanMode::None,
            scan_axis: ScanAxis::Columns,
            scan_unit: "1/8".into(),
            scan_direction: ScanDirection::Forward,
            scan_sections: 1,
            scan_mapping: ScanMapping::Continue,
            scan_lanes: ScanLanes::Poly,
            note_preview: true,
            activate: NativeLinkEvent::new(TriggerAction::NoteOn),
            stable: NativeLinkEvent::new(TriggerAction::None),
            deactivate: NativeLinkEvent::new(TriggerAction::NoteOff),
            delay_stamps: [DelayStamp::default(); DELAY_STAMP_COUNT],
            delay_stamp_tiles: NO_DELAY_STAMP_TILES,
            trigger_probability_mode: TriggerProbabilityMode::Full,
            trigger_probability_low_pct: 25,
            trigger_probability_high_pct: 75,
            always_note_off: true,
            seeded: false,
            lowest_note: 36,
            highest_note: 74,
            starting_note: 60,
            scale: "major_pentatonic".into(),
            root: "D".into(),
            out_of_range: RangeMode::Clamp,
            note_stamps: NoteStamps::default(),
            x_steps: 0,
            y_steps: 1,
            intensity: IntensityScale::default(),
            lanes: default_lanes(),
            arp: NativeLinkArp::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NativeLinkLayer {
    pub(crate) scan_mode: ScanMode,
    pub(crate) scan_axis: ScanAxis,
    pub(crate) scan_unit: String,
    pub(crate) scan_direction: ScanDirection,
    pub(crate) scan_sections: u8,
    pub(crate) scan_mapping: ScanMapping,
    pub(crate) scan_lanes: ScanLanes,
    pub(crate) note_preview: bool,
    pub(crate) activate: NativeLinkEvent,
    pub(crate) stable: NativeLinkEvent,
    pub(crate) deactivate: NativeLinkEvent,
    pub(crate) delay_stamps: [DelayStamp; DELAY_STAMP_COUNT],
    pub(crate) delay_stamp_tiles: DelayStampTiles,
    pub(crate) trigger_probability_mode: TriggerProbabilityMode,
    pub(crate) trigger_probability_low_pct: u8,
    pub(crate) trigger_probability_high_pct: u8,
    pub(crate) always_note_off: bool,
    pub(crate) seeded: bool,
    pub(crate) lowest_note: u8,
    pub(crate) highest_note: u8,
    pub(crate) starting_note: u8,
    pub(crate) scale: String,
    pub(crate) root: String,
    pub(crate) out_of_range: RangeMode,
    pub(crate) note_stamps: NoteStamps,
    /// The scale degrees a column and a row add to a tile's pitch.
    pub(crate) x_steps: i32,
    pub(crate) y_steps: i32,
    /// The Amount and Offset a tile's intensity is turned with.
    pub(crate) intensity: IntensityScale,
    /// The value lanes, by the `ModulationAxis` they follow and their `LaneKind`.
    pub(crate) lanes: [[NativeValueLane; LANE_KIND_COUNT]; LANE_SOURCE_COUNT],
    pub(crate) arp: NativeLinkArp,
}

/// What a tile's Activate, Stable or Deactivate event plays: on which instrument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeLinkEvent {
    pub(crate) slot: usize,
    pub(crate) action: TriggerAction,
}

/// The highest Intensity Amount, in percent.
pub(crate) const MAX_INTENSITY_AMOUNT_PCT: u8 = 200;

/// The lanes a layer starts with: all off, but each tile's intensity plays as its velocity, so a
/// tile at the default intensity plays at the base velocity, and the pitch wheel bends over the
/// whole Bend Range.
fn default_lanes() -> [[NativeValueLane; LANE_KIND_COUNT]; LANE_SOURCE_COUNT] {
    let whole = |lane| NativeValueLane {
        enabled: true,
        from: 0,
        to: 127,
        ..lane
    };
    let kinds = [
        NativeValueLane::velocity_default(),
        NativeValueLane::filter_cutoff_default(),
        NativeValueLane::filter_resonance_default(),
        NativeValueLane::bend_default(),
    ];
    let [velocity, cutoff, resonance, bend] = kinds;
    ModulationAxis::ALL.map(|source| match source {
        ModulationAxis::Intensity => [whole(velocity), cutoff, resonance, bend],
        ModulationAxis::PitchWheel => [velocity, cutoff, resonance, whole(bend)],
        _ => kinds,
    })
}

pub(super) const GLOBAL_LFO_COUNT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeLinkArp {
    pub(crate) mode: ArpMode,
    pub(crate) speed: ArpSpeed,
    pub(crate) timing: ArpTiming,
    pub(crate) gate_pct: u8,
    pub(crate) octave_spread: u8,
    pub(crate) pattern: ArpPattern,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeLinkLfo {
    pub(super) enabled: bool,
    pub(super) target: Option<NativeParamBinding>,
    pub(super) period: String,
    pub(super) depth_pct: u8,
    pub(super) phase_pulses: u32,
}

#[derive(Clone, Debug)]
pub(super) struct DelayedRoutedEvents {
    /// Where on the layer's warped clock it lands.
    pub(super) due: u64,
    /// The routing that queued it, for a later Off of its tile to drop it.
    pub(super) routing: u64,
    pub(super) events: Vec<super::link_events::LinkEvent>,
    /// The tile of the live key whose Retrig copy this is: letting it go drops the copy.
    pub(super) live_tile: Option<super::live_keys::LiveTile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeValueLane {
    pub(crate) enabled: bool,
    pub(crate) from: u8,
    pub(crate) to: u8,
    pub(crate) grid_offset: i32,
    pub(crate) curve: LaneCurve,
}

platform_core::wire_name_enum! {
    /// How a value lane maps grid position to value: straight, or squared for a gentler start.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum LaneCurve {
        Linear => "linear",
        Curve => "curve",
    }
}

impl Default for NativeLinkArp {
    fn default() -> Self {
        Self {
            mode: ArpMode::None,
            speed: ArpSpeed::default(),
            timing: ArpTiming::default(),
            gate_pct: 80,
            octave_spread: 0,
            pattern: ArpPattern::default(),
        }
    }
}

impl Default for NativeLinkLfo {
    fn default() -> Self {
        Self {
            enabled: false,
            target: None,
            period: "1/1".into(),
            depth_pct: 100,
            phase_pulses: 0,
        }
    }
}

impl NativeLinkLayer {
    pub(super) fn event(&self, kind: platform_core::TileTriggerKind) -> &NativeLinkEvent {
        match kind {
            platform_core::TileTriggerKind::Activate => &self.activate,
            platform_core::TileTriggerKind::Stable => &self.stable,
            platform_core::TileTriggerKind::Deactivate => &self.deactivate,
        }
    }
}

impl NativeLinkEvent {
    fn new(action: TriggerAction) -> Self {
        Self { slot: 0, action }
    }
}

impl NativeValueLane {
    pub(super) fn velocity_default() -> Self {
        Self {
            enabled: false,
            from: 1,
            to: 127,
            grid_offset: 0,
            curve: LaneCurve::Linear,
        }
    }

    pub(super) fn filter_cutoff_default() -> Self {
        Self {
            enabled: false,
            from: 20,
            to: 127,
            grid_offset: 0,
            curve: LaneCurve::Linear,
        }
    }

    /// Pitch bend as a CC value: 64 is no bend, so 32 to 96 spans half the slot's Bend Range.
    pub(super) fn bend_default() -> Self {
        Self {
            enabled: false,
            from: 32,
            to: 96,
            grid_offset: 0,
            curve: LaneCurve::Linear,
        }
    }

    pub(super) fn filter_resonance_default() -> Self {
        Self {
            enabled: false,
            from: 10,
            to: 90,
            grid_offset: 0,
            curve: LaneCurve::Linear,
        }
    }
}
