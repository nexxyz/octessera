use super::super::{AudioOptimization, NativeRunner};
use super::fast::value_changed;

impl NativeRunner {
    pub(super) fn fast_audio_optimization_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.value_for_key("sound.optimizeFor") else {
            return false;
        };
        let (handled, changed) = self.apply_audio_optimization_menu_value(&value);
        if changed {
            self.commit_restart_sensitive_setting();
        }
        handled
    }

    pub(in crate::native_runner) fn apply_audio_optimization_menu_value(
        &mut self,
        value: &str,
    ) -> (bool, bool) {
        let Some(optimization) = AudioOptimization::from_wire_name(value) else {
            return (false, false);
        };
        if !self.audio_io.supports_optimization(optimization) {
            self.restore_audio_optimization_menu_value();
            self.show_toast("Perf. Mode unavailable");
            return (true, false);
        }
        let changed = value_changed(&mut self.audio_io.audio_optimization, optimization);
        if changed {
            self.rearm_audio_overload_notice(crate::AudioOverloadRearm::Now);
        }
        (true, changed)
    }

    pub(super) fn restore_audio_optimization_menu_value(&mut self) {
        let value = match self.audio_io.audio_optimization {
            AudioOptimization::Latency => "latency",
            AudioOptimization::Capacity => "capacity",
        };
        self.menu.set_enum_value_for_key("sound.optimizeFor", value);
    }
}
