use super::*;

impl Default for NativeLinkLayer {
    fn default() -> Self {
        Self {
            scan_mode: ScanMode::None,
            scan_axis: ScanAxis::Columns,
            scan_unit: "1/16".into(),
            scan_direction: ScanDirection::Forward,
            scan_sections: 1,
            scan_lanes: ScanLanes::Poly,
            note_preview: true,
            live_slot: 0,
            activate_slot: 0,
            activate_action: TriggerAction::NoteOn,
            activate_timing: LinkEventTiming::default(),
            stable_slot: 0,
            stable_action: TriggerAction::None,
            stable_timing: LinkEventTiming::default(),
            deactivate_slot: 0,
            deactivate_action: TriggerAction::NoteOff,
            deactivate_timing: LinkEventTiming::default(),
            trigger_probability_mode: TriggerProbabilityMode::Full,
            trigger_probability_low_pct: 25,
            trigger_probability_high_pct: 75,
            trigger_probability_note_offs: false,
            seeded: false,
            lowest_note: 36,
            highest_note: 74,
            starting_note: 60,
            scale: "major_pentatonic".into(),
            root: "D".into(),
            out_of_range: RangeMode::Clamp,
            x_pitch_enabled: true,
            x_pitch_steps: 0,
            x_pitch_restart_each_section: false,
            y_pitch_enabled: true,
            y_pitch_steps: 1,
            y_pitch_restart_each_section: false,
            x_velocity: NativeValueLane::velocity_default(),
            x_filter_cutoff: NativeValueLane::filter_cutoff_default(),
            x_filter_resonance: NativeValueLane::filter_resonance_default(),
            y_velocity: NativeValueLane::velocity_default(),
            y_filter_cutoff: NativeValueLane::filter_cutoff_default(),
            y_filter_resonance: NativeValueLane::filter_resonance_default(),
            arp: NativeLinkArp::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeLinkLayer {
    pub(super) scan_mode: ScanMode,
    pub(super) scan_axis: ScanAxis,
    pub(super) scan_unit: String,
    pub(super) scan_direction: ScanDirection,
    pub(super) scan_sections: u8,
    pub(super) scan_lanes: ScanLanes,
    pub(super) note_preview: bool,
    /// The instrument the layer's live presses play, `usize::MAX` for none.
    pub(super) live_slot: usize,
    pub(super) activate_slot: usize,
    pub(super) activate_action: TriggerAction,
    pub(super) activate_timing: LinkEventTiming,
    pub(super) stable_slot: usize,
    pub(super) stable_action: TriggerAction,
    pub(super) stable_timing: LinkEventTiming,
    pub(super) deactivate_slot: usize,
    pub(super) deactivate_action: TriggerAction,
    pub(super) deactivate_timing: LinkEventTiming,
    pub(super) trigger_probability_mode: TriggerProbabilityMode,
    pub(super) trigger_probability_low_pct: u8,
    pub(super) trigger_probability_high_pct: u8,
    pub(super) trigger_probability_note_offs: bool,
    pub(super) seeded: bool,
    pub(super) lowest_note: u8,
    pub(super) highest_note: u8,
    pub(super) starting_note: u8,
    pub(super) scale: String,
    pub(super) root: String,
    pub(super) out_of_range: RangeMode,
    pub(super) x_pitch_enabled: bool,
    pub(super) x_pitch_steps: i32,
    pub(super) x_pitch_restart_each_section: bool,
    pub(super) y_pitch_enabled: bool,
    pub(super) y_pitch_steps: i32,
    pub(super) y_pitch_restart_each_section: bool,
    pub(super) x_velocity: NativeValueLane,
    pub(super) x_filter_cutoff: NativeValueLane,
    pub(super) x_filter_resonance: NativeValueLane,
    pub(super) y_velocity: NativeValueLane,
    pub(super) y_filter_cutoff: NativeValueLane,
    pub(super) y_filter_resonance: NativeValueLane,
    pub(super) arp: NativeLinkArp,
}

pub(super) const GLOBAL_LFO_COUNT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NativeLinkArp {
    pub(super) mode: ArpMode,
    pub(super) step_interval_steps: u8,
    pub(super) note_length_ms: u16,
    pub(super) gate_pct: u8,
    pub(super) octave_spread: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeLinkLfo {
    pub(super) enabled: bool,
    pub(super) target: Option<NativeParamBinding>,
    pub(super) period: String,
    pub(super) depth_pct: u8,
    pub(super) phase_pulses: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct LinkEventTiming {
    pub(super) delay: crate::timing_units::LinkDelay,
    pub(super) retrigger_count: u8,
}

#[derive(Clone, Debug)]
pub(super) struct DelayedRoutedEvents {
    /// Where on the layer's warped clock it lands, and the span of the step that queued it.
    pub(super) due: u64,
    pub(super) span: super::link_step_span::StepSpan,
    /// The routing that queued it, for a later Off of its tile to drop it.
    pub(super) routing: u64,
    pub(super) events: RoutedMusicalEvents,
    /// What holds the live key whose Retrig copy this is: its key-up drops it.
    pub(super) live_finger: Option<super::live_keys::LiveFinger>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NativeValueLane {
    pub(super) enabled: bool,
    pub(super) from: u8,
    pub(super) to: u8,
    pub(super) grid_offset: i32,
    pub(super) curve: LaneCurve,
}

/// How a value lane maps grid position to value: straight, or squared for a gentler start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LaneCurve {
    Linear,
    Curve,
}

impl LaneCurve {
    pub(crate) const ALL: [Self; 2] = [Self::Linear, Self::Curve];

    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Curve => "curve",
        }
    }

    pub(crate) fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|curve| curve.wire_name() == value)
    }
}

impl serde::Serialize for LaneCurve {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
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
}

impl Default for NativeLinkArp {
    fn default() -> Self {
        Self {
            mode: ArpMode::None,
            step_interval_steps: 1,
            note_length_ms: 120,
            gate_pct: 80,
            octave_spread: 0,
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
        }
    }
}
