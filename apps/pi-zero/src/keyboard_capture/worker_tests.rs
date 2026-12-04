#[cfg(not(target_os = "linux"))]
use super::KeyboardCapture;
use super::{
    worker, HostMessage, KeyboardBuses, KeyboardCaptureControl, KeyboardInput, KeyboardKey,
};
use crate::runtime_handoff::Receiver;
use serde_json::Value;
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const AUX1_CLICK: KeyboardKey = KeyboardKey::Aux {
    encoder: 1,
    slot: 1,
};

type FakeEvents = Arc<Mutex<VecDeque<io::Result<Vec<(KeyboardKey, i32)>>>>>;

struct FakeDevice {
    id: usize,
    events: FakeEvents,
    drops: Arc<Mutex<Vec<usize>>>,
}

impl FakeDevice {
    fn new(
        id: usize,
        events: impl IntoIterator<Item = io::Result<Vec<(KeyboardKey, i32)>>>,
        drops: Arc<Mutex<Vec<usize>>>,
    ) -> Self {
        Self {
            id,
            events: Arc::new(Mutex::new(events.into_iter().collect())),
            drops,
        }
    }

    fn with_event_queue(id: usize, drops: Arc<Mutex<Vec<usize>>>) -> (Self, FakeEvents) {
        let events = Arc::new(Mutex::new(VecDeque::new()));
        (
            Self {
                id,
                events: events.clone(),
                drops,
            },
            events,
        )
    }
}

impl worker::KeyboardDevice for FakeDevice {
    fn read_events(&mut self) -> io::Result<Vec<(KeyboardKey, i32)>> {
        self.events.lock().unwrap().pop_front().unwrap_or_else(|| {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "fake device has no events",
            ))
        })
    }
}

impl Drop for FakeDevice {
    fn drop(&mut self) {
        self.drops.lock().unwrap().push(self.id);
    }
}

struct FakeAcquirer {
    outcomes: VecDeque<worker::Acquisition<FakeDevice>>,
    attempts: Arc<AtomicUsize>,
}

impl worker::KeyboardAcquirer for FakeAcquirer {
    type Device = FakeDevice;

    fn discover_first(&mut self, _buses: KeyboardBuses) -> worker::Acquisition<Self::Device> {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        self.outcomes
            .pop_front()
            .unwrap_or(worker::Acquisition::None)
    }
}

struct WorkerHarness {
    control: KeyboardCaptureControl,
    input_rx: Option<Receiver<HostMessage>>,
    drops: Arc<Mutex<Vec<usize>>>,
    attempts: Arc<AtomicUsize>,
    finished: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl WorkerHarness {
    fn enable(&self) {
        self.control
            .observe_snapshot(&serde_json::json!({ "hdmi": { "mode": "live-grid" } }));
    }

    fn disable(&self) {
        self.control
            .observe_snapshot(&serde_json::json!({ "hdmi": { "mode": "terminal" } }));
    }

    fn recv_input(&self) -> Value {
        match self
            .input_rx
            .as_ref()
            .unwrap()
            .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
            .expect("worker input")
        {
            HostMessage::DeviceInput { input, .. } => input,
            message => panic!("unexpected worker message: {message:?}"),
        }
    }

    fn stop(&mut self) {
        self.control.stop();
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }

    fn dropped(&self) -> Vec<usize> {
        self.drops.lock().unwrap().clone()
    }
}

impl Drop for WorkerHarness {
    fn drop(&mut self) {
        self.stop();
    }
}

fn harness(
    outcomes: impl IntoIterator<Item = worker::Acquisition<FakeDevice>>,
    drops: Arc<Mutex<Vec<usize>>>,
) -> WorkerHarness {
    let (input_tx, input_rx) = crate::runtime_handoff::channel();
    let outcomes = outcomes.into_iter().collect::<VecDeque<_>>();
    let control = KeyboardCaptureControl::new(true);
    let worker_control = control.clone();
    let attempts = Arc::new(AtomicUsize::new(0));
    let finished = Arc::new(AtomicBool::new(false));
    let worker_finished = finished.clone();
    let worker_attempts = attempts.clone();
    let worker = thread::spawn(move || {
        worker::run_with_acquirer(
            worker_control,
            input_tx,
            FakeAcquirer {
                outcomes,
                attempts: worker_attempts,
            },
        );
        worker_finished.store(true, Ordering::SeqCst);
    });
    WorkerHarness {
        control,
        input_rx: Some(input_rx),
        drops,
        attempts,
        finished,
        worker: Some(worker),
    }
}

fn ready_device(
    id: usize,
    events: impl IntoIterator<Item = io::Result<Vec<(KeyboardKey, i32)>>>,
    drops: &Arc<Mutex<Vec<usize>>>,
) -> worker::Acquisition<FakeDevice> {
    worker::Acquisition::Ready(FakeDevice::new(id, events, drops.clone()))
}

fn wait_until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "worker did not reach expected state"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn worker_drives_enable_events_disable_and_ordered_releases() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut worker = harness(
        [ready_device(
            1,
            [Ok(vec![
                (KeyboardKey::Backspace, 1),
                (
                    KeyboardKey::Aux {
                        encoder: 1,
                        slot: 0,
                    },
                    1,
                ),
                (AUX1_CLICK, 1),
                (
                    KeyboardKey::Aux {
                        encoder: 1,
                        slot: 2,
                    },
                    1,
                ),
                (KeyboardKey::Space, 1),
            ])],
            &drops,
        )],
        drops.clone(),
    );
    worker.enable();
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonA(true))
    );
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_turn", "delta": -1, "id": "aux1" })
    );
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_press", "id": "aux1" })
    );
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_turn", "delta": 1, "id": "aux1" })
    );
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonS(true))
    );
    worker.disable();
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_release", "id": "aux1" })
    );
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonA(false))
    );
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonS(false))
    );
    wait_until(|| worker.dropped() == vec![1]);
    worker.stop();
    assert!(worker.input_rx.as_ref().unwrap().try_recv().is_err());
}

