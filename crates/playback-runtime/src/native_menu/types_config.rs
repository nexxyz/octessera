use crate::native_runner::{
    AudioOptimization, AudioOutputSet, AuxPriority, MidiSendInstruments, ModulationAxis,
    NativeFxBus, NativeInstrumentSlot, NativeLinkLayer, NativeSampleBrowser, UsbDataRole,
};
use crate::protocol::SyncSource;
use realtime_engine::synth::{DspRuntimeConfig, VoiceStealingMode};

use super::{NativeMenuAction, NativeMenuItem, NativeParamBinding};

/// Builds a layer's rows when they are read: most changes in place read none.
pub trait LayerRows {
    fn build_menu_items_for_layer(&self, layer_index: usize) -> Vec<NativeMenuItem>;
    fn behavior_target_items_for_layer(&self, layer_index: usize) -> Vec<NativeMenuItem>;
}

#[derive(Clone)]
pub struct NativeMenuConfig<'a> {
    /// The active layer's Build rows.
    pub build_items: Vec<NativeMenuItem>,
    pub layer_rows: &'a dyn LayerRows,
    pub random_seed: u16,
    pub dsp_config: DspRuntimeConfig,
    pub layer_labels: Vec<String>,
    pub link_layers: Vec<&'a NativeLinkLayer>,
    pub active_layer_index: usize,
    pub link_lfos: [NativeLinkLfoConfig; 8],
    pub midi_cc_mappings: [NativeMidiCcConfig; 8],
    pub faders: NativeFadersConfig,
    pub param_mods: Vec<NativeParamMods>,
    pub xy_x_binding: Option<NativeParamBinding>,
    pub xy_y_binding: Option<NativeParamBinding>,
    pub aux_auto_map_enabled: bool,
    pub aux_priority: AuxPriority,
    pub aux_bindings: Vec<NativeAuxBindingConfig>,
    pub shift_aux_bindings: Vec<NativeAuxBindingConfig>,
    pub instrument_labels: Vec<String>,
    pub instruments: &'a [NativeInstrumentSlot],
    pub instrument_sample_availability: &'a [Vec<NativeSampleAvailability>],
    pub instrument_drum_selected_voices: &'a [usize],
    pub fx_buses: &'a [NativeFxBus],
    pub global_fx_slots: &'a [String],
    pub global_fx_params: &'a [serde_json::Value],
    pub sample_browser: Option<&'a NativeSampleBrowser>,
    pub sample_favourite_dirs: &'a [String],
    pub sample_builtin_favourite_dirs: &'a [String],
    pub master_volume: u8,
    pub voice_stealing_mode: VoiceStealingMode,
    pub auto_save_default: bool,
    pub rolling_backups: bool,
    pub ghost_tiles: bool,
    pub aux_auto_hints: bool,
    pub aux_manual_hints: bool,
    pub numeric_display_mode: String,
    pub main_font: String,
    pub small_font: String,
    pub home_visual: String,
    pub perf_view_on_back: bool,
    pub perf_view_at_boot: bool,
    pub screen_sleep_seconds: u16,
    pub dim_timer_seconds: u16,
    pub grid_brightness: u8,
    pub display_brightness: u8,
    pub button_brightness: u8,
    pub midi_active: bool,
    pub midi_clock_out_enabled: bool,
    pub midi_respond_to_start_stop: bool,
    pub midi_send_instruments: MidiSendInstruments,
    pub midi_notes_in: bool,
    pub midi_notes_in_transpose: bool,
    pub audio_outputs: AudioOutputSet,
    pub board: bool,
    pub audio_optimization: AudioOptimization,
    pub audio_optimization_capacity_available: bool,
    pub usb_data_role: UsbDataRole,
    pub usb_data_role_available: bool,
    pub midi_to_computer: bool,
    pub recording_max_minutes: u16,
    pub hdmi_mode: crate::NativeHdmiMode,
    pub hdmi_show_gridlines: bool,
    pub hdmi_cycle_measures: u8,
    pub preset_names: Vec<String>,
    pub preset_draft_name: String,
    pub preset_rename_source: Option<String>,
    /// Each port as (id, name, whether it is the one picked).
    pub midi_outputs: Vec<(String, String, bool)>,
    pub midi_inputs: Vec<(String, String, bool)>,
    pub audio_out: Vec<(String, String, bool)>,
    pub bluetooth_enabled: bool,
    pub wifi_enabled: bool,
    pub bluetooth_audio: bool,
    pub bluetooth_paired: Vec<(String, String)>,
    pub bluetooth_found: Vec<(String, String)>,
    pub bluetooth_searching: bool,
    pub play_fx_type: String,
    pub play_fx_target: String,
    pub play_fx_params: serde_json::Map<String, serde_json::Value>,
    pub xy_release: String,
    pub xy_smoothing_ms: u16,
    pub bend_glide_ms: u16,
    pub launch_at: crate::native_runner::LaunchAt,
    pub xy_invert_x: bool,
    pub xy_invert_y: bool,
    /// The set BPM, shown on the BPM row.
    pub bpm: u16,
    pub swing_a: u8,
    pub swing_b: u8,
    pub sync_source: SyncSource,
}

