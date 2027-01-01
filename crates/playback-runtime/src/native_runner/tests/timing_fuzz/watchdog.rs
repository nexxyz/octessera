//! Ends the tests when a call into the runner never returns. A thread that loops for good cannot be
//! stopped and may eat memory until the machine does, so this ends the whole test process, with the
//! script that led there.

use super::act::Act;
use crate::test_hang_guard::TEST_HANG_GUARD;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

const LOOK: Duration = Duration::from_millis(100);
/// Looks without the call returning; a machine that sleeps looks no more either.
const LOOKS: u32 = (TEST_HANG_GUARD.as_millis() / LOOK.as_millis()) as u32;

#[derive(Default)]
struct Watched {
    calls: u64,
    in_call: bool,
    script: Vec<Act>,
}

pub(super) struct Watchdog(Arc<Mutex<Watched>>);

impl Watchdog {
    pub(super) fn new(case: String) -> Self {
        let test = std::thread::current().name().unwrap_or_default().to_owned();
        let watched = Arc::new(Mutex::new(Watched::default()));
        let seen = Arc::downgrade(&watched);
        std::thread::spawn(move || watch(&seen, &format!("{test}: {case}")));
        Self(watched)
    }

    /// Runs one call of the script `act` belongs to.
    pub(super) fn call<T>(&self, act: Act, call: impl FnOnce() -> T) -> T {
        {
            let mut watched = self.0.lock().unwrap();
            watched.calls += 1;
            watched.in_call = true;
            watched.script.push(act);
        }
        let result = call();
        self.0.lock().unwrap().in_call = false;
        result
    }

    pub(super) fn begin_script(&self) {
        self.0.lock().unwrap().script.clear();
    }
}

fn watch(watched: &Weak<Mutex<Watched>>, case: &str) {
    let (mut call, mut looks) = (0, 0);
    loop {
        std::thread::sleep(LOOK);
        let Some(watched) = watched.upgrade() else {
            return;
        };
        let Ok(watched) = watched.lock() else {
            return;
        };
        if !watched.in_call || watched.calls != call {
            (call, looks) = (watched.calls, 0);
            continue;
        }
        looks += 1;
        if looks == LOOKS {
            eprintln!(
                "{case}: the last act of this script never returns:\n{:?}",
                watched.script
            );
            std::process::exit(101);
        }
    }
}