#[test]
fn worker_disconnect_releases_held_tiles_in_both_halves() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut worker = harness(
        [ready_device(
            9,
            [
                Ok(vec![
                    (KeyboardKey::Grid { column: 0, row: 0 }, 1),
                    (KeyboardKey::LeftAlt, 1),
                    (KeyboardKey::Grid { column: 7, row: 3 }, 1),
                ]),
                Err(io::Error::new(io::ErrorKind::NotFound, "disconnected")),
            ],
            &drops,
        )],
        drops.clone(),
    );
    worker.enable();
    for (x, y, pressed) in [(0, 0, true), (7, 7, true), (0, 0, false), (7, 7, false)] {
        let input_type = if pressed {
            "grid_press"
        } else {
            "grid_release"
        };
        assert_eq!(
            worker.recv_input(),
            serde_json::json!({ "type": input_type, "x": x, "y": y })
        );
    }
    wait_until(|| worker.dropped() == vec![9]);
    worker.stop();
}

#[test]
fn worker_releases_and_drops_after_read_failure() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut worker = harness(
        [ready_device(
            2,
            [
                Ok(vec![(AUX1_CLICK, 1)]),
                Err(io::Error::new(io::ErrorKind::NotFound, "disconnected")),
            ],
            &drops,
        )],
        drops.clone(),
    );
    worker.enable();
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_press", "id": "aux1" })
    );
    wait_until(|| worker.dropped() == vec![2]);
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_release", "id": "aux1" })
    );
    assert!(worker.input_rx.as_ref().unwrap().try_recv().is_err());
    worker.stop();
}

#[test]
fn worker_aux_click_repeat_and_disable_do_not_emit_another_click() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut worker = harness(
        [ready_device(
            8,
            [Ok(vec![(AUX1_CLICK, 1), (AUX1_CLICK, 2), (AUX1_CLICK, 0)])],
            &drops,
        )],
        drops.clone(),
    );
    worker.enable();
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_press", "id": "aux1" })
    );
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_release", "id": "aux1" })
    );
    thread::sleep(Duration::from_millis(10));
    worker.disable();
    wait_until(|| worker.dropped() == vec![8]);
    assert!(worker.input_rx.as_ref().unwrap().try_recv().is_err());
    worker.stop();
}

#[test]
fn worker_shutdown_clears_held_aux_click_and_drops() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut worker = harness(
        [ready_device(3, [Ok(vec![(AUX1_CLICK, 1)])], &drops)],
        drops.clone(),
    );
    worker.enable();
    assert_eq!(
        worker.recv_input(),
        serde_json::json!({ "type": "encoder_press", "id": "aux1" })
    );
    worker.stop();
    let released = worker.input_rx.as_ref().unwrap().try_recv().ok();
    assert!(
        matches!(released, Some(HostMessage::DeviceInput { ref input, .. })
            if input["type"] == "encoder_release" && input["id"] == "aux1"),
        "{released:?}"
    );
    assert!(worker.input_rx.as_ref().unwrap().try_recv().is_err());
    assert_eq!(worker.dropped(), vec![3]);
}

