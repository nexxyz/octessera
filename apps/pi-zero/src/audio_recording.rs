use media_recording::{OledIngress, RecordingOutcome, RecordingSession, RecordingStatus};
use playback_runtime::{finished_recording_status, RuntimeStoreResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

#[cfg(test)]
use crate::audio::AudioSink;

/// Takes save to the given directories; every writer thread keeps off the audio core.
pub(crate) fn recording_session(
    audio_directory: PathBuf,
    audio_oled_directory: PathBuf,
) -> RecordingSession {
    RecordingSession::new(audio_directory, audio_oled_directory)
        .with_worker_start(pin_writer_off_audio_core)
}

/// Saves Audio and Audio+Video takes a power cut left as `.partial.wav` or `.partial.avi`.
pub(crate) fn spawn_partial_take_repair(dirs: [PathBuf; 2]) {
    media_recording::spawn_partial_take_repair(
        dirs.iter().map(PathBuf::as_path),
        pin_writer_off_audio_core,
    );
}

fn pin_writer_off_audio_core() {
    #[cfg(not(board_host))]
    crate::audio_priority::pin_background_worker_to_dsp_cpus();
}

pub(crate) fn poll_recording_status(
    recorder: &Arc<Mutex<RecordingSession>>,
    mix_taps: &crate::audio::MixTapState,
    recording_oled: &Arc<RwLock<Option<OledIngress>>>,
) -> Option<RuntimeStoreResult> {
    let mut recorder = match recorder.lock() {
        Ok(recorder) => recorder,
        Err(_) => {
            let clear_error = clear_recording_ingress(mix_taps, recording_oled).err();
            return Some(recording_failure(clear_error.map_or_else(
                || "recorder lock poisoned".to_string(),
                |error| format!("recorder lock poisoned; {error}"),
            )));
        }
    };
    let stop_requested = recorder.stop_requested();
    let result = recorder.poll_completed();
    if !matches!(&result, Ok(None)) {
        if let Err(error) = clear_recording_ingress(mix_taps, recording_oled) {
            return Some(recording_failure(error));
        }
    }
    match result {
        Ok(Some(outcome)) => {
            if outcome.size_limited {
                eprintln!(
                    "recording cut at the file-size cap: path={} frames={} status={:?}",
                    outcome.path.display(),
                    outcome.frames_written,
                    outcome.status
                );
            } else if stop_requested {
                println!(
                    "recording stopped: path={} frames={} status={:?}",
                    outcome.path.display(),
                    outcome.frames_written,
                    outcome.status
                );
            }
            Some(finished_status(&outcome, stop_requested))
        }
        Ok(None) => None,
        Err(error) => Some(recording_failure(error.to_string())),
    }
}

/// The finished take's status; `stopped` when Stop or shutdown ended it rather than Max Time.
pub(crate) fn finished_status(outcome: &RecordingOutcome, stopped: bool) -> RuntimeStoreResult {
    finished_recording_status(
        outcome.status == RecordingStatus::Complete,
        outcome.size_limited,
        stopped,
    )
}

fn clear_recording_ingress(
    mix_taps: &crate::audio::MixTapState,
    recording_oled: &Arc<RwLock<Option<OledIngress>>>,
) -> Result<(), String> {
    mix_taps
        .write()
        .map_err(|_| "recording tap lock poisoned".to_string())?
        .recording = None;
    *recording_oled
        .write()
        .map_err(|_| "OLED recording lock poisoned".to_string())? = None;
    Ok(())
}

fn recording_failure(message: impl Into<String>) -> RuntimeStoreResult {
    RuntimeStoreResult::RuntimeFailure {
        error: playback_runtime::recording_failure(message.into()),
    }
}

#[cfg(test)]
pub(crate) fn recording_owner(_outputs: playback_runtime::AudioOutputSet) -> Option<AudioSink> {
    Some(AudioSink::Jack)
}

#[cfg(test)]
mod tests {
    #[test]
    fn recording_owner_covers_every_non_empty_output_set() {
        use super::recording_owner;
        use crate::audio::AudioSink;
        let cases = [
            ((true, false, false), Some(AudioSink::Jack)),
            ((false, true, false), Some(AudioSink::Jack)),
            ((false, false, true), Some(AudioSink::Jack)),
            ((true, true, false), Some(AudioSink::Jack)),
            ((true, false, true), Some(AudioSink::Jack)),
            ((false, true, true), Some(AudioSink::Jack)),
            ((true, true, true), Some(AudioSink::Jack)),
        ];
        for ((dac, usb, hdmi), owner) in cases {
            let outputs = playback_runtime::AudioOutputSet::from_flags(dac, usb, hdmi).unwrap();
            assert_eq!(recording_owner(outputs), owner);
        }
    }

    #[test]
    fn jack_recording_tap_policy_keeps_single_callback_owner() {
        use super::recording_owner;
        use crate::audio::AudioSink;

        assert_eq!(
            recording_owner(
                playback_runtime::AudioOutputSet::from_flags(false, true, false).unwrap()
            ),
            Some(AudioSink::Jack)
        );
        assert_eq!(
            recording_owner(
                playback_runtime::AudioOutputSet::from_flags(true, true, false).unwrap()
            ),
            Some(AudioSink::Jack)
        );
        assert_eq!(
            recording_owner(playback_runtime::AudioOutputSet::jack()),
            Some(AudioSink::Jack)
        );
    }
}
