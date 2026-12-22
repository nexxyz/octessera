//! The first underrun or missed render block after a patch load, a CPU Guard change or a Perf.
//! Mode change pops up a note, once: what CPU Guard cut, or that it would have cut.
use super::{NativeHelpPopup, NativeRunner};
use crate::oled_frame::{wrap_text, MENU_BODY_RECT};
use crate::{AudioOverloadRearm, RuntimeErrorDomain, RuntimeOperation, RuntimeStoreResult};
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

    /// A re-arm for what plays now; one that waits for an engine change before it stays so.
    pub(super) fn rearm_audio_overload_notice(&mut self) {
        let notice = &mut self.display.audio_overload_notice;
        if !matches!(
            notice,
            AudioOverloadNotice::Rearmed(AudioOverloadRearm::AtEpoch(_))
        ) {
            *notice = AudioOverloadNotice::Rearmed(AudioOverloadRearm::Now);
        }
    }

    /// A re-arm for a patch load that changes the sound or a CPU Guard change: it starts a new
    /// miss epoch, which the next full audio config carries to the engine, and the runtime counts
    /// misses only once the engine reports it. A notice still up or queued is about what played
    /// before, so it goes: a miss of the old sound can reach the runner in the same turn as the
    /// load, when both came during one stall.
    pub(super) fn rearm_audio_overload_notice_with_engine_change(&mut self) {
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
        self.audio_revisions.miss_epoch += 1;
        self.display.audio_overload_notice = AudioOverloadNotice::Rearmed(
            AudioOverloadRearm::AtEpoch(self.audio_revisions.miss_epoch),
        );
    }

    /// The last full audio config queued failed to prepare or apply, so the engine never takes
    /// the miss epoch the runtime may wait for: the notice re-arms for what plays now. A failed
    /// config that a newer one replaces needs nothing, as the newer one carries the epoch too.
    pub(super) fn follow_audio_config_failure(&mut self, result: &RuntimeStoreResult) {
        let (result, revision) = match result {
            RuntimeStoreResult::Identified {
                result, revision, ..
            } => (result.as_ref(), *revision),
            result => (result, None),
        };
        let RuntimeStoreResult::RuntimeFailure { error } = result else {
            return;
        };
        let Some(revision) = revision.or(error.revision) else {
            return;
        };
        if error.domain == RuntimeErrorDomain::Audio
            && error.operation == RuntimeOperation::AudioCommand
            && self.audio_revisions.is_last_queued(revision)
            && self.display.audio_overload_notice != AudioOverloadNotice::Shown
        {
            self.rearm_audio_overload_notice();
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
