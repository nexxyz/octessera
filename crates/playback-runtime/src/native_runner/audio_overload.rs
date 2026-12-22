//! The first underrun or missed render block after a patch load, a CPU Guard change or a Perf.
//! Mode change, past the quiet period after it, pops up a note, once: what CPU Guard cut, or that
//! it would have cut.
use super::{NativeHelpPopup, NativeRunner};
use crate::oled_frame::{wrap_text, MENU_BODY_RECT};
use realtime_engine::synth::VoiceStealingMode;

const AUDIO_OVERLOAD_TITLE: &str = "Audio Overload";
const AUDIO_OVERLOAD_TEXT: &str = "CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or System > Audio > CPU Guard > Strong to cut earlier.";
const AUDIO_OVERLOAD_STRONG_TEXT: &str = "CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or lower Max Voices in Shape > I1-I8.";
const AUDIO_OVERLOAD_UNGUARDED_TEXT: &str = "CPU limit reached. System > Audio > CPU Guard > Medium or Strong cuts the quietest notes to keep the sound clean.";

/// Whether the notice may still show; re-armed until the runtime has taken the re-arm, which
/// starts its quiet period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum AudioOverloadNotice {
    #[default]
    Armed,
    Rearmed,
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

    /// A re-arm for what plays now: the runtime holds the notice back for the quiet period after
    /// it takes the re-arm, so a dropout of what played before does not pop it. A notice still up
    /// or queued is about what played before, so it goes: a miss and a load that both came during
    /// one stall reach the runner in the same runtime turn, the miss first.
    pub(super) fn rearm_audio_overload_notice(&mut self) {
        self.display
            .queued_notices
            .retain(|notice| notice.title != AUDIO_OVERLOAD_TITLE);
        if self
            .display
            .help_popup
            .as_ref()
            .is_some_and(|popup| popup.title == AUDIO_OVERLOAD_TITLE)
        {
            self.dismiss_help_popup();
        }
        self.display.audio_overload_notice = AudioOverloadNotice::Rearmed;
    }

    /// Whether the notice re-armed since the runtime last asked.
    pub(super) fn take_audio_overload_rearm(&mut self) -> bool {
        let notice = &mut self.display.audio_overload_notice;
        let rearmed = *notice == AudioOverloadNotice::Rearmed;
        if rearmed {
            *notice = AudioOverloadNotice::Armed;
        }
        rearmed
    }
}

#[cfg(test)]
mod tests;
