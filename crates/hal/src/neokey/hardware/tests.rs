use super::*;
use std::sync::{Arc, Mutex, MutexGuard};

const KEY0: [bool; 4] = [true, false, false, false];

#[test]
fn a_press_counts_on_its_first_edge() {
    let mut debouncer = NeoKeyDebouncer::default();
    let start = Instant::now();

    assert_eq!(debouncer.update([false; 4], start), [false; 4]);
    assert_eq!(debouncer.update(KEY0, start), KEY0);
    assert!(!debouncer.settling());
}

#[test]
fn bounce_inside_the_lockout_is_ignored() {
    let mut debouncer = NeoKeyDebouncer::default();
    let start = Instant::now();

    debouncer.update(KEY0, start);
    let bounce = start + Duration::from_millis(1);
    assert_eq!(debouncer.update([false; 4], bounce), KEY0);
    assert!(debouncer.settling());
    let bounce_back = start + Duration::from_millis(2);
    assert_eq!(debouncer.update(KEY0, bounce_back), KEY0);
    assert!(!debouncer.settling());
}

#[test]
fn a_release_inside_the_lockout_lands_on_the_next_scan_after_it() {
    let mut debouncer = NeoKeyDebouncer::default();
    let start = Instant::now();

    debouncer.update(KEY0, start);
    let early_release = start + NEOKEY_LOCKOUT - Duration::from_millis(1);
    assert_eq!(debouncer.update([false; 4], early_release), KEY0);
    assert!(debouncer.settling());
    assert_eq!(
        debouncer.update([false; 4], start + NEOKEY_LOCKOUT),
        [false; 4]
    );
    assert!(!debouncer.settling());
}

#[test]
fn a_release_after_the_lockout_counts_at_once_and_locks_again() {
    let mut debouncer = NeoKeyDebouncer::default();
    let start = Instant::now();

    debouncer.update(KEY0, start);
    let release = start + Duration::from_millis(40);
    assert_eq!(debouncer.update([false; 4], release), [false; 4]);
    let release_bounce = release + Duration::from_millis(2);
    assert_eq!(debouncer.update(KEY0, release_bounce), [false; 4]);
}

#[test]
fn a_glitch_the_reread_does_not_confirm_keeps_the_stable_level() {
    assert_eq!(
        confirmed_by_reread(
            [true, true, false, false],
            [true, false, false, false],
            [false; 4]
        ),
        (KEY0, [false, true, false, false])
    );
}

#[test]
fn a_release_the_reread_does_not_confirm_keeps_the_key_held() {
    assert_eq!(confirmed_by_reread([false; 4], KEY0, KEY0), (KEY0, KEY0));
}

/// The NeoKey reports pressed keys as low bits 4 to 7.
const RAW_NOTHING_PRESSED: u32 = 0xF0;
const RAW_KEY0_PRESSED: u32 = 0xE0;

#[test]
fn a_one_read_glitch_on_the_bus_is_no_press() {
    let (transport, state) = fake_state();
    let mut neokey = NeoKey::from_transport(Box::new(transport)).unwrap();
    lock_state(&state).glitched_gpio_read = Some(RAW_KEY0_PRESSED);

    assert!(neokey.scan().unwrap().iter().all(|(_, pressed)| !pressed));
    assert!(neokey.settling());
    assert!(neokey.scan().unwrap().iter().all(|(_, pressed)| !pressed));
    assert!(!neokey.settling());
}

#[test]
fn a_press_after_a_disagreeing_pair_counts_on_the_settle_rescan() {
    let (transport, state) = fake_state();
    let mut neokey = NeoKey::from_transport(Box::new(transport)).unwrap();
    {
        let mut state = lock_state(&state);
        state.raw_state = RAW_NOTHING_PRESSED;
        state.glitched_gpio_read = Some(RAW_KEY0_PRESSED);
    }

    assert_eq!(neokey.scan().unwrap()[0], (0, false));
    assert!(neokey.settling());
    lock_state(&state).raw_state = RAW_KEY0_PRESSED;
    assert_eq!(neokey.scan().unwrap()[0], (0, true));
}

#[test]
fn a_real_press_counts_on_the_scan_that_first_sees_it() {
    let (transport, state) = fake_state();
    let mut neokey = NeoKey::from_transport(Box::new(transport)).unwrap();
    lock_state(&state).raw_state = RAW_KEY0_PRESSED;

    assert_eq!(neokey.scan().unwrap()[0], (0, true));
}

/// The board app's `NEOKEY_SETTLE_SCAN_INTERVAL` (apps/pi-zero seesaw_io/scan_schedule.rs).
const SETTLE_RESCAN: Duration = Duration::from_millis(4);

#[test]
fn a_release_inside_the_lockout_lands_within_one_rescan_after_it() {
    let mut debouncer = NeoKeyDebouncer::default();
    let start = Instant::now();

    debouncer.update(KEY0, start);
    let mut scan_at = start + Duration::from_millis(1);
    while debouncer.update([false; 4], scan_at) == KEY0 {
        assert!(debouncer.settling());
        scan_at += SETTLE_RESCAN;
    }
    assert!(scan_at < start + NEOKEY_LOCKOUT + SETTLE_RESCAN);
    assert!(!debouncer.settling());
}

