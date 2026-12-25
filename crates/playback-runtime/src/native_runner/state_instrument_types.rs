use super::pad_assignment::NativePadAssignment;
use super::voice_param_rows::{SAMPLE_GAIN_ROW, SAMPLE_TUNE_ROW};
use super::*;

pub(super) fn default_sample_availability() -> Vec<Vec<NativeSampleAvailability>> {
    vec![vec![NativeSampleAvailability::Unknown; SAMPLE_SLOT_COUNT]; INSTRUMENT_COUNT]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeInstrumentSlot {
    pub(crate) kind: InstrumentType,
    pub(crate) note_behavior: NoteBehavior,
    pub(crate) auto_name: bool,
    pub(crate) name: String,
    pub(crate) volume: u8,
    pub(crate) pan_pos: u8,
    pub(crate) route: MixerRoute,
    pub(crate) selected_sample_slot: usize,
    pub(crate) sample_paths: Vec<Option<String>>,
    pub(crate) sample_playback: [NativeSamplePlayback; SAMPLE_SLOT_COUNT],
    pub(super) sample_assignments: Vec<NativePadAssignment>,
    pub(crate) synth_config: Arc<Value>,
    pub(crate) fm_config: Arc<Value>,
    pub(crate) pluck_config: Arc<Value>,
    pub(crate) drum_config: Arc<Value>,
    pub(crate) drum_pads: Arc<super::drum_pads::NativeDrumPads>,
    pub(crate) synth_gain_pct: u8,
    pub(crate) sample_tune_semis: i8,
    pub(crate) sample_gain_pct: u16,
    pub(crate) sample_amp_env: Arc<Value>,
    pub(crate) sample_filter: Arc<Value>,
    pub(crate) sample_filter_env: Arc<Value>,
    pub(crate) sample_base_velocity: u8,
    pub(crate) sample_amp_velocity_sensitivity_pct: u8,
    pub(crate) sample_velocity_levels_enabled: bool,
    pub(crate) sample_velocity_high: u8,
    pub(crate) sample_velocity_medium: u8,
    pub(crate) sample_velocity_low: u8,
    pub(crate) sample_follow_transpose: bool,
    /// A note-off cuts this One-Shot instrument's sound; off, the sound plays out.
    pub(crate) note_off_cuts: bool,
    /// Vel Scale and Vel Curve, the last step of every velocity this slot plays.
    pub(crate) velocity_shape: platform_core::VelocityShape,
    /// Semitones a full pitch bend moves this slot, 0-24.
    pub(crate) bend_range: u8,
    /// The Bend row, -100..100 % of the Bend Range: live only, never saved, 0 after a load.
    pub(crate) bend_pct: i16,
    pub(crate) vibrato: super::vibrato::NativeVibrato,
    pub(crate) glide_unison: super::glide_unison::NativeGlideUnison,
    /// How long a One-Shot Synth, FM, Plucked or MIDI Inst. note holds.
    pub(crate) gate: crate::native_menu::NativeMenuNoteGate,
    pub(crate) sample_follow_pitch: bool,
    /// The Pad Tune / Pad Fine / Pad Level rows: what Assign stamps next.
    pub(crate) pad_stamp: NativePadStamp,
    pub(crate) midi_enabled: bool,
    pub(crate) midi_channel: u8,
    pub(crate) midi_velocity: u8,
    pub(crate) midi_drum: super::midi_drum::NativeMidiDrum,
}

/// The values Assign stamps onto the pads it is pressed on: Pad Tune, Pad Fine and
/// Pad Level. Working state for the menu, not saved; the stamped pads are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NativePadStamp {
    pub(crate) tune_semis: i8,
    pub(crate) tune_cents: i8,
    pub(crate) level: Option<String>,
}

