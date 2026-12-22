//! The first underrun or missed render block after a patch load, a CPU Guard change or a Perf.
//! Mode change pops up a note, once: what CPU Guard cut, or that it would have cut.
use super::{NativeHelpPopup, NativeRunner};
use crate::oled_frame::{wrap_text, MENU_BODY_RECT};
use crate::AudioOverloadRearm;
use realtime_engine::synth::VoiceStealingMode;

const AUDIO_OVERLOAD_TITLE: &str = "Audio Overload";
const AUDIO_OVERLOAD_TEXT: &str = "CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or System > Audio > CPU Guard > Strong to cut earlier.";
const AUDIO_OVERLOAD_STRONG_TEXT: &str = "CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or lower Max Voices in Shape > I1-I8.";
const AUDIO_OVERLOAD_UNGUARDED_TEXT: &str = "CPU limit reached. System > Audio > CPU Guard > Medium or Strong cuts the quietest notes to keep the sound clean.";

/// Whether the notice may still show; re-armed until the runtime has taken the re-arm, so it
/// drops the misses of what played before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum AudioOverloadNotice {
    #[default]
    Armed,
    Rearmed(AudioOverloadRearm),
    Shown,
}

impl NativeRunner {
    pub(super) fn present_audio_overload(&mut self) {
        let notice = &mut self.display.audio_overload_notice;
        if std::mem::replace(notice, AudioOverloadNotice::Shown) == AudioOverloadNotice::Shown {
            return;
        }
        let text = match self.voice_stealing_mode {
            VoiceStealingMode::AutoSoft | VoiceStealingMode::AutoBalanced => AUDIO_OVERLOAD_TEXT,
            VoiceStealingMode::AutoHard => AUDIO_OVERLOAD_STRONG_TEXT,
            VoiceStealingMode::Fixed32 | VoiceStealingMode::Fixed64 | VoiceStealingMode::None => {
                AUDIO_OVERLOAD_UNGUARDED_TEXT
            }
        };
        self.show_load_notice(NativeHelpPopup {
            title: AUDIO_OVERLOAD_TITLE.into(),
            lines: wrap_text(text, MENU_BODY_RECT.columns()),
            caps: Vec::new(),
            scroll: 0,
        });
    }

    /// `rearm` says whether the engine takes a new patch load or CPU Guard mode with it; two
    /// re-arms before the runtime asks keep the engine change.
    pub(super) fn rearm_audio_overload_notice(&mut self, rearm: AudioOverloadRearm) {
        let notice = &mut self.display.audio_overload_notice;
        if *notice != AudioOverloadNotice::Rearmed(AudioOverloadRearm::WithEngineChange) {
            *notice = AudioOverloadNotice::Rearmed(rearm);
        }
    }

    /// How the notice re-armed since the runtime last asked, so a miss of what played before
    /// does not pop the notice.
    pub(super) fn take_audio_overload_rearm(&mut self) -> Option<AudioOverloadRearm> {
        let notice = &mut self.display.audio_overload_notice;
        let AudioOverloadNotice::Rearmed(rearm) = *notice else {
            return None;
        };
        *notice = AudioOverloadNotice::Armed;
        Some(rearm)
    }
}

#[cfg(test)]
mod tests;
