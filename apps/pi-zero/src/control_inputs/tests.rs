use super::*;
use crate::hardware_fault::{fault_screen, retries_audio};

const BUSY: &str = "line request failed: Device or resource busy (os error 16)";

fn encoders_not_found() -> (&'static str, Vec<String>) {
    (
        "HARDWARE FAULT",
        [
            "Encoders",
            "not found",
            "",
            "Unplug power and",
            "plug it back in.",
        ]
        .map(str::to_string)
        .to_vec(),
    )
}

#[test]
fn a_failed_encoder_line_enters_hardware_fault_mode_naming_the_encoders() {
    let mut fault = HardwareFault::new();
    let mut tried = Vec::new();
    let claimed = claim_each(&ENCODER_PINS, &mut fault, |id, _| {
        tried.push(id);
        if id == "encoder_aux_2" {
            Err(BUSY.to_string())
        } else {
            Ok(id)
        }
    });
    assert!(claimed.is_none());
    assert_eq!(tried, ENCODER_IDS);
    assert!(!retries_audio(&fault));
    assert_eq!(fault_screen(&fault), encoders_not_found());
}

#[test]
fn every_encoder_claims_in_main_then_aux_order() {
    let mut fault = HardwareFault::new();
    let claimed = claim_each(&ENCODER_PINS, &mut fault, |id, _| Ok(id));
    assert_eq!(
        claimed,
        Some(vec![
            "encoder_main",
            "encoder_aux_1",
            "encoder_aux_2",
            "encoder_aux_3"
        ])
    );
}

#[test]
fn a_failed_seesaw_interrupt_line_enters_hardware_fault_mode_naming_the_key_signal() {
    let mut fault = HardwareFault::new();
    fault.push("SEESAW_INT", BUSY.to_string());
    assert!(!retries_audio(&fault));
    assert_eq!(
        fault_screen(&fault),
        (
            "HARDWARE FAULT",
            [
                "Key signal",
                "not found",
                "",
                "Unplug power,",
                "check grid cable,",
                "plug it back in.",
            ]
            .map(str::to_string)
            .to_vec(),
        )
    );
}