/// The Bluetooth rows of System > Connections.
#[derive(Clone, Copy, Debug)]
pub struct NativeBluetoothRows<'a> {
    pub enabled: bool,
    pub audio: bool,
    pub paired: &'a [(String, String)],
    pub found: &'a [(String, String)],
    /// A Pair New scan is running; once it ends the page offers `Search Again`.
    pub searching: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeSampleAvailability {
    Unknown,
    Available,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NativeParamMods(pub(crate) [[Option<NativeParamBinding>; 2]; ModulationAxis::ALL.len()]);

impl NativeParamMods {
    /// The two slots that follow `source`.
    pub(crate) fn slots(&self, source: ModulationAxis) -> &[Option<NativeParamBinding>; 2] {
        &self.0[source as usize]
    }

    pub(crate) fn slots_mut(
        &mut self,
        source: ModulationAxis,
    ) -> &mut [Option<NativeParamBinding>; 2] {
        &mut self.0[source as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NativeAuxBindingConfig {
    pub turn: Option<NativeParamBinding>,
    pub click: Option<NativeMenuAction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeLinkLfoConfig {
    pub enabled: bool,
    pub target: Option<NativeParamBinding>,
    pub period: String,
    pub depth_pct: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMidiCcConfig {
    pub cc: u8,
    /// 0 is Any.
    pub channel: u8,
    pub target: Option<NativeParamBinding>,
}

/// The Play Faders page: each column's plain and Shift slider targets, the action columns and
/// the Tile Map rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeFadersConfig {
    pub targets: [[Option<NativeParamBinding>; 2]; 8],
    pub action_cols: u8,
    /// `none`, `action` or `param`.
    pub tile_type: String,
    pub tile_actions: [Option<NativeMenuAction>; 2],
    pub tile_target: Option<NativeParamBinding>,
}

/// What Assign stamps onto pads, as shown in the Sampler and Drum menus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeMenuPadStamp {
    pub tune_semis: i8,
    pub tune_cents: i8,
    pub level_index: usize,
}

/// A sample slot's Start, Loop, Loop Start, Loop End and Loop Fade, as the slot saves them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeSamplePlayback {
    pub loop_mode: &'static str,
    pub start_pct: u8,
    pub loop_start_pct: u8,
    pub loop_end_pct: u8,
    pub loop_fade_ms: u8,
}

pub const SAMPLE_LOOP_MODES: [&str; 3] = ["off", "forward", "pingpong"];
/// The factory Sampler kits: id, menu label, and the eight sample paths a load puts in the
/// slots.
pub const SAMPLER_KITS: [(&str, &str, [&str; 8]); 3] = [
    (
        "sdbkit",
        "SDB Kit",
        [
            "samples/Drum/kick/sdbkit-kick.wav",
            "samples/Drum/snare/sdbkit-snare.wav",
            "samples/Drum/hihat closed/sdbkit-hatclsd.wav",
            "samples/Drum/hihat open/sdbkit-hatopen.wav",
            "samples/Drum/toms/sdbkit-lotom.wav",
            "samples/Drum/toms/sdbkit-hitom.wav",
            "samples/Drum/claps/sdbkit-clap.wav",
            "samples/Drum/percussion/sdbkit-fmperc.wav",
        ],
    ),
    (
        "synthkit",
        "Synth Kit",
        [
            "samples/Drum/kick/synthkit-kick.wav",
            "samples/Drum/snare/synthkit-snare.wav",
            "samples/Drum/hihat closed/synthkit-hatclsd.wav",
            "samples/Drum/hihat open/synthkit-hatopen.wav",
            "samples/Drum/toms/synthkit-lotom.wav",
            "samples/Drum/toms/synthkit-hitom.wav",
            "samples/Drum/claps/synthkit-clap.wav",
            "samples/Drum/percussion/synthkit-8bit.wav",
        ],
    ),
    (
        "distkit",
        "Dist Kit",
        [
            "samples/Drum/kick/distkit-kick.wav",
            "samples/Drum/snare/distkit-snare.wav",
            "samples/Drum/hihat closed/distkit-hatclsd.wav",
            "samples/Drum/hihat open/distkit-hatopen.wav",
            "samples/Drum/toms/distkit-lotom.wav",
            "samples/Drum/toms/distkit-hitom.wav",
            "samples/Drum/claps/distkit-clap.wav",
            "samples/Drum/percussion/distkit-cowbell.wav",
        ],
    ),
];
/// Start and Loop Start stop one percent short of the sample's end, so a loop is never empty.
pub const SAMPLE_START_MAX_PCT: u8 = 99;
pub const SAMPLE_GAIN_MAX_PCT: u16 = realtime_engine::synth::SAMPLE_GAIN_MAX_PCT as u16;
pub const SAMPLE_LOOP_FADE_MAX_MS: u8 = realtime_engine::synth::SAMPLE_LOOP_FADE_MAX_MS as u8;

impl Default for NativeSamplePlayback {
    fn default() -> Self {
        Self {
            loop_mode: "off",
            start_pct: 0,
            loop_start_pct: 0,
            loop_end_pct: 100,
            loop_fade_ms: 10,
        }
    }
}

/// The MIDI Drum rows: output settings and the note and velocity Assign stamps next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeMenuMidiDrum {
    pub enabled: bool,
    pub channel: u8,
    pub gate: NativeMenuNoteGate,
    pub pad_note: u8,
    pub pad_velocity: u8,
}

/// The MIDI Drum ranges its rows, their edits, and loaded patches share.
pub const MIDI_DRUM_CHANNELS: (u16, u16) = (1, 16);
pub const MIDI_DRUM_NOTES: (u16, u16) = (0, 127);
pub const MIDI_DRUM_VELOCITIES: (u16, u16) = (1, 127);

impl Default for NativeMenuMidiDrum {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: 10,
            gate: NativeMenuNoteGate {
                ms: 100,
                ..NativeMenuNoteGate::default()
            },
            pad_note: 36,
            pad_velocity: 100,
        }
    }
}

/// The Gate rows of a One-Shot Synth, FM, Plucked or MIDI Inst., and of a MIDI Drum: how long
/// each note holds before it releases, in ms (0 is Off: no release of its own) or as a note
/// value at the tempo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeMenuNoteGate {
    pub by_note: bool,
    pub ms: u16,
    pub note: &'static str,
}

/// The Gate range its rows, their edits, and loaded patches share. Gate also takes 0, shown as
/// Off, and nothing between 0 and its range.
pub const NOTE_GATE_MS: (u16, u16) = (10, 2000);

impl Default for NativeMenuNoteGate {
    fn default() -> Self {
        Self {
            by_note: false,
            ms: 150,
            note: "1/16",
        }
    }
}

pub const PAD_STAMP_LEVELS: [&str; 4] = ["Base", "High", "Medium", "Low"];
