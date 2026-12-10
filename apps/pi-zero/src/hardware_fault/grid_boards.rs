//! Which grid board failed: the fault screen lights each board that answers in its own color.

use platform_core::palette;

/// Each grid board, in driver order, as seen from the play surface, lit in its Hardware Test
/// corner color.
pub(super) const GRID_BOARDS: [(&str, [u8; 3]); 4] = [
    ("upper left", palette::BLUE),
    ("upper right", palette::WHITE),
    ("lower left", palette::MAGENTA),
    ("lower right", palette::GREEN),
];
const GRID_BOARD_DIM: u8 = 6;

#[cfg(board_orange)]
fn grid_bus() -> (&'static str, [u16; 4]) {
    let devices = octessera_hal::board_profiles::ORANGE_PI_ZERO_2W_DEVICES;
    (devices.i2c.path, devices.trellis_addrs)
}

#[cfg(board_not_orange)]
fn grid_bus() -> (&'static str, [u16; 4]) {
    (
        octessera_hal::pinmap::I2C_PATH,
        octessera_hal::pinmap::TRELLIS_ADDRS,
    )
}

/// Lights every grid board that answers in its own color and returns the ones that stay dark.
pub(super) fn light_grid_boards() -> Vec<(&'static str, u16)> {
    let (path, addresses) = grid_bus();
    let colors = GRID_BOARDS.map(|(_, color)| crate::render::dim(color, GRID_BOARD_DIM));
    octessera_hal::neotrellis::light_each_board(path, addresses, colors)
        .into_iter()
        .zip(GRID_BOARDS.iter().zip(addresses))
        .filter_map(|(result, (&(position, _), address))| {
            let error = result.err()?;
            eprintln!("grid board {position} 0x{address:02X} stays dark: {error}");
            Some((position, address))
        })
        .collect()
}