#[test]
fn keys_lock_out_independently() {
    let mut debouncer = NeoKeyDebouncer::default();
    let start = Instant::now();

    debouncer.update(KEY0, start);
    let second = start + Duration::from_millis(1);
    assert_eq!(
        debouncer.update([false, true, false, false], second),
        [true, true, false, false]
    );
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Transaction {
    Write {
        base: u8,
        function: u8,
        data: Vec<u8>,
    },
    Read {
        base: u8,
        function: u8,
        length: usize,
    },
}

#[derive(Default)]
struct FakeState {
    transactions: Vec<Transaction>,
    hw_id: u8,
    raw_state: u32,
    glitched_gpio_read: Option<u32>,
    fail_write_at: Option<usize>,
    fail_read_at: Option<usize>,
    fail_reads: bool,
    write_calls: usize,
    read_calls: usize,
}

struct FakeTransport {
    state: Arc<Mutex<FakeState>>,
}

fn lock_state(state: &Arc<Mutex<FakeState>>) -> MutexGuard<'_, FakeState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SeesawTransport for FakeTransport {
    fn write(&mut self, base: u8, function: u8, data: &[u8]) -> Result<(), String> {
        let mut state = lock_state(&self.state);
        state.write_calls += 1;
        state.transactions.push(Transaction::Write {
            base,
            function,
            data: data.to_vec(),
        });
        if state.fail_write_at == Some(state.write_calls) {
            return Err("fake write failure".into());
        }
        Ok(())
    }

    fn read(&mut self, base: u8, function: u8, buffer: &mut [u8]) -> Result<(), String> {
        let mut state = lock_state(&self.state);
        state.read_calls += 1;
        state.transactions.push(Transaction::Read {
            base,
            function,
            length: buffer.len(),
        });
        if state.fail_reads || state.fail_read_at == Some(state.read_calls) {
            return Err("fake read failure".into());
        }
        let response = match (base, function) {
            (SEESAW_STATUS_BASE, SEESAW_HW_ID) => vec![state.hw_id],
            (SEESAW_GPIO_BASE, SEESAW_GPIO_BULK) => {
                let raw = state.glitched_gpio_read.take().unwrap_or(state.raw_state);
                raw.to_be_bytes().to_vec()
            }
            _ => vec![0; buffer.len()],
        };
        if response.len() != buffer.len() {
            return Err("fake response length mismatch".into());
        }
        buffer.copy_from_slice(&response);
        Ok(())
    }
}

fn fake_state() -> (FakeTransport, Arc<Mutex<FakeState>>) {
    let state = Arc::new(Mutex::new(FakeState {
        hw_id: 0x84,
        raw_state: RAW_NOTHING_PRESSED,
        ..FakeState::default()
    }));
    (
        FakeTransport {
            state: Arc::clone(&state),
        },
        state,
    )
}

fn expected_init() -> Vec<Transaction> {
    let mask = NEOKEY_BUTTON_MASK.to_be_bytes().to_vec();
    let mut transactions = vec![
        Transaction::Write {
            base: SEESAW_STATUS_BASE,
            function: SEESAW_SW_RESET,
            data: vec![0xFF],
        },
        Transaction::Read {
            base: SEESAW_STATUS_BASE,
            function: SEESAW_HW_ID,
            length: 1,
        },
        Transaction::Write {
            base: SEESAW_GPIO_BASE,
            function: SEESAW_GPIO_DIRCLR_BULK,
            data: mask.clone(),
        },
        Transaction::Write {
            base: SEESAW_GPIO_BASE,
            function: SEESAW_GPIO_PULLENSET,
            data: mask.clone(),
        },
        Transaction::Write {
            base: SEESAW_GPIO_BASE,
            function: SEESAW_GPIO_BULK_SET,
            data: mask.clone(),
        },
    ];
    transactions.extend([
        Transaction::Write {
            base: SEESAW_GPIO_BASE,
            function: SEESAW_GPIO_INTENSET,
            data: mask,
        },
        Transaction::Write {
            base: SEESAW_NEOPIXEL_BASE,
            function: SEESAW_NEOPIXEL_PIN,
            data: vec![NEOKEY_NEOPIXEL_PIN],
        },
        Transaction::Write {
            base: SEESAW_NEOPIXEL_BASE,
            function: SEESAW_NEOPIXEL_BUF_LENGTH,
            data: NEOKEY_LED_BYTES.to_be_bytes().to_vec(),
        },
        Transaction::Read {
            base: SEESAW_GPIO_BASE,
            function: SEESAW_GPIO_INTFLAG,
            length: 4,
        },
    ]);
    transactions
}

#[test]
fn initializes_in_exact_order_with_interrupts_enabled() {
    let (transport, state) = fake_state();
    NeoKey::from_transport(Box::new(transport)).unwrap();
    assert_eq!(lock_state(&state).transactions, expected_init());
}

