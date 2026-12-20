//! The first underrun or missed render block after a patch load, a CPU Guard change or a Perf.
//! Mode change pops up a note, once: what CPU Guard cut, or that it would have cut.
use super::{NativeHelpPopup, NativeRunner};
use crate::oled_frame::{wrap_text, MENU_BODY_RECT};
use realtime_engine::synth::VoiceStealingMode;

const AUDIO_OVERLOAD_TITLE: &str = "Audio Overload";
const AUDIO_OVERLOAD_TEXT: &str = "CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or System > Audio > CPU Guard > Strong to cut earlier.";
const AUDIO_OVERLOAD_STRONG_TEXT: &str = "CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or lower Max Voices in Shape > I1-I8.";
const AUDIO_OVERLOAD_UNGUARDED_TEXT: &str =
    "CPU limit reached. CPU Guard Medium or Strong cuts the quietest notes to keep the sound clean.";

impl NativeRunner {
    pub(super) fn present_audio_overload(&mut self) {
        if std::mem::replace(&mut self.display.audio_overload_shown, true) {
            return;
        }
        let text = match self.voice_stealing_mode {
            VoiceStealingMode::AutoSoft | VoiceStealingMode::AutoBalanced => AUDIO_OVERLOAD_TEXT,
            VoiceStealingMode::AutoHard => AUDIO_OVERLOAD_STRONG_TEXT,
            _ => AUDIO_OVERLOAD_UNGUARDED_TEXT,
        };
        self.show_load_notice(NativeHelpPopup {
            title: AUDIO_OVERLOAD_TITLE.into(),
            lines: wrap_text(text, MENU_BODY_RECT.columns()),
            caps: Vec::new(),
            scroll: 0,
        });
    }

    pub(super) fn rearm_audio_overload_notice(&mut self) {
        self.display.audio_overload_shown = false;
    }
}

#[cfg(test)]
mod tests;
