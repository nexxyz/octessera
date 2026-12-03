use crate::audio::{AudioManager, AudioService};
use crate::audio_stream_health::AudioStreamStatus as OrangeDacStatus;
use crate::boot_oled_handoff::StartupFatalCode;
use crate::candidate_readiness::CandidateReadiness;
use crate::hardware_fault::HardwareFault;
use crate::hardware_runtime_scheduler::HardwareRuntimeScheduler;
use crate::host_adapter::PiHostAdapter;
use crate::input::MidiMessage;
use crate::main_paths::default_store_dir;
use crate::power_lifecycle::{PowerAction, PowerLifecycleResult};
use crate::render::HardwareRenderTargets;
use crate::render_loop::RenderWorker;
use crate::seesaw_io::{self, SeesawIo};
use octessera_hal::board_profiles::ORANGE_PI_ZERO_2W_DEVICES;
use octessera_hal::encoder_gpio::HardwareEvent;
use octessera_hal::{NeoKey, NeoTrellis, OledSsd1351, OrangeEncoderGpio, SeesawInterrupt};
use playback_runtime::{HostAdapter, NativeRunner, PlaybackRuntime};
use std::sync::Arc;
use std::time::Instant;

mod handoff;
mod lifecycle;
mod runtime_loop;
mod startup;
pub(crate) use crate::runtime_output::{process_runtime_output, wait_for_initial_audio_prep};
pub(crate) use runtime_loop::run_prepared_runtime;
pub(crate) use startup::{
    prepare_runtime, publish_prepared_initial_scene, OrangeStartupReadinessGate, PreparedRuntime,
};
const ORANGE_UART0_ACTIVE: bool = false;

fn startup_failure(code: StartupFatalCode, error: impl Into<String>) -> String {
    if let Err(signal_error) = crate::boot_oled_handoff::publish_startup_fatal(code) {
        eprintln!("Orange startup fatal signal publish failed: {signal_error}");
    }
    error.into()
}

fn enter_hardware_fault_mode(fault: HardwareFault) -> ! {
    crate::shutdown_signal::restore_default_handlers();
    crate::hardware_fault::run_hardware_fault_mode(Box::new(fault))
}

pub(crate) fn run_utility_mode(
    utility_mode: crate::utility_mode::UtilityMode,
) -> Option<std::process::ExitCode> {
    if utility_mode == crate::utility_mode::UtilityMode::InteractiveNoise {
        eprintln!("the hardware noise test is only available on the canonical Raspberry build");
        std::process::exit(2);
    }
    crate::profiling_modes::run_requested();
    None
}

pub(crate) fn run_normal_startup() {
    if let Err(error) = crate::runtime_thread::run_on_runtime_thread(run) {
        eprintln!("Orange foreground candidate failed: {error}");
        std::process::exit(1);
    }
}

pub fn run() -> Result<(), String> {
    let candidate_readiness = CandidateReadiness::from_env();
    crate::board_profile::validate_runtime_profile()?;
    crate::boot_oled_handoff::require_handoff()?;
    crate::shutdown_signal::install_signal_handlers().map_err(|error| {
        startup_failure(
            StartupFatalCode::StartupFailed,
            format!("Orange signal handler startup failed: {error}"),
        )
    })?;
    let store_dir = default_store_dir();
    crate::user_data_restore::finish_interrupted_restore_at_boot();
    let (usb_config, audio_optimization) =
        crate::store_fault::read_boot_runtime_config_or_restore(&store_dir);
    let profile = crate::audio::orange_profile(audio_optimization);
    let (midi_handler, midi_rx) = crate::input::midi_input_channel();
    let audio = match AudioManager::new_orange(profile, usb_config.audio_outputs) {
        Ok(audio) => audio,
        Err(error) => {
            let mut fault = HardwareFault::new();
            fault.push("AUDIO", format!("Orange audio startup failed: {error}"));
            enter_hardware_fault_mode(fault);
        }
    };
    handoff::run(
        audio,
        usb_config,
        audio_optimization,
        midi_rx,
        midi_handler,
        candidate_readiness,
        crate::render::hdmi::HdmiFramebuffer::new(),
    )
}
fn ensure_required_audio_health(status: OrangeDacStatus) -> Result<(), String> {
    if status == OrangeDacStatus::Terminal {
        Err("Orange Jack audio stream faulted".into())
    } else {
        Ok(())
    }
}
pub(crate) fn init_encoders() -> Result<
    (
        crate::runtime_handoff::Receiver<HardwareEvent>,
        Vec<OrangeEncoderGpio>,
    ),
    String,
> {
    let (event_tx, event_rx) = crate::runtime_handoff::channel();
    let event_sink = crate::encoder_queue::event_sink(event_tx);
    let mut encoders = Vec::new();
    for (index, pins) in ORANGE_PI_ZERO_2W_DEVICES.encoders.iter().enumerate() {
        let id = encoder_id(index)?;
        encoders.push(OrangeEncoderGpio::new_with_uart0_active(
            id,
            pins,
            ORANGE_UART0_ACTIVE,
            event_sink.clone(),
        )?);
    }
    Ok((event_rx, encoders))
}
#[cfg(test)]
fn qualified_encoder_ids() -> Vec<&'static str> {
    ORANGE_PI_ZERO_2W_DEVICES
        .encoders
        .iter()
        .enumerate()
        .map(|(index, _)| encoder_id(index).expect("Orange encoder descriptor index is valid"))
        .collect()
}
fn encoder_id(index: usize) -> Result<&'static str, String> {
    match index {
        0 => Ok("encoder_main"),
        1 => Ok("encoder_aux_1"),
        2 => Ok("encoder_aux_2"),
        3 => Ok("encoder_aux_3"),
        _ => Err(format!("unknown Orange encoder index {index}")),
    }
}
#[cfg(test)]
mod tests;
