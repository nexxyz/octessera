use octessera_hal::encoder_gpio::HardwareEvent;
use octessera_hal::SeesawInterrupt;
#[cfg(board_orange)]
use octessera_hal::{board_profiles::ORANGE_PI_ZERO_2W_DEVICES, OrangeEncoderGpio as BoardEncoder};
#[cfg(board_not_orange)]
use octessera_hal::{pinmap::ENCODERS as ENCODER_PINS, EncoderGpio as BoardEncoder};

use crate::hardware_fault::HardwareFault;

#[cfg(board_orange)]
const ENCODER_PINS: [octessera_hal::board_profiles::OrangeEncoderPins;
    1 + platform_core::AUX_ENCODER_COUNT] = ORANGE_PI_ZERO_2W_DEVICES.encoders;

const ENCODER_IDS: [&str; 1 + platform_core::AUX_ENCODER_COUNT] = [
    "encoder_main",
    "encoder_aux_1",
    "encoder_aux_2",
    "encoder_aux_3",
];

pub(crate) type EncoderInputs = (
    crate::runtime_handoff::Receiver<HardwareEvent>,
    Vec<BoardEncoder>,
);

/// Claims the shared Seesaw INT line and every encoder's A/B/switch lines; each line that cannot
/// be claimed adds its named failure to `fault`, and the caller enters hardware fault mode.
pub(crate) fn claim_control_inputs(
    fault: &mut HardwareFault,
) -> (
    Option<SeesawInterrupt>,
    Result<EncoderInputs, EncoderInputs>,
) {
    let interrupt = SeesawInterrupt::new()
        .map_err(|error| fault.push("SEESAW_INT", error))
        .ok();
    (interrupt, claim_encoders(|id, error| fault.push(id, error)))
}

/// Claims every encoder; `Err` carries the encoders that did open, which can still wake the
/// hardware fault screen.
pub(crate) fn claim_encoders(
    on_failure: impl FnMut(&'static str, String),
) -> Result<EncoderInputs, EncoderInputs> {
    let (event_tx, event_rx) = crate::runtime_handoff::channel();
    let event_sink = crate::encoder_queue::event_sink(event_tx);
    match claim_each(&ENCODER_PINS, on_failure, |id, pins| {
        BoardEncoder::new(id, pins, event_sink.clone())
    }) {
        Ok(encoders) => Ok((event_rx, encoders)),
        Err(opened) => Err((event_rx, opened)),
    }
}

fn claim_each<P, E>(
    pins: &[P; 1 + platform_core::AUX_ENCODER_COUNT],
    mut on_failure: impl FnMut(&'static str, String),
    mut claim: impl FnMut(&'static str, &P) -> Result<E, String>,
) -> Result<Vec<E>, Vec<E>> {
    let mut encoders = Vec::new();
    let mut complete = true;
    for (id, pins) in ENCODER_IDS.into_iter().zip(pins) {
        match claim(id, pins) {
            Ok(encoder) => encoders.push(encoder),
            Err(error) => {
                on_failure(id, error);
                complete = false;
            }
        }
    }
    if complete {
        Ok(encoders)
    } else {
        Err(encoders)
    }
}

#[cfg(test)]
mod tests;
