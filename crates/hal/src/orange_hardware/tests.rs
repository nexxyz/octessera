use super::{
    fallback_cleanup_steps, frame_chunk_ranges, timing, CleanupStep, INIT_COMMANDS,
    POST_DISPLAY_ON_MS, PRE_RESET_DELAY_MS, RESET_HIGH_MS, RESET_LOW_MS, RESET_SETTLE_MS,
};
use crate::board_profiles::ORANGE_PI_ZERO_2W_DEVICES;

#[test]
fn orange_descriptors_keep_exact_bus_identity() {
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.i2c.path, "/dev/i2c-2");
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.i2c.controller, "5002400.i2c");
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.spi.path, "/dev/spidev1.0");
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.spi.controller, "5011000.spi");
}

#[test]
fn oled_timing_matches_the_proven_raspberry_sequence() {
    assert_eq!(PRE_RESET_DELAY_MS, 250);
    assert_eq!(RESET_HIGH_MS, 100);
    assert_eq!(RESET_LOW_MS, 100);
    assert_eq!(RESET_SETTLE_MS, 250);
    assert_eq!(POST_DISPLAY_ON_MS, 100);
}

#[test]
fn transport_frame_chunks_are_bounded_and_complete() {
    let ranges = frame_chunk_ranges(3_000);
    assert!(ranges.iter().all(|range| range.start < range.end));
    assert_eq!(ranges.first().map(|range| range.start), Some(0));
    assert_eq!(ranges.last().map(|range| range.end), Some(3_000));
}

#[test]
fn fallback_cleanup_turns_display_off_before_black() {
    assert_eq!(
        fallback_cleanup_steps(),
        [CleanupStep::DisplayOff, CleanupStep::BlackFrame]
    );
}

#[test]
fn preserving_detach_has_no_cleanup_writes() {
    assert_eq!(
        super::fallback_cleanup_steps(),
        [CleanupStep::DisplayOff, CleanupStep::BlackFrame]
    );
    assert!(!super::should_run_cleanup(true));
    assert!(super::should_run_cleanup(false));
}

#[test]
fn oled_init_sends_the_exact_ssd1351_command_bytes() {
    let expected: [(u8, &[u8]); 21] = [
        (0xFD, &[0x12]),
        (0xFD, &[0xB1]),
        (0xAE, &[]),
        (0xB3, &[0xF1]),
        (0xCA, &[0x7F]),
        (0xA0, &[0x74]),
        (0x15, &[0x00, 0x7F]),
        (0x75, &[0x00, 0x7F]),
        (0xA1, &[0x00]),
        (0xA2, &[0x00]),
        (0xB5, &[0x00]),
        (0xAB, &[0x01]),
        (0xB1, &[0x32]),
        (0xBB, &[0x17]),
        (0xBE, &[0x05]),
        (0xA6, &[]),
        (0xC1, &[0xC8, 0x80, 0xC8]),
        (0xC7, &[0x0F]),
        (0xB4, &[0xA0, 0xB5, 0x55]),
        (0xB6, &[0x01]),
        (0xAF, &[]),
    ];
    assert_eq!(INIT_COMMANDS, expected);
    let bytes: usize = INIT_COMMANDS.iter().map(|(_, data)| 1 + data.len()).sum();
    assert_eq!(bytes, timing::DISPLAY_INITIALIZATION_SPI_BYTES);
}

#[test]
fn a_full_oled_frame_goes_out_in_32_chunks_of_1024_bytes() {
    let ranges = frame_chunk_ranges(timing::OLED_FRAME_BYTES);
    assert_eq!(ranges.len(), 32);
    assert!(ranges.iter().all(|range| range.len() == 1024));
    assert_eq!(timing::SPI_SPEED_HZ, 16_000_000);
}
