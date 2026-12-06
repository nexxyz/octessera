use super::panel::{
    CMD_DISPLAY_OFF, CMD_DISPLAY_ON, CMD_MASTER_CONTRAST, CMD_NORMAL_DISPLAY, CMD_SET_COLUMN_ADDR,
    CMD_SET_ROW_ADDR, CMD_WRITE_RAM, FULL_RANGE, INIT_COMMANDS, POST_DISPLAY_ON_MS,
    PRE_RESET_DELAY_MS, RESET_HIGH_MS, RESET_LOW_MS, RESET_SETTLE_MS, SPI_SPEED_HZ,
};
use super::{rotated_row_window, FRAME_BYTES, HEIGHT};
use crate::pinmap::{OLED_DC, OLED_RST, OLED_SPI_CHUNK_BYTES, SPI_BUS};
use rppal::gpio::{Gpio, OutputPin};
use spidev::Spidev;
use std::io::Write;
use std::ops::Range;
use std::thread::sleep;
use std::time::Duration;

/// OLED display driver
pub struct OledSsd1351 {
    spi: Spidev,
    dc: OutputPin,
    _rst: OutputPin,
    window: Vec<u8>,
}

impl OledSsd1351 {
    /// Initialize OLED on SPI bus 0
    pub fn new() -> Result<Self, String> {
        Self::open(false)
    }

    pub fn adopt_existing() -> Result<Self, String> {
        Self::open(true)
    }

    pub fn detach_preserving(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn open(preserve_existing: bool) -> Result<Self, String> {
        let startup_plan = crate::oled_startup_plan::OledStartupPlan::new(preserve_existing);
        // Open SPI device
        let mut spi = Spidev::open(SPI_BUS).map_err(|e| format!("SPI open failed: {}", e))?;

        // Configure SPI: mode 0, 8-bit.
        let mut config = spidev::SpidevOptions::new();
        config.mode(spidev::SpiModeFlags::SPI_MODE_0);
        config.max_speed_hz(SPI_SPEED_HZ);
        config.bits_per_word(8);
        spi.configure(&config)
            .map_err(|e| format!("SPI configure failed: {}", e))?;

        // Get GPIO handles
        let gpio = Gpio::new().map_err(|e| e.to_string())?;
        let mut dc = gpio.get(OLED_DC).map_err(|e| e.to_string())?.into_output();
        let mut rst = gpio
            .get(OLED_RST)
            .map_err(|e| e.to_string())?
            .into_output_high();

        if !startup_plan.operations().is_empty() {
            sleep(Duration::from_millis(PRE_RESET_DELAY_MS));

            // Hardware reset pulse
            rst.set_high();
            sleep(Duration::from_millis(RESET_HIGH_MS));
            rst.set_low();
            sleep(Duration::from_millis(RESET_LOW_MS));
            rst.set_high();
            sleep(Duration::from_millis(RESET_SETTLE_MS));

            for (command, data) in INIT_COMMANDS {
                Self::write_command(&mut spi, &mut dc, command, data)?;
            }
            sleep(Duration::from_millis(POST_DISPLAY_ON_MS));
        }

        Ok(Self {
            spi,
            dc,
            _rst: rst,
            window: Vec::with_capacity(FRAME_BYTES),
        })
    }

    /// Write command + optional data bytes
    fn write_command(
        spi: &mut Spidev,
        dc: &mut OutputPin,
        cmd: u8,
        data: &[u8],
    ) -> Result<(), String> {
        // DC low = command
        dc.set_low();
        spi.write_all(&[cmd])
            .map_err(|e| format!("SPI write failed: {}", e))?;

        if !data.is_empty() {
            // DC high = data
            dc.set_high();
            write_all_chunked(spi, data).map_err(|e| format!("SPI write failed: {}", e))?;
        }

        Ok(())
    }

    /// Write pre-rendered RGB565 frame (128x128x2 bytes)
    pub fn write_frame(&mut self, pixels: &[u8]) -> Result<(), String> {
        self.write_rows(pixels, 0..HEIGHT)
    }

    /// Writes only logical rows `rows` of a pre-rendered frame, as one RAM window.
    pub fn write_rows(&mut self, pixels: &[u8], rows: Range<usize>) -> Result<(), String> {
        let columns = rotated_row_window(pixels, rows, &mut self.window)?;
        Self::write_command(&mut self.spi, &mut self.dc, CMD_SET_COLUMN_ADDR, &columns)?;
        Self::write_command(&mut self.spi, &mut self.dc, CMD_SET_ROW_ADDR, &FULL_RANGE)?;
        Self::write_command(&mut self.spi, &mut self.dc, CMD_WRITE_RAM, &[])?;
        self.dc.set_high();
        write_all_chunked(&mut self.spi, &self.window)
            .map_err(|e| format!("SPI window write failed: {}", e))
    }

    pub fn display_on(&mut self) -> Result<(), String> {
        Self::write_command(&mut self.spi, &mut self.dc, CMD_NORMAL_DISPLAY, &[])?;
        Self::write_command(&mut self.spi, &mut self.dc, CMD_DISPLAY_ON, &[])
    }

    pub fn display_off(&mut self) -> Result<(), String> {
        Self::write_command(&mut self.spi, &mut self.dc, CMD_DISPLAY_OFF, &[])
    }

    /// Sets the master contrast current step (C7h), 0..=15.
    pub fn set_master_contrast(&mut self, step: u8) -> Result<(), String> {
        Self::write_command(
            &mut self.spi,
            &mut self.dc,
            CMD_MASTER_CONTRAST,
            &[step.min(0x0F)],
        )
    }
}

fn write_all_chunked(spi: &mut Spidev, data: &[u8]) -> std::io::Result<()> {
    for chunk in data.chunks(OLED_SPI_CHUNK_BYTES) {
        spi.write_all(chunk)?;
    }
    Ok(())
}
