use octessera_hal::{I2CBus, NeoKey, NeoTrellis};

use crate::control_inputs::claim_encoders;
use crate::hardware_fault::HardwareFault;
use crate::hardware_test_noise::input_idle_noise_check;

pub(crate) fn run_noise_only() -> bool {
    println!("octessera no-touch hardware noise test mode");
    let options = NoiseTestOptions::from_args();
    let _i2c = match I2CBus::new(1) {
        Ok(bus) => bus,
        Err(error) => return fail(format!("I2C init failed: {error}")),
    };
    let mut trellis = if options.skip_trellis {
        println!("SKIP NeoTrellis noise source");
        None
    } else {
        match NeoTrellis::new("/dev/i2c-1") {
            Ok(trellis) => Some(trellis),
            Err(error) => return fail(format!("NeoTrellis init failed: {error}")),
        }
    };
    let mut neokey = if options.skip_neokey {
        println!("SKIP NeoKey noise source");
        None
    } else {
        match NeoKey::new("/dev/i2c-1") {
            Ok(neokey) => Some(neokey),
            Err(error) => return fail(format!("NeoKey init failed: {error}")),
        }
    };
    let encoder_handles = if options.skip_encoders {
        println!("SKIP encoder noise source");
        None
    } else {
        let mut fault = HardwareFault::new();
        match claim_encoders(|id, error| fault.push(id, error)) {
            Ok(encoders) => Some(encoders),
            Err(_) => return fail(format!("encoder init failed: {}", fault.summary())),
        }
    };
    let outcome = input_idle_noise_check(
        trellis.as_mut(),
        neokey.as_mut(),
        encoder_handles.as_ref().map(|(event_rx, _)| event_rx),
    );
    print_summary(&outcome.warnings, &outcome.failures);
    if outcome.passed {
        println!("PASS no-touch hardware noise test complete");
    } else {
        println!("FAIL no-touch hardware noise test complete");
    }
    outcome.passed
}

struct NoiseTestOptions {
    skip_trellis: bool,
    skip_neokey: bool,
    skip_encoders: bool,
}

impl NoiseTestOptions {
    fn from_args() -> Self {
        let args = std::env::args().skip(1).collect::<Vec<_>>();
        Self {
            skip_trellis: args.iter().any(|arg| arg == "--skip-trellis"),
            skip_neokey: args.iter().any(|arg| arg == "--skip-neokey"),
            skip_encoders: args.iter().any(|arg| arg == "--skip-encoders"),
        }
    }
}

fn print_summary(warnings: &[String], failures: &[String]) {
    println!(
        "SUMMARY warnings={} failures={}",
        warnings.len(),
        failures.len()
    );
    for warning in warnings {
        println!("SUMMARY WARN {warning}");
    }
    for failure in failures {
        println!("SUMMARY FAIL {failure}");
    }
}

fn fail(message: String) -> bool {
    println!("FAIL {message}");
    false
}
