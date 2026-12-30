use super::delay_stamps::{DelayStamp, DelayStampTiles, DELAY_STAMP_COUNT, NO_DELAY_STAMP_TILES};
use super::lane_sources::{LaneKind, LANE_KIND_COUNT};
use super::link_arp_pattern::ArpPattern;
use super::modulation::source::ModulationAxis;
use super::note_stamps::NoteStamps;
use super::*;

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
            x: NativeLinkAxis::with_pitch_steps(0),
            y: NativeLinkAxis::with_pitch_steps(1),
            intensity: NativeLinkIntensity::default(),
            pitch_wheel: bending_wheel_lanes(),
            mod_wheel: wheel_lanes(),
            pressure: wheel_lanes(),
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
    pub(crate) x: NativeLinkAxis,
    pub(crate) y: NativeLinkAxis,
    pub(crate) intensity: NativeLinkIntensity,
    pub(crate) pitch_wheel: NativeWheelLanes,
    pub(crate) mod_wheel: NativeWheelLanes,
    pub(crate) pressure: NativeWheelLanes,
    pub(crate) arp: NativeLinkArp,
}

/// What a tile's Activate, Stable or Deactivate event plays: on which instrument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeLinkEvent {
    pub(crate) slot: usize,
    pub(crate) action: TriggerAction,
}

/// How a tile's column (X) or row (Y) shapes its pitch, velocity and filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeLinkAxis {
    pub(crate) pitch_steps: i32,
    pub(crate) velocity: NativeValueLane,
    pub(crate) filter_cutoff: NativeValueLane,
    pub(crate) filter_resonance: NativeValueLane,
    pub(crate) bend: NativeValueLane,
}

/// The highest Intensity Amount, in percent.
pub(crate) const MAX_INTENSITY_AMOUNT_PCT: u8 = 200;

/// How hard a tile's events play: its intensity, scaled by Amount and moved by Offset, through
/// lanes of the X/Y kinds but with no Grid Offs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeLinkIntensity {
    pub(crate) amount_pct: u8,
    pub(crate) offset: i32,
    pub(crate) velocity: NativeValueLane,
    pub(crate) filter_cutoff: NativeValueLane,
    pub(crate) filter_resonance: NativeValueLane,
    pub(crate) bend: NativeValueLane,
}

/// What a wheel of the layer's MIDI keyboard moves: a lane of each `LaneKind`, with no Grid Offs.
pub(crate) type NativeWheelLanes = [NativeValueLane; LANE_KIND_COUNT];

/// The lanes of a wheel nothing follows yet, with the ranges X and Y start from.
pub(crate) fn wheel_lanes() -> NativeWheelLanes {
    [
        NativeValueLane::velocity_default(),
        NativeValueLane::filter_cutoff_default(),
        NativeValueLane::filter_resonance_default(),
        NativeValueLane::bend_default(),
    ]
}

/// The lanes of a pitch wheel: it bends over the whole Bend Range.
pub(crate) fn bending_wheel_lanes() -> NativeWheelLanes {
    let mut lanes = wheel_lanes();
    lanes[LaneKind::Bend as usize] = NativeValueLane {
        enabled: true,
        from: 0,
        to: 127,
        ..NativeValueLane::bend_default()
    };
    lanes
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

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeParamBinding {
    pub(super) key: String,
    pub(super) label: Option<String>,
    pub(super) kind: String,
    pub(super) min: Option<f64>,
    pub(super) max: Option<f64>,
    pub(super) step: Option<f64>,
    pub(super) user_min: Option<f64>,
    pub(super) user_max: Option<f64>,
    pub(super) options: Vec<String>,
    pub(super) invert: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeParamMods {
    pub(super) x: Vec<Option<NativeParamBinding>>,
    pub(super) y: Vec<Option<NativeParamBinding>>,
    pub(super) intensity: Vec<Option<NativeParamBinding>>,
    pub(super) pitch_wheel: Vec<Option<NativeParamBinding>>,
    pub(super) mod_wheel: Vec<Option<NativeParamBinding>>,
    pub(super) pressure: Vec<Option<NativeParamBinding>>,
}

impl NativeParamMods {
    /// The two slots that follow `axis`.
    pub(super) fn slots(&self, axis: ModulationAxis) -> &[Option<NativeParamBinding>] {
        match axis {
            ModulationAxis::X => &self.x,
            ModulationAxis::Y => &self.y,
            ModulationAxis::Intensity => &self.intensity,
            ModulationAxis::PitchWheel => &self.pitch_wheel,
            ModulationAxis::ModWheel => &self.mod_wheel,
            ModulationAxis::Pressure => &self.pressure,
        }
    }

    pub(super) fn slots_mut(
        &mut self,
        axis: ModulationAxis,
    ) -> &mut Vec<Option<NativeParamBinding>> {
        match axis {
            ModulationAxis::X => &mut self.x,
            ModulationAxis::Y => &mut self.y,
            ModulationAxis::Intensity => &mut self.intensity,
            ModulationAxis::PitchWheel => &mut self.pitch_wheel,
            ModulationAxis::ModWheel => &mut self.mod_wheel,
            ModulationAxis::Pressure => &mut self.pressure,
        }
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

impl NativeLinkAxis {
    fn with_pitch_steps(pitch_steps: i32) -> Self {
        Self {
            pitch_steps,
            velocity: NativeValueLane::velocity_default(),
            filter_cutoff: NativeValueLane::filter_cutoff_default(),
            filter_resonance: NativeValueLane::filter_resonance_default(),
            bend: NativeValueLane::bend_default(),
        }
    }
}

impl Default for NativeLinkIntensity {
    /// Each tile's intensity as its velocity, so a tile at the default intensity plays at the
    /// base velocity.
    fn default() -> Self {
        Self {
            amount_pct: 100,
            offset: 0,
            velocity: NativeValueLane {
                enabled: true,
                from: 0,
                to: 127,
                grid_offset: 0,
                curve: LaneCurve::Linear,
            },
            filter_cutoff: NativeValueLane::filter_cutoff_default(),
            filter_resonance: NativeValueLane::filter_resonance_default(),
            bend: NativeValueLane::bend_default(),
        }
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

impl Default for NativeParamMods {
    fn default() -> Self {
        Self {
            x: vec![None, None],
            y: vec![None, None],
            intensity: vec![None, None],
            pitch_wheel: vec![None, None],
            mod_wheel: vec![None, None],
            pressure: vec![None, None],
        }
    }
}
