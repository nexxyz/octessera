use crate::audio::AudioManager;
use crate::hardware_init::{claim_control_surface, ControlSurface};
use crate::main_paths::{default_samples_dir, default_store_dir, ensure_runtime_dirs};
use crate::utility_mode::UtilityMode;
use crate::{
    boot_oled_handoff, exit_code, hardware_fault, oled_utility, profiling_modes, raspberry_runtime,
    render, rpi_oled_handoff_runtime, seesaw_io, store_fault,
};
use octessera_hal::pinmap::{I2C_BUS, I2C_PATH};
use octessera_hal::{I2CBus, NeoKey, NeoTrellis};
use octessera_pi::board_profile;
use std::process::ExitCode;

pub(crate) fn run_utility_mode(utility_mode: UtilityMode) -> Option<ExitCode> {
    if utility_mode == UtilityMode::Normal && board_profile::metadata_requested() {
        board_profile::print_build_metadata();
        return Some(ExitCode::SUCCESS);
    }
    if utility_mode == UtilityMode::InteractiveNoise {
        #[cfg(feature = "profiling")]
        std::process::exit(exit_code(crate::hardware_test::run_noise_only()));
        #[cfg(not(feature = "profiling"))]
        {
            eprintln!(
                "the hardware noise test needs the profiling build (cargo feature `profiling`)"
            );
            std::process::exit(2);
        }
    }
    profiling_modes::run_requested();
    if oled_utility::requested() {
        std::process::exit(exit_code(oled_utility::run()));
    }
    None
}

/// Runs startup and the runtime loop on the runtime thread, which owns the Jack stream and
/// services its recovery.
pub(crate) fn run_normal_startup() {
    crate::runtime_thread::run_on_runtime_thread(run);
}

fn run() {
    let _ = simple_logger::init();

    if let Err(error) = boot_oled_handoff::require_handoff() {
        eprintln!("{error}");
        std::process::exit(2);
    }

    if let Err(error) = board_profile::validate_runtime_profile() {
        eprintln!("{error}");
        std::process::exit(2);
    }

    println!("octessera - Pi native runtime");

    let store_dir = default_store_dir();
    crate::user_data_restore::finish_interrupted_restore_at_boot();
    let (usb_config, audio_optimization) =
        store_fault::read_boot_runtime_config_or_restore(&store_dir);
    let mut fault = hardware_fault::HardwareFault::new();
    let _i2c_bus = I2CBus::new(I2C_BUS)
        .map_err(|error| fault.push("I2C", error))
        .ok();
    let ControlSurface {
        trellis,
        neokey,
        input_interrupt,
        encoders: (event_rx, _encoders),
    } = match claim_control_surface(fault, NeoTrellis::new(I2C_PATH), NeoKey::new(I2C_PATH)) {
        Ok(surface) => surface,
        Err(fault) => hardware_fault::run_hardware_fault_mode(fault),
    };
    let seesaw_io = seesaw_io::spawn_interrupt(trellis, neokey, input_interrupt);
    let audio = match init_audio(audio_optimization, usb_config.audio_outputs) {
        Ok(audio) => audio,
        Err(error) => {
            let mut fault = hardware_fault::HardwareFault::new();
            fault.push("AUDIO", format!("Audio init failed: {error}"));
            fault.attach_wake_encoders(event_rx, _encoders);
            hardware_fault::run_hardware_fault_mode(Box::new(fault));
        }
    };
    let (midi_handler, midi_rx) = crate::input::midi_input_channel();

    let samples_dir = default_samples_dir();
    ensure_runtime_dirs(&store_dir, &samples_dir);
    let runtime_config = raspberry_runtime::RaspberryRuntimeConfig {
        audio,
        store_dir,
        samples_dir,
        midi_handler,
        usb_midi_out_enabled: usb_config.midi_out_enabled,
        audio_outputs: usb_config.audio_outputs,
        usb_data_role: usb_config.data_role,
        audio_optimization,
        midi_rx,
        keyboard: seesaw_io.spawn_keyboard(usb_config.data_role),
        input_rx: seesaw_io.input_rx,
        encoder_rx: event_rx,
    };
    let hdmi = render::hdmi::HdmiFramebuffer::new();
    rpi_oled_handoff_runtime::run(runtime_config, seesaw_io.command_tx.clone(), hdmi);
}

fn init_audio(
    audio_optimization: playback_runtime::AudioOptimization,
    audio_outputs: playback_runtime::AudioOutputSet,
) -> Result<Option<AudioManager>, String> {
    match AudioManager::new(audio_optimization, audio_outputs) {
        Ok(audio) => {
            if audio.required_jack_runtime_status()
                != crate::audio_stream_health::AudioStreamStatus::Healthy
            {
                return Err("required Jack audio stream faulted".into());
            }
            audio.service().ensure_route_readiness()?;
            println!("Audio ready");
            Ok(Some(audio))
        }
        Err(error) => Err(error),
    }
}
