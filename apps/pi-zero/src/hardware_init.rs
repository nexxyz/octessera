#![cfg(board_not_orange)]

use octessera_hal::{I2CBus, NeoKey, NeoTrellis, SeesawInterrupt};

use crate::control_inputs::{claim_control_inputs, EncoderInputs};
use crate::hardware_fault::HardwareFault;

pub(crate) struct HardwareDevices {
    pub(crate) _i2c_bus: I2CBus,
    pub(crate) trellis: NeoTrellis,
    pub(crate) neokey: NeoKey,
    pub(crate) input_interrupt: SeesawInterrupt,
    pub(crate) encoders: EncoderInputs,
}

pub(crate) fn init_hardware() -> Result<HardwareDevices, Box<HardwareFault>> {
    let mut fault = HardwareFault::new();
    let i2c_bus = init_device(
        "I2C",
        I2CBus::new(octessera_hal::pinmap::I2C_BUS),
        &mut fault,
    );
    let trellis = init_device(
        "TRELLIS",
        NeoTrellis::new(octessera_hal::pinmap::I2C_PATH),
        &mut fault,
    );
    let neokey = init_device(
        "NEOKEY",
        NeoKey::new(octessera_hal::pinmap::I2C_PATH),
        &mut fault,
    );
    let (input_interrupt, encoders) = claim_control_inputs(&mut fault);

    match (i2c_bus, trellis, neokey, input_interrupt, encoders) {
        (Some(_i2c_bus), Some(trellis), Some(neokey), Some(input_interrupt), Ok(encoders))
            if fault.is_empty() =>
        {
            Ok(HardwareDevices {
                _i2c_bus,
                trellis,
                neokey,
                input_interrupt,
                encoders,
            })
        }
        (_, trellis, neokey, _, encoders) => {
            fault.attach_outputs(trellis, neokey);
            let (events, encoders) = encoders.unwrap_or_else(|opened| opened);
            fault.attach_wake_encoders(events, encoders);
            Err(Box::new(fault))
        }
    }
}

fn init_device<T>(
    name: &'static str,
    result: Result<T, String>,
    fault: &mut HardwareFault,
) -> Option<T> {
    match result {
        Ok(device) => Some(device),
        Err(error) => {
            fault.push(name, error);
            None
        }
    }
}
