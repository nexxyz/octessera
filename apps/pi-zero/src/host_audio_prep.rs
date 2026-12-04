use crate::audio::AudioService;
use playback_runtime::audio_prep::{run_audio_prep_worker, AudioPrepReceiver};
use playback_runtime::HostMessage;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

pub fn spawn_audio_control_worker(
    receiver: AudioPrepReceiver<PathBuf>,
    audio: AudioService,
    result_tx: Sender<HostMessage>,
) {
    std::thread::Builder::new()
        .name("octessera-audio-prep".into())
        .spawn(move || {
            #[cfg(not(board_host))]
            crate::audio_priority::pin_background_worker_to_dsp_cpus();
            run_audio_prep_worker(receiver, audio, result_tx)
        })
        .expect("audio prep worker should start");
}

#[cfg(test)]
mod burst_order_tests;
#[cfg(test)]
mod sd_card_reload_tests;
