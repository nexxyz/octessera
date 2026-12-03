use super::*;
use crate::hardware_fault::{fault_screen, retries_audio, wait_for_wake, Wake};
use std::time::{Duration, Instant};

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
fn a_failed_encoder_line_enters_hardware_fault_mode_and_the_opened_encoders_wake_it() {
    let mut fault = HardwareFault::new();
    let (event_tx, event_rx) = crate::runtime_handoff::channel();
    let event_sink = crate::encoder_queue::event_sink(event_tx);
    let mut tried = Vec::new();
    let claimed = claim_each(
        &ENCODER_PINS,
        |id, error| fault.push(id, error),
        |id, _| {
            tried.push(id);
            if id == "encoder_aux_2" {
                Err(BUSY.to_string())
            } else {
                Ok((id, event_sink.clone()))
            }
        },
    );
    drop(event_sink);
    let Err(opened) = claimed else {
        panic!("a failed encoder line must not claim the encoders as complete");
    };
    assert_eq!(tried, ENCODER_IDS);
    assert_eq!(
        opened.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        ["encoder_main", "encoder_aux_1", "encoder_aux_3"]
    );
    assert!(!retries_audio(&fault));
    assert_eq!(fault_screen(&fault), encoders_not_found());

    let (_, aux_3) = &opened[2];
    aux_3(HardwareEvent::EncoderPress {
        id: "encoder_aux_3",
    });
    fault.attach_wake_encoders(event_rx, opened);
    assert!(matches!(
        fault.wake_events().map(|events| events.try_recv()),
        Some(Ok(HardwareEvent::EncoderPress {
            id: "encoder_aux_3"
        }))
    ));
}

#[test]
fn when_every_encoder_line_fails_the_fault_screen_loses_its_wake_input_and_stays_lit() {
    let mut fault = HardwareFault::new();
    let (event_tx, event_rx) = crate::runtime_handoff::channel();
    let event_sink = crate::encoder_queue::event_sink(event_tx);
    let claimed = claim_each(
        &ENCODER_PINS,
        |id, error| fault.push(id, error),
        |_, _| Err::<(), _>(BUSY.to_string()),
    );
    drop(event_sink);
    let Err(opened) = claimed else {
        panic!("failed encoder lines must not claim the encoders as complete");
    };
    assert!(opened.is_empty());
    assert_eq!(fault_screen(&fault), encoders_not_found());
    fault.attach_wake_encoders(event_rx, opened);
    let events = fault.wake_events().expect("wake input attached");
    assert_eq!(
        wait_for_wake(events, Instant::now() + Duration::from_millis(20)),
        Wake::Lost
    );
}

#[test]
fn every_encoder_claims_in_main_then_aux_order() {
    let claimed = claim_each(
        &ENCODER_PINS,
        |id, error| panic!("{id} failed: {error}"),
        |id, _| Ok(id),
    );
    assert_eq!(
        claimed.ok(),
        Some(vec![
            "encoder_main",
            "encoder_aux_1",
            "encoder_aux_2",
            "encoder_aux_3"
        ])
    );
}

#[test]
fn the_seesaw_interrupt_fault_screen_names_the_key_signal() {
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
