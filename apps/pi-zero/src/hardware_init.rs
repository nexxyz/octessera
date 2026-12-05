use octessera_hal::{NeoKey, NeoTrellis, SeesawInterrupt};

use crate::control_inputs::{claim_control_inputs, EncoderInputs};
use crate::hardware_fault::HardwareFault;

pub(crate) struct ControlSurface {
    pub(crate) trellis: NeoTrellis,
    pub(crate) neokey: NeoKey,
    pub(crate) input_interrupt: SeesawInterrupt,
    pub(crate) encoders: EncoderInputs,
}

/// Claims both boards' control surface after the opened Trellis and NeoKey. Any failure,
/// including one already in `fault`, returns the hardware fault with the devices and encoders
/// that did open kept as its outputs and wake inputs.
pub(crate) fn claim_control_surface(
    mut fault: HardwareFault,
    trellis: Result<NeoTrellis, String>,
    neokey: Result<NeoKey, String>,
) -> Result<ControlSurface, Box<HardwareFault>> {
    let trellis = trellis.map_err(|error| fault.push("TRELLIS", error)).ok();
    let neokey = neokey.map_err(|error| fault.push("NEOKEY", error)).ok();
    let (input_interrupt, encoders) = claim_control_inputs(&mut fault);
    match (trellis, neokey, input_interrupt, encoders) {
        (Some(trellis), Some(neokey), Some(input_interrupt), Ok(encoders)) if fault.is_empty() => {
            Ok(ControlSurface {
                trellis,
                neokey,
                input_interrupt,
                encoders,
            })
        }
        (trellis, neokey, _, encoders) => {
            fault.attach_outputs(trellis, neokey);
            let (events, encoders) = encoders.unwrap_or_else(|opened| opened);
            fault.attach_wake_encoders(events, encoders);
            Err(Box::new(fault))
        }
    }
}

#[cfg(all(test, board_host))]
mod tests {
    use super::*;

    #[test]
    fn an_earlier_fault_keeps_the_opened_surface_as_fault_outputs() {
        let mut fault = HardwareFault::new();
        fault.push("I2C", "bus missing".into());

        let fault = claim_control_surface(fault, NeoTrellis::new("i2c"), NeoKey::new("i2c"))
            .err()
            .expect("an I2C failure is a hardware fault");

        assert_eq!(fault.failure_names(), "I2C");
        assert_eq!(fault.attached_trellis_neokey_wake(), [true, true, true]);
    }

    #[test]
    fn failed_devices_are_named_in_open_order() {
        let fault = claim_control_surface(
            HardwareFault::new(),
            Err("trellis missing".into()),
            Err("neokey missing".into()),
        )
        .err()
        .expect("missing devices are a hardware fault");

        assert_eq!(fault.failure_names(), "TRELLIS,NEOKEY");
        assert_eq!(fault.attached_trellis_neokey_wake(), [false, false, true]);
    }

    #[test]
    fn a_complete_surface_is_claimed() {
        assert!(claim_control_surface(
            HardwareFault::new(),
            NeoTrellis::new("i2c"),
            NeoKey::new("i2c")
        )
        .is_ok());
    }
}
