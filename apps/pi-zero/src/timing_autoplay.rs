use crate::hardware_runtime_scheduler::is_playing;
use crate::input::neokey_message;
use crate::runtime_output::PiRuntimeHost;
use playback_runtime::{NativeRunner, PlaybackRuntime};

pub(crate) const AUTOPLAY_ENV: &str = "OCTESSERA_TIMING_AUTOPLAY";

pub(crate) fn start_if_requested<H: PiRuntimeHost>(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut H,
) -> Result<(), String> {
    if std::env::var(AUTOPLAY_ENV).as_deref() == Ok("1") {
        start_playback(playback, runner, host)?;
    }
    Ok(())
}

pub(crate) fn start_playback<H: PiRuntimeHost>(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut H,
) -> Result<(), String> {
    for pressed in [true, false] {
        let message =
            neokey_message(1, pressed).ok_or("timing autoplay NeoKey index 1 unavailable")?;
        H::dispatch(playback, runner, host, message)?;
    }
    if !is_playing(playback) {
        return Err("timing autoplay did not enter Playing".into());
    }
    Ok(())
}