impl NativePadStamp {
    pub(crate) fn menu_value(&self) -> crate::native_menu::NativeMenuPadStamp {
        crate::native_menu::NativeMenuPadStamp {
            tune_semis: self.tune_semis,
            tune_cents: self.tune_cents,
            level_index: match self.level.as_deref() {
                Some("high") => 1,
                Some("medium") => 2,
                Some("low") => 3,
                _ => 0,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeSampleBrowser {
    pub(crate) instrument_slot: usize,
    pub(crate) sample_slot: usize,
    pub(crate) dir: String,
    /// `None` until the host has listed `dir`.
    pub(crate) entries: Option<Vec<SampleEntry>>,
}

impl NativeInstrumentSlot {
    /// Whether a transpose may re-pitch what this instrument plays: its notes (a MIDI Inst.'s while
    /// Enabled), a Sampler's or Drum's pads with its own Follow Transp. on, a MIDI Drum's never.
    pub(crate) fn follows_transpose(&self) -> bool {
        match self.kind {
            InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => true,
            InstrumentType::Midi => self.midi_enabled,
            InstrumentType::Sampler => self.sample_follow_transpose,
            InstrumentType::Drum => self.drum_pads.follow_transpose,
            InstrumentType::None | InstrumentType::MidiDrum => false,
        }
    }

    pub(crate) fn new(index: usize) -> Self {
        let kind = InstrumentType::Synth;
        let synth_config = synth_default_config();
        let sample_amp_env =
            json!({ "attackMs": 0, "decayMs": 0, "sustainPct": 100, "releaseMs": 5 });
        let sample_filter = json!({
            "type": "lowpass",
            "cutoffHz": 20_000,
            "resonance": 0,
            "envAmountPct": 0,
            "keyTrackingPct": 0
        });
        let sample_filter_env = synth_config
            .get("filterEnv")
            .cloned()
            .unwrap_or_else(|| json!({}));
        Self {
            name: derive_instrument_name(index, kind),
            kind,
            note_behavior: NoteBehavior::Oneshot,
            auto_name: true,
            volume: 100,
            pan_pos: PAN_POSITION_COUNT / 2,
            route: MixerRoute::Direct,
            selected_sample_slot: 0,
            sample_paths: vec![None; SAMPLE_SLOT_COUNT],
            sample_playback: [NativeSamplePlayback::default(); SAMPLE_SLOT_COUNT],
            sample_assignments: Vec::new(),
            synth_config: synth_config.into(),
            fm_config: super::synth_config::fm_default_config().into(),
            pluck_config: super::synth_config::pluck_default_config().into(),
            drum_config: super::drum_config::drum_default_config().into(),
            drum_pads: Default::default(),
            synth_gain_pct: 80,
            sample_tune_semis: SAMPLE_TUNE_ROW.default as i8,
            sample_gain_pct: SAMPLE_GAIN_ROW.default as u16,
            sample_amp_env: sample_amp_env.into(),
            sample_filter: sample_filter.into(),
            sample_filter_env: sample_filter_env.into(),
            sample_base_velocity: super::drum_config::DEFAULT_BASE_VELOCITY,
            sample_amp_velocity_sensitivity_pct: 100,
            sample_velocity_levels_enabled: true,
            sample_follow_transpose: false,
            note_off_cuts: false,
            velocity_shape: platform_core::VelocityShape::default(),
            bend_range: super::slot_bend::DEFAULT_BEND_RANGE,
            bend_pct: 0,
            vibrato: Default::default(),
            glide_unison: Default::default(),
            gate: Default::default(),
            sample_follow_pitch: false,
            pad_stamp: NativePadStamp::default(),
            sample_velocity_high: 120,
            sample_velocity_medium: 85,
            sample_velocity_low: 45,
            midi_enabled: false,
            midi_channel: (index + 1).min(16) as u8,
            midi_velocity: 100,
            midi_drum: Default::default(),
        }
    }

    /// What the slot's pads are assigned; none for a slot that plays no pads of its own.
    pub(super) fn pad_assignments(&self) -> &[NativePadAssignment] {
        match self.kind {
            InstrumentType::Sampler => &self.sample_assignments,
            InstrumentType::Drum => &self.drum_pads.assignments,
            _ => &[],
        }
    }

    pub(super) fn reset(index: usize) -> Self {
        let mut slot = Self::new(index);
        slot.kind = InstrumentType::None;
        slot.name = derive_instrument_name(index, InstrumentType::None);
        slot.auto_name = true;
        slot.midi_enabled = false;
        slot
    }
}
