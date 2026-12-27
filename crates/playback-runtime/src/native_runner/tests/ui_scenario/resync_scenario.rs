use super::device_driver::DeviceDriver;

pub(super) fn run() {
    let mut device = DeviceDriver::new();
    for (x, y) in [(2, 3), (3, 3), (2, 4), (3, 4)] {
        device.press_grid(x, y);
    }
    let grid_before = device.active_grid_tile(2, 3);

    device.configure_external_clock();
    device.start();
    device.external_clock(1);
    device.set_external_clock_position(95);
    device.arm_external_resync();
    assert!(device.pending_resync());

    device.external_clock(2);

    assert!(!device.pending_resync());
    assert_eq!(device.active_grid_tile(2, 3), grid_before);
    assert_eq!(device.snapshot()["transport"]["ppqnPulse"], 1);
    assert_eq!(device.snapshot()["transport"]["playing"], true);
}