#[test]
fn validates_hw_id() {
    let (transport, state) = fake_state();
    lock_state(&state).hw_id = 0x12;
    let error = NeoKey::from_transport(Box::new(transport))
        .err()
        .expect("invalid HW ID should fail");
    assert!(error.contains("NeoKey HW ID invalid: 0x12"));
}

#[test]
fn maps_active_low_button_bits() {
    assert_eq!(
        neokey_buttons_from_raw(0x000000A0),
        [true, false, true, false]
    );
}

#[test]
fn retains_injected_transport_for_scan_and_led_transactions() {
    let (transport, state) = fake_state();
    let mut neokey = NeoKey::from_transport(Box::new(transport)).unwrap();
    lock_state(&state).transactions.clear();

    assert_eq!(neokey.raw_button_state().unwrap(), RAW_NOTHING_PRESSED);
    neokey.set_led(2, 0x11, 0x22, 0x33).unwrap();

    assert_eq!(
        lock_state(&state).transactions,
        [
            Transaction::Read {
                base: SEESAW_GPIO_BASE,
                function: SEESAW_GPIO_BULK,
                length: 4,
            },
            Transaction::Write {
                base: SEESAW_NEOPIXEL_BASE,
                function: SEESAW_NEOPIXEL_BUF,
                data: vec![0, 6, 0x22, 0x11, 0x33],
            },
            Transaction::Write {
                base: SEESAW_NEOPIXEL_BASE,
                function: SEESAW_NEOPIXEL_SHOW,
                data: Vec::new(),
            },
        ]
    );
}

#[test]
fn retries_a_transient_write_failure_without_sleeping() {
    let (transport, state) = fake_state();
    lock_state(&state).fail_write_at = Some(1);

    NeoKey::from_transport(Box::new(transport)).unwrap();

    let state = lock_state(&state);
    let transactions = &state.transactions;
    assert_eq!(
        transactions
            .iter()
            .filter(|transaction| matches!(
                transaction,
                Transaction::Write {
                    base: SEESAW_STATUS_BASE,
                    function: SEESAW_SW_RESET,
                    ..
                }
            ))
            .count(),
        2
    );
}

#[test]
fn retries_a_transient_read_failure_without_sleeping() {
    let (transport, state) = fake_state();
    lock_state(&state).fail_read_at = Some(1);

    NeoKey::from_transport(Box::new(transport)).unwrap();

    let hw_id_reads = lock_state(&state)
        .transactions
        .iter()
        .filter(|transaction| {
            matches!(
                transaction,
                Transaction::Read {
                    base: SEESAW_STATUS_BASE,
                    function: SEESAW_HW_ID,
                    ..
                }
            )
        })
        .count();
    assert_eq!(hw_id_reads, 2);
}

#[test]
fn propagates_a_persistent_read_failure_after_retries() {
    let (transport, state) = fake_state();
    lock_state(&state).fail_reads = true;
    let error = NeoKey::from_transport(Box::new(transport))
        .err()
        .expect("read failure should fail initialization");

    assert!(error.contains("NeoKey HW ID read failed: fake read failure"));
    assert_eq!(lock_state(&state).read_calls, 3);
}

fn interrupt_scan() -> Vec<Transaction> {
    vec![
        Transaction::Read {
            base: SEESAW_GPIO_BASE,
            function: SEESAW_GPIO_INTFLAG,
            length: 4,
        },
        Transaction::Read {
            base: SEESAW_GPIO_BASE,
            function: SEESAW_GPIO_BULK,
            length: 4,
        },
    ]
}

#[test]
fn answering_again_after_a_failed_scan_re_applies_the_setup_once() {
    let (transport, state) = fake_state();
    let mut neokey = NeoKey::from_transport(Box::new(transport)).unwrap();
    lock_state(&state).fail_reads = true;
    assert!(neokey.scan_interrupts().is_err());
    assert!(!neokey.take_led_refresh());
    {
        let mut state = lock_state(&state);
        state.fail_reads = false;
        state.transactions.clear();
    }

    neokey.scan_interrupts().unwrap();

    let mut expected = expected_init().split_off(1);
    expected.extend(interrupt_scan());
    assert_eq!(lock_state(&state).transactions, expected);
    assert!(neokey.take_led_refresh());
    assert!(!neokey.take_led_refresh());
    lock_state(&state).transactions.clear();
    neokey.scan_interrupts().unwrap();
    assert_eq!(lock_state(&state).transactions, interrupt_scan());
}

#[test]
fn a_failed_led_write_sets_the_board_up_again_on_the_next_scan() {
    let (transport, state) = fake_state();
    let mut neokey = NeoKey::from_transport(Box::new(transport)).unwrap();
    {
        let mut state = lock_state(&state);
        state.fail_write_at = Some(state.write_calls + 1);
    }
    assert!(neokey.set_led(0, 1, 2, 3).is_err());
    lock_state(&state).transactions.clear();

    neokey.scan_interrupts().unwrap();

    let mut expected = expected_init().split_off(1);
    expected.extend(interrupt_scan());
    assert_eq!(lock_state(&state).transactions, expected);
}

mod setup_refresh_tests;
