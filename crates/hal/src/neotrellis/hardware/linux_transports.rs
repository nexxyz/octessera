//! Opens each NeoTrellis board's Linux I2C transport, wrapped for the dev-only board check.

use crate::seesaw_transport::{LinuxSeesawTransport, SeesawTransport};

pub(super) fn open_linux_transports(
    i2c_path: &str,
    addresses: [u16; 4],
) -> Result<[Box<dyn SeesawTransport>; 4], String> {
    let dead = dev_dead_trellis();
    let [a, b, c, d] = addresses.map(|address| open_transport(i2c_path, address, &dead));
    Ok([a?, b?, c?, d?])
}

pub(super) fn open_transport(
    i2c_path: &str,
    address: u16,
    dead: &[u16],
) -> Result<Box<dyn SeesawTransport>, String> {
    let transport = LinuxSeesawTransport::new(i2c_path, address, "NeoTrellis")?;
    if dead.contains(&address) {
        return Ok(Box::new(DevDeadTransport(transport)));
    }
    Ok(Box::new(transport))
}

/// Dev-only board check: `OCTESSERA_DEV_DEAD_TRELLIS=0x31[,0x30]` makes those boards fail every
/// transaction while the marker file exists, as if they had gone silent.
const DEV_DEAD_TRELLIS_ENV: &str = "OCTESSERA_DEV_DEAD_TRELLIS";
const DEV_DEAD_TRELLIS_MARKER: &str = "/run/octessera-dev-dead-trellis";

pub(super) fn dev_dead_trellis() -> Vec<u16> {
    std::env::var(DEV_DEAD_TRELLIS_ENV)
        .unwrap_or_default()
        .split(',')
        .filter_map(|address| {
            let digits = address.trim().trim_start_matches("0x");
            u16::from_str_radix(digits.trim_start_matches("0X"), 16).ok()
        })
        .collect()
}

struct DevDeadTransport(LinuxSeesawTransport);

impl DevDeadTransport {
    fn silenced(&self) -> Result<(), String> {
        if std::path::Path::new(DEV_DEAD_TRELLIS_MARKER).exists() {
            return Err(format!("NeoTrellis silenced by {DEV_DEAD_TRELLIS_MARKER}"));
        }
        Ok(())
    }
}

impl SeesawTransport for DevDeadTransport {
    fn write(&mut self, base: u8, function: u8, data: &[u8]) -> Result<(), String> {
        self.silenced()?;
        self.0.write(base, function, data)
    }

    fn read(&mut self, base: u8, function: u8, buffer: &mut [u8]) -> Result<(), String> {
        self.silenced()?;
        self.0.read(base, function, buffer)
    }
}
