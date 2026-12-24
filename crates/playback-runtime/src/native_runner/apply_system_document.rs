use super::{AudioOptimization, DeviceIoConfig, NativeRunner, Value};

impl NativeRunner {
    /// Returns whether the document changed a setting the board applies live.
    pub(super) fn apply_system_document_preserving_patch(
        &mut self,
        system: &Value,
    ) -> Result<bool, String> {
        let current = self.config_payload();
        let documents = super::split_system_patch_documents(&current)?;
        let full = super::compose_system_patch_documents(system, &documents.patch)?;
        let runtime = full
            .get("runtimeConfig")
            .ok_or_else(|| "System document is missing runtimeConfig".to_string())?;
        let typed = super::RuntimeConfigDto::from_value(runtime)?;

        let optimization = runtime
            .get("sound")
            .and_then(|sound| sound.get("optimizeFor"))
            .and_then(Value::as_str)
            .and_then(AudioOptimization::from_wire_name)
            .ok_or_else(|| "System document has an invalid audio optimization".to_string())?;
        if !self.audio_io.supports_optimization(optimization) {
            return Err("audio optimization capacity is unavailable".into());
        }
        let dsp = realtime_engine::synth::DspRuntimeConfig::from_value(
            runtime
                .get("dsp")
                .ok_or_else(|| "System document is missing DSP settings".to_string())?,
        )?;
        let device_io = DeviceIoConfig::from_runtime_config(runtime)?;
        if self.audio_io.jack_audio_required && !device_io.audio_outputs.dac() {
            return Err(super::JACK_AUDIO_REQUIRED_MESSAGE.into());
        }

        let device_before = (
            self.audio_io.audio_outputs,
            self.audio_io.usb_midi_out_enabled,
            self.audio_io.usb_data_role,
        );
        let before = self.configuration_aggregate();
        let audio_before = (self.voice_stealing_mode, self.audio_io.audio_optimization);
        self.apply_midi_payload(&typed);
        self.apply_system_sound_payload(&typed);
        self.dsp_config = dsp;
        self.apply_display_payload(&typed);
        self.apply_aux_mapping_payload(&typed);
        self.apply_usb_payload(&typed);
        self.apply_recording_payload(&typed);
        self.apply_hdmi_payload(&typed);
        self.apply_bluetooth_payload(runtime);
        if let Some(enabled) = typed.wifi.as_ref().and_then(|wifi| wifi.enabled) {
            self.wifi_enabled = enabled;
        }
        self.apply_sample_browser_favourites_payload(&typed);
        if audio_before != (self.voice_stealing_mode, self.audio_io.audio_optimization) {
            self.rearm_audio_overload_notice();
        }
        let plan = before.resolve_plan(
            &self.configuration_aggregate(),
            self.audio_revisions.revision,
        );
        self.commit_configuration_runtime_plan(&plan);
        self.enqueue_configuration_runtime_plan(plan);
        if self.menu.is_built() {
            self.rebuild_menu();
        }
        let usb_midi_moves = (device_before.1, device_before.2)
            != (
                self.audio_io.usb_midi_out_enabled,
                self.audio_io.usb_data_role,
            );
        if usb_midi_moves && self.audio_io.jack_audio_required {
            self.end_notes_on_usb_midi_ports();
        }

        Ok(device_before
            != (
                self.audio_io.audio_outputs,
                self.audio_io.usb_midi_out_enabled,
                self.audio_io.usb_data_role,
            ))
    }
}
