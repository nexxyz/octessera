use super::*;
use crate::hardware_init::{claim_control_surface, ControlSurface};

pub(crate) fn run(
    mut audio: AudioManager,
    usb_config: crate::usb_config::UsbRuntimeConfig,
    audio_optimization: playback_runtime::AudioOptimization,
    midi_rx: crate::runtime_handoff::Receiver<MidiMessage>,
    midi_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
    mut candidate_readiness: CandidateReadiness,
    hdmi: crate::render::hdmi::HdmiFramebuffer,
) -> Result<(), String> {
    let devices = ORANGE_PI_ZERO_2W_DEVICES;
    let ControlSurface {
        trellis,
        neokey,
        input_interrupt,
        encoders: (encoder_rx, _encoders),
    } = match claim_control_surface(
        HardwareFault::new(),
        NeoTrellis::new_at(devices.i2c.path, devices.trellis_addrs),
        NeoKey::new_at(devices.i2c.path, devices.neokey_addr),
    ) {
        Ok(surface) => surface,
        Err(fault) => enter_hardware_fault_mode(fault),
    };
    let seesaw = match seesaw_io::spawn_interrupt(trellis, neokey, input_interrupt) {
        Ok(seesaw) => seesaw,
        Err(error) => {
            let mut fault = HardwareFault::new();
            fault.push("SEESAW", error);
            fault.attach_wake_encoders(encoder_rx, _encoders);
            enter_hardware_fault_mode(Box::new(fault));
        }
    };
    let keyboard = crate::keyboard_capture::KeyboardCapture::spawn(seesaw.input_tx.clone(), true);
    let prepared =
        match PiHostAdapter::new(audio.service(), midi_handler, usb_config.midi_out_enabled)
            .and_then(|host| prepare_runtime(host, audio_optimization, Some(keyboard.control())))
        {
            Ok(prepared) => prepared,
            Err(error) => {
                let _ = seesaw.shutdown();
                return Err(startup_failure(
                    crate::boot_oled_handoff::StartupFatalCode::StartupFailed,
                    format!("Orange runtime preparation failed: {error}"),
                ));
            }
        };
    let handoff = match crate::boot_oled_handoff::native_attach_after_startup_clear() {
        Ok(handoff) => handoff,
        Err(error) => {
            let _ = seesaw.shutdown();
            return Err(startup_failure(
                crate::boot_oled_handoff::StartupFatalCode::StartupFailed,
                format!("Orange OLED boot handoff attach failed: {error}"),
            ));
        }
    };
    let oled = match OledSsd1351::adopt_existing() {
        Ok(oled) => oled,
        Err(error) => {
            let handoff_result =
                handoff.mark_unavailable_and_failed(StartupFatalCode::OledUnavailable);
            let _ = seesaw.shutdown();
            let error = match handoff_result {
                Ok(()) => format!("Orange OLED adoption failed: {error}"),
                Err(handoff_error) => {
                    format!(
                        "Orange OLED adoption failed: {error}; handoff failure: {handoff_error}"
                    )
                }
            };
            return Err(error);
        }
    };
    let render = RenderWorker::spawn(HardwareRenderTargets {
        oled,
        seesaw_tx: seesaw.command_tx.clone(),
        oled_handoff: Some(handoff),
        hdmi,
    });
    let mut prepared = prepared;
    if let Err(error) = show_prepared_first_menu(&mut prepared, &render) {
        let _ = seesaw.shutdown();
        return Err(format!("Orange {error}"));
    }
    let result = run_prepared_runtime(
        prepared,
        &seesaw,
        &encoder_rx,
        &render,
        &mut audio,
        &mut candidate_readiness,
        midi_rx,
    );
    let keyboard_result = keyboard.shutdown();
    let render_result = lifecycle::teardown_render(&result, &render);
    let seesaw_result = seesaw.shutdown();
    let result = result
        .and(render_result)
        .and(keyboard_result)
        .and(seesaw_result);
    drop(audio);
    result
}
