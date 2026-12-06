use super::{fallback_cleanup_steps, CleanupStep};
use crate::board_profiles::ORANGE_PI_ZERO_2W_DEVICES;

#[test]
fn orange_descriptors_keep_exact_bus_identity() {
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.i2c.path, "/dev/i2c-2");
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.i2c.controller, "5002400.i2c");
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.spi.path, "/dev/spidev1.0");
    assert_eq!(ORANGE_PI_ZERO_2W_DEVICES.spi.controller, "5011000.spi");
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
