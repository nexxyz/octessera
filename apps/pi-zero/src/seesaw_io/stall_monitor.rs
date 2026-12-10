use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Weak;
use std::thread;
use std::time::{Duration, Instant};

const SEESAW_HEALTH_CHECK_INTERVAL: Duration = Duration::from_secs(1);
pub(super) const SEESAW_STALL_TIMEOUT: Duration = Duration::from_secs(5);
/// The exit save can wait for its store barrier twice.
const SEESAW_STALL_EXIT_SAVE_GRACE: Duration =
    Duration::from_secs(2 * crate::host_power_lifecycle::EXIT_SAVE_BARRIER_TIMEOUT.as_secs() + 2);

pub(super) fn seesaw_worker_has_stalled(
    last_generation: &mut u64,
    last_progress_at: &mut Instant,
    current_generation: u64,
    now: Instant,
) -> bool {
    if current_generation != *last_generation {
        *last_generation = current_generation;
        *last_progress_at = now;
        return false;
    }
    now.saturating_duration_since(*last_progress_at) >= SEESAW_STALL_TIMEOUT
}

/// Watches the worker's successful-scan count until the worker ends. A board that stays silent
/// is a hardware fault: the runtime loop saves, exits with status 1, and the restart opens the
/// hardware fault screen naming the part.
pub(super) fn spawn(scan_generation: Weak<AtomicU64>) {
    let _monitor = thread::spawn(move || {
        let mut last_generation = 0;
        let mut last_progress_at = Instant::now();
        loop {
            thread::sleep(SEESAW_HEALTH_CHECK_INTERVAL);
            let Some(current_generation) = scan_generation
                .upgrade()
                .map(|generation| generation.load(Ordering::Relaxed))
            else {
                return;
            };
            if seesaw_worker_has_stalled(
                &mut last_generation,
                &mut last_progress_at,
                current_generation,
                Instant::now(),
            ) {
                eprintln!(
                    "critical Seesaw worker stall: no successful input scan for {}s; saving and exiting for service restart",
                    SEESAW_STALL_TIMEOUT.as_secs()
                );
                crate::shutdown_signal::request_stall_exit();
                thread::sleep(SEESAW_STALL_EXIT_SAVE_GRACE);
                eprintln!("Seesaw stall exit did not finish; exiting without it");
                std::process::exit(1);
            }
        }
    });
}
