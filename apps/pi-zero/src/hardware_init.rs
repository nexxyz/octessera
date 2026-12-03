#![cfg(board_not_orange)]

use octessera_hal::{
    encoder_gpio::HardwareEvent, EncoderGpio, I2CBus, NeoKey, NeoTrellis, SeesawInterrupt,
};

use crate::hardware_fault::HardwareFault;

pub(crate) struct HardwareDevices {
    pub(crate) _i2c_bus: I2CBus,
    pub(crate) trellis: NeoTrellis,
    pub(crate) neokey: NeoKey,
    pub(crate) input_interrupt: SeesawInterrupt,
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
    let input_interrupt = init_device("SEESAW_INT", SeesawInterrupt::new(), &mut fault);

    match (i2c_bus, trellis, neokey, input_interrupt) {
        (Some(_i2c_bus), Some(trellis), Some(neokey), Some(input_interrupt))
            if fault.is_empty() =>
        {
            Ok(HardwareDevices {
                _i2c_bus,
                trellis,
                neokey,
                input_interrupt,
            })
        }
        (_, trellis, neokey, _) => {
            fault.attach_outputs(trellis, neokey);
            Err(Box::new(fault))
        }
    }
}

pub(crate) fn init_encoders() -> Result<
    (
        crate::runtime_handoff::Receiver<HardwareEvent>,
        Vec<EncoderGpio>,
    ),
    Box<HardwareFault>,
> {
    let (event_tx, event_rx) = crate::runtime_handoff::channel::<HardwareEvent>();
    let event_sink = crate::encoder_queue::event_sink(event_tx);
    let mut encoders = Vec::new();
    let mut fault = HardwareFault::new();
    for (index, pins) in octessera_hal::pinmap::ENCODERS.iter().enumerate() {
        let id = match index {
            0 => "encoder_main",
            1 => "encoder_aux_1",
            2 => "encoder_aux_2",
            3 => "encoder_aux_3",
            _ => unreachable!("encoder pin count follows platform capabilities"),
        };
        match EncoderGpio::new(id, pins, event_sink.clone()) {
            Ok(encoder) => encoders.push(encoder),
            Err(error) => fault.push(id, error),
        }
    }
    if fault.is_empty() {
        Ok((event_rx, encoders))
    } else {
        Err(Box::new(fault))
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
