//! The Adafruit 1431 SSD1351 panel's own protocol, the same on both boards: SPI clock, reset
//! pulse, controller setup and the commands the drivers send while running.

pub const SPI_SPEED_HZ: u32 = 16_000_000;

pub const PRE_RESET_DELAY_MS: u64 = 250;
pub const RESET_HIGH_MS: u64 = 100;
pub const RESET_LOW_MS: u64 = 100;
pub const RESET_SETTLE_MS: u64 = 250;
pub const POST_INIT_MS: u64 = 100;

pub const CMD_SET_COLUMN_ADDR: u8 = 0x15;
pub const CMD_SET_ROW_ADDR: u8 = 0x75;
pub const CMD_WRITE_RAM: u8 = 0x5C;
pub const CMD_NORMAL_DISPLAY: u8 = 0xA6;
pub const CMD_DISPLAY_OFF: u8 = 0xAE;
pub const CMD_DISPLAY_ON: u8 = 0xAF;
pub const CMD_MASTER_CONTRAST: u8 = 0xC7;
/// The first and last column, or row, of the 128x128 panel.
pub const FULL_RANGE: [u8; 2] = [0x00, 0x7F];

/// Each command byte with its data bytes, sent in this order after the reset pulse. The panel
/// stays off: each caller writes its first frame before `display_on`, so the panel never shows
/// its power-on memory.
pub const INIT_COMMANDS: [(u8, &[u8]); 20] = [
    (0xFD, &[0x12]),
    (0xFD, &[0xB1]),
    (CMD_DISPLAY_OFF, &[]),
    (0xB3, &[0xF1]),
    (0xCA, &[0x7F]),
    (0xA0, &[0x74]),
    (CMD_SET_COLUMN_ADDR, &FULL_RANGE),
    (CMD_SET_ROW_ADDR, &FULL_RANGE),
    (0xA1, &[0x00]),
    (0xA2, &[0x00]),
    (0xB5, &[0x00]),
    (0xAB, &[0x01]),
    (0xB1, &[0x32]),
    (0xBB, &[0x17]),
    (0xBE, &[0x05]),
    (CMD_NORMAL_DISPLAY, &[]),
    (0xC1, &[0xC8, 0x80, 0xC8]),
    (CMD_MASTER_CONTRAST, &[0x0F]),
    (0xB4, &[0xA0, 0xB5, 0x55]),
    (0xB6, &[0x01]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oled_init_sends_the_exact_ssd1351_command_bytes() {
        let expected: [(u8, &[u8]); 20] = [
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
        ];
        assert_eq!(INIT_COMMANDS, expected);
        let bytes: usize = INIT_COMMANDS.iter().map(|(_, data)| 1 + data.len()).sum();
        assert_eq!(bytes, 44);
    }

    #[test]
    fn the_panel_resets_and_clocks_as_proven_on_the_raspberry() {
        assert_eq!(
            [
                PRE_RESET_DELAY_MS,
                RESET_HIGH_MS,
                RESET_LOW_MS,
                RESET_SETTLE_MS,
                POST_INIT_MS
            ],
            [250, 100, 100, 250, 100]
        );
        assert_eq!(SPI_SPEED_HZ, 16_000_000);
    }
}
