use super::audio_io_settings::NativeAudioIoSettings;
use super::bluetooth::NativeBluetoothState;
use super::midi_settings::NativeMidiSettings;
use super::state_types::{NativeHdmiConfig, NativeUiState};
use super::{
    json, AuxPriority, DspRuntimeConfig, NativeRunner, SyncSource, Value, VoiceStealingMode,
};

/// The settings that belong to the device, not to a patch, as the System document and a full
/// config both save them.
pub(super) struct SystemSettings {
    ui: NativeUiState,
    hdmi: NativeHdmiConfig,
    bluetooth: NativeBluetoothState,
    wifi_enabled: bool,
    sample_favourite_dirs: Vec<String>,
    dsp: DspRuntimeConfig,
    auto_save_default: bool,
    rolling_backups: bool,
    aux_auto_map_enabled: bool,
    aux_priority: AuxPriority,
    midi: NativeMidiSettings,
    sync_source: SyncSource,
    audio_io: NativeAudioIoSettings,
    voice_stealing_mode: VoiceStealingMode,
}

impl SystemSettings {
    pub(super) fn capture(runner: &NativeRunner) -> Self {
        Self {
            ui: runner.display.ui.clone(),
            hdmi: runner.display.hdmi.clone(),
            bluetooth: runner.bluetooth.clone(),
            wifi_enabled: runner.wifi_enabled,
            sample_favourite_dirs: runner.sample_favourite_dirs.clone(),
            dsp: runner.dsp_config,
            auto_save_default: runner.auto_save_default,
            rolling_backups: runner.rolling_backups,
            aux_auto_map_enabled: runner.aux_auto_map_enabled,
            aux_priority: runner.aux_priority,
            midi: runner.midi.clone(),
            sync_source: runner.transport.sync_source.clone(),
            audio_io: runner.audio_io,
            voice_stealing_mode: runner.voice_stealing_mode,
        }
    }

    /// The `runtimeConfig` fields of the System document.
    pub(super) fn fields(&self) -> Value {
        json!({
            "masterVolume": self.ui.master_volume,
            "sampleFavouriteDirs": self.sample_favourite_dirs,
            "hdmi": {
                "mode": self.hdmi.mode.wire_name(),
                "showGridlines": self.hdmi.show_gridlines,
                "cycleMeasures": self.hdmi.cycle_measures,
            },
            "bluetooth": { "enabled": self.bluetooth.enabled, "audio": self.bluetooth.audio },
            "wifi": { "enabled": self.wifi_enabled },
            "ghostTiles": self.ui.ghost_tiles,
            "auxAutoHints": self.ui.aux_auto_hints,
            "auxManualHints": self.ui.aux_manual_hints,
            "numericDisplayMode": self.ui.numeric_display_mode,
            "mainFont": self.ui.main_font,
            "smallFont": self.ui.small_font,
            "homeVisual": self.ui.home_visual,
            "perfViewOnBack": self.ui.perf_view_on_back,
            "perfViewAtBoot": self.ui.perf_view_at_boot,
            "dimTimerSeconds": self.ui.dim_timer_seconds,
            "screenSleepSeconds": self.ui.screen_sleep_seconds,
            "displayBrightness": self.ui.display_brightness,
            "dsp": self.dsp,
            "gridBrightness": self.ui.grid_brightness,
            "buttonBrightness": self.ui.button_brightness,
            "autoSaveDefault": self.auto_save_default,
            "rollingBackups": self.rolling_backups,
            "auxAutoMapEnabled": self.aux_auto_map_enabled,
            "auxPriority": self.aux_priority,
            "midi": {
                "enabled": self.midi.enabled,
                "outId": self.midi.output_id,
                "inId": self.midi.input_id,
                "syncMode": match self.sync_source {
                    SyncSource::Internal => "internal",
                    SyncSource::External => "external",
                },
                "clockOutEnabled": self.midi.clock_out_enabled,
                "respondToStartStop": self.midi.respond_to_start_stop,
                "sendInstruments": self.midi.send_instruments,
                "notesIn": self.midi.notes_in,
                "notesInTranspose": self.midi.notes_in_transpose,
            },
            "usb": {
                "dataRole": self.audio_io.usb_data_role,
                "midiOutEnabled": self.audio_io.midi_to_computer,
            },
            "audioOutputs": self.audio_io.audio_outputs.as_value(),
            "sound": {
                "optimizeFor": self.audio_io.audio_optimization,
                "voiceStealingMode": self.voice_stealing_mode,
            },
            "recording": { "maxMinutes": self.audio_io.recording_max_minutes },
        })
    }
}