#[test]
fn worker_exits_when_receiver_drops() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let (device, events) = FakeDevice::with_event_queue(4, drops.clone());
    let mut worker = harness([worker::Acquisition::Ready(device)], drops.clone());
    worker.enable();
    wait_until(|| worker.attempts.load(Ordering::SeqCst) == 1);
    worker.input_rx.take();
    events
        .lock()
        .unwrap()
        .push_back(Ok(vec![(KeyboardKey::Backspace, 1)]));
    thread::sleep(Duration::from_millis(10));
    wait_until(|| worker.finished.load(Ordering::SeqCst));
    assert_eq!(worker.dropped(), vec![4]);
    worker.stop();
}

#[test]
fn failed_first_grab_retries_without_selecting_a_second_device() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut worker = harness(
        [
            worker::Acquisition::GrabFailed,
            ready_device(5, [Ok(vec![(KeyboardKey::Space, 1)])], &drops),
        ],
        drops.clone(),
    );
    worker.enable();
    wait_until(|| worker.attempts.load(Ordering::SeqCst) == 1);
    assert!(worker.input_rx.as_ref().unwrap().try_recv().is_err());
    worker.disable();
    thread::sleep(Duration::from_millis(10));
    worker.enable();
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonS(true))
    );
    worker.stop();
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonS(false))
    );
    assert_eq!(worker.attempts.load(Ordering::SeqCst), 2);
    assert_eq!(worker.dropped(), vec![5]);
}

#[test]
fn selected_device_stays_owned_until_disconnect() {
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut worker = harness(
        [
            ready_device(6, [Ok(vec![(KeyboardKey::Backspace, 1)])], &drops),
            ready_device(7, [Ok(vec![(KeyboardKey::Space, 1)])], &drops),
        ],
        drops.clone(),
    );
    worker.enable();
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonA(true))
    );
    thread::sleep(Duration::from_millis(25));
    assert_eq!(worker.attempts.load(Ordering::SeqCst), 1);
    assert!(worker.input_rx.as_ref().unwrap().try_recv().is_err());
    worker.disable();
    assert_eq!(
        worker.recv_input(),
        json_input(KeyboardInput::ButtonA(false))
    );
    wait_until(|| worker.dropped() == vec![6]);
    worker.stop();
}

#[test]
fn keyboard_acceptance_requires_usb_bus_and_every_capability() {
    assert!(worker::accepts_keyboard(true, |_| true));
    assert!(!worker::accepts_keyboard(false, |_| true));
    assert!(!worker::accepts_keyboard(true, |key| key != KeyboardKey::Space));
    for missing in worker::required_keys() {
        assert!(!worker::accepts_keyboard(true, |key| key != missing));
    }
    assert!(worker::accepts_keyboard(true, |key| {
        key != KeyboardKey::KeypadEnter
    }));
    assert_eq!(worker::required_keys().count(), 13 + 9 + 32);
}

#[cfg(not(target_os = "linux"))]
#[test]
fn non_linux_enabled_worker_shutdown_is_bounded() {
    let (input_tx, input_rx) = crate::runtime_handoff::channel();
    let capture = KeyboardCapture::spawn(input_tx, true);
    let control = capture.control();
    control.observe_snapshot(&serde_json::json!({ "hdmi": { "mode": "live-grid" } }));
    thread::sleep(Duration::from_millis(10));
    let started = Instant::now();
    drop(input_rx);
    assert!(capture.shutdown().is_ok());
    assert!(started.elapsed() < Duration::from_secs(5));
}

fn json_input(input: KeyboardInput) -> Value {
    let (input_type, pressed) = match input {
        KeyboardInput::ButtonA(pressed) => ("button_a", pressed),
        KeyboardInput::ButtonS(pressed) => ("button_s", pressed),
        KeyboardInput::ButtonShift(pressed) => ("button_shift", pressed),
        KeyboardInput::ButtonFn(pressed) => ("button_fn", pressed),
        KeyboardInput::EncoderTurn { .. }
        | KeyboardInput::EncoderPress { .. }
        | KeyboardInput::EncoderRelease { .. }
        | KeyboardInput::Grid { .. } => {
            panic!("test only expects button input")
        }
    };
    serde_json::json!({ "type": input_type, "pressed": pressed })
}
