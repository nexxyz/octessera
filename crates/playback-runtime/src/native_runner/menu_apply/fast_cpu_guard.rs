use super::super::NativeRunner;
use super::fast::value_changed;
use crate::native_menu::{NativeMenuAction, PlatformAction};
use realtime_engine::synth::VoiceStealingMode;

impl NativeRunner {
    pub(super) fn fast_voice_stealing_mode_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.value_for_key("sound.voiceStealingMode") else {
            return false;
        };
        let Some(mode) = VoiceStealingMode::from_wire_name(&value) else {
            return false;
        };
        if mode == VoiceStealingMode::None && self.voice_stealing_mode != mode {
            if !self.menu.state.editing {
                let before = self
                    .pending
                    .system_persistence
                    .edit_initial_value("sound.voiceStealingMode")
                    .and_then(serde_json::Value::as_str)
                    .and_then(VoiceStealingMode::from_wire_name)
                    .unwrap_or(self.voice_stealing_mode);
                self.set_voice_stealing_mode(before);
                if before == VoiceStealingMode::None {
                    return true;
                }
                self.menu
                    .set_enum_value_for_key("sound.voiceStealingMode", before.wire_name());
                self.display.confirm_dialog = self.confirmation_for_action(
                    &NativeMenuAction::PlatformEffect(PlatformAction::CpuGuardOff),
                );
            }
            return true;
        }
        self.set_voice_stealing_mode(mode);
        true
    }

    /// CPU Guard Off, which turns off the load protection, only plays after its dialog; the
    /// dialog closed the row's edit, so System saves here.
    pub(in crate::native_runner) fn set_cpu_guard_off(&mut self) {
        self.menu.set_enum_value_for_key(
            "sound.voiceStealingMode",
            VoiceStealingMode::None.wire_name(),
        );
        self.set_voice_stealing_mode(VoiceStealingMode::None);
        self.save_system_change();
    }

    fn set_voice_stealing_mode(&mut self, mode: VoiceStealingMode) {
        if value_changed(&mut self.voice_stealing_mode, mode) {
            self.rearm_audio_overload_notice();
            self.commit_full_configuration_runtime_plan();
            self.mark_system_dirty();
        }
    }
}
