//! What a reconnect tells the runtime: one status per MIDI Host port it reconnected, and one per
//! USB MIDI gadget direction after USB MIDI is switched on.

use super::connections::{MidiConnectEvent, MidiConnections};
use super::test_backend::TestMidiBackend;
use playback_runtime::{MidiPortDirection, RuntimeStoreResult};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn statuses(
    received: &crate::runtime_handoff::Receiver<MidiConnectEvent>,
) -> Vec<(bool, Option<MidiPortDirection>, Option<String>)> {
    received
        .try_iter()
        .filter_map(|event| match event {
            MidiConnectEvent::Result(RuntimeStoreResult::MidiStatus {
                ok, port, message, ..
            }) => Some((ok, port, message)),
            _ => None,
        })
        .collect()
}

fn gadget_backend(names: (Vec<String>, Vec<String>)) -> TestMidiBackend {
    TestMidiBackend {
        output_names: names.0,
        input_names: names.1,
        selection_results: [Ok(()), Ok(())].into_iter().collect(),
        input_list_error: None,
    }
}

/// A USB MIDI gadget that never appears after USB MIDI is switched on reports each direction
/// failed once, when its appear checks run out, and a later toggle whose gadget connects reports
/// each direction connected once.
#[test]
fn a_usb_midi_toggle_reports_each_gadget_direction_once() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(gadget_backend((Vec::new(), Vec::new())));
    host.set_usb_midi_out_enabled(true);
    let start = Instant::now();
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    for second in 1..=checks {
        assert!(statuses(&received).is_empty(), "second {second}");
        host.reconnect_if_ports_changed(start + Duration::from_secs(second));
    }
    let failed = statuses(&received);
    for second in checks + 1..checks + 4 {
        host.reconnect_if_ports_changed(start + Duration::from_secs(second));
    }
    assert!(statuses(&received).is_empty(), "one status per direction");
    assert_eq!(
        failed
            .iter()
            .map(|(ok, port, _)| (*ok, *port))
            .collect::<Vec<_>>(),
        vec![
            (false, Some(MidiPortDirection::Out)),
            (false, Some(MidiPortDirection::In))
        ]
    );
    assert!(failed.iter().all(|(_, _, message)| message
        .as_deref()
        .is_some_and(|text| text.contains("not found"))));

    host.set_usb_midi_out_enabled(false);
    let _ = statuses(&received);
    host.set_test_backend(gadget_backend(
        super::startup_tests::test_gadget_port_names(),
    ));
    host.set_usb_midi_out_enabled(true);
    host.reconnect_if_ports_changed(start + Duration::from_secs(60));
    assert_eq!(
        statuses(&received)
            .into_iter()
            .map(|(ok, port, _)| (ok, port))
            .collect::<Vec<_>>(),
        vec![
            (true, Some(MidiPortDirection::Out)),
            (true, Some(MidiPortDirection::In))
        ]
    );
}

/// A remembered MIDI In that fails to reconnect when its device comes back reports a failed
/// status for MIDI In alone.
#[test]
fn a_failed_input_reconnect_reports_for_midi_in() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(TestMidiBackend {
        output_names: Vec::new(),
        input_names: Vec::new(),
        selection_results: Default::default(),
        input_list_error: None,
    });
    assert_eq!(host.select_input(Some("name:Keyboard".into())), Ok(()));
    let _ = received.try_iter().count();

    host.set_test_backend(TestMidiBackend {
        output_names: Vec::new(),
        input_names: vec!["Keyboard".into()],
        selection_results: [Err("port busy".to_string())].into_iter().collect(),
        input_list_error: None,
    });
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    let statuses = received
        .try_iter()
        .filter_map(|event| match event {
            MidiConnectEvent::Result(RuntimeStoreResult::MidiStatus {
                ok,
                port,
                answers_pick,
                ..
            }) => Some((ok, port, answers_pick)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(statuses, vec![(false, Some(MidiPortDirection::In), false)]);
}

fn run_checks(host: &mut MidiConnections, start: Instant, seconds: std::ops::RangeInclusive<u64>) {
    for second in seconds {
        host.reconnect_if_ports_changed(start + Duration::from_secs(second));
    }
}

fn kinds(
    statuses: Vec<(bool, Option<MidiPortDirection>, Option<String>)>,
) -> Vec<(bool, Option<MidiPortDirection>)> {
    statuses
        .into_iter()
        .map(|(ok, port, _)| (ok, port))
        .collect()
}

/// A toggle switched off and on again mid-checks starts its reports over: one failure per
/// direction when the new checks run out, none left over from the first toggle.
#[test]
fn a_toggle_switched_off_and_on_mid_checks_reports_each_direction_once() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(gadget_backend((Vec::new(), Vec::new())));
    host.set_usb_midi_out_enabled(true);
    let start = Instant::now();
    run_checks(&mut host, start, 1..=3);
    host.set_usb_midi_out_enabled(false);
    host.set_usb_midi_out_enabled(true);
    let _ = statuses(&received);
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    run_checks(&mut host, start, 4..=checks + 6);
    assert_eq!(
        kinds(statuses(&received)),
        vec![
            (false, Some(MidiPortDirection::Out)),
            (false, Some(MidiPortDirection::In))
        ]
    );
}

/// A gadget whose output appears while its input never does reports the output connected and
/// the input failed when the checks run out, once each.
#[test]
fn one_gadget_direction_connects_while_the_other_runs_out() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    let (outputs, _) = super::startup_tests::test_gadget_port_names();
    host.set_test_backend(gadget_backend((outputs, Vec::new())));
    host.set_usb_midi_out_enabled(true);
    assert_eq!(
        kinds(statuses(&received)),
        vec![(true, Some(MidiPortDirection::Out))]
    );
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    run_checks(&mut host, Instant::now(), 1..=checks + 3);
    assert_eq!(
        kinds(statuses(&received)),
        vec![(false, Some(MidiPortDirection::In))]
    );
}

/// A pick's answer is its direction's report: the gadget connecting after it reports nothing
/// more for that direction.
#[test]
fn a_pick_after_a_toggle_answers_for_its_direction_alone() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(gadget_backend((Vec::new(), Vec::new())));
    host.set_usb_midi_out_enabled(true);
    let answer = host
        .handle_selection(&playback_runtime::RuntimePlatformEffect::MidiSelectOutput { id: None });
    assert!(matches!(
        answer,
        Some(RuntimeStoreResult::MidiStatus { ok: false, .. })
    ));
    let _ = statuses(&received);
    host.set_test_backend(gadget_backend(
        super::startup_tests::test_gadget_port_names(),
    ));
    run_checks(&mut host, Instant::now(), 1..=3);
    assert_eq!(
        kinds(statuses(&received)),
        vec![(true, Some(MidiPortDirection::In))]
    );
}

/// The gadget's one report per direction after USB MIDI switches on, and a pick's answer, tell
/// the runtime they answer a pick.
#[test]
fn gadget_reports_and_pick_answers_say_they_answer_a_pick() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(gadget_backend((Vec::new(), Vec::new())));
    host.set_usb_midi_out_enabled(true);
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    run_checks(&mut host, Instant::now(), 1..=checks + 1);
    let answers = |event| match event {
        MidiConnectEvent::Result(RuntimeStoreResult::MidiStatus { answers_pick, .. }) => {
            Some(answers_pick)
        }
        _ => None,
    };
    assert_eq!(
        received.try_iter().filter_map(answers).collect::<Vec<_>>(),
        vec![true, true]
    );
    let answer = host
        .handle_selection(&playback_runtime::RuntimePlatformEffect::MidiSelectOutput { id: None });
    assert!(matches!(
        answer,
        Some(RuntimeStoreResult::MidiStatus {
            answers_pick: true,
            ..
        })
    ));
}

/// A MIDI Out pick while the gadget's appear checks run answers for MIDI Out; when the checks
/// run out only MIDI In reports.
#[test]
fn a_pick_during_the_appear_checks_answers_for_its_direction_alone() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(gadget_backend((Vec::new(), Vec::new())));
    host.set_usb_midi_out_enabled(true);
    run_checks(&mut host, Instant::now(), 1..=2);
    let answer = host
        .handle_selection(&playback_runtime::RuntimePlatformEffect::MidiSelectOutput { id: None });
    assert!(matches!(
        answer,
        Some(RuntimeStoreResult::MidiStatus {
            ok: false,
            answers_pick: true,
            ..
        })
    ));
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    run_checks(&mut host, Instant::now(), 3..=checks + 4);
    assert_eq!(
        kinds(statuses(&received)),
        vec![(false, Some(MidiPortDirection::In))]
    );
}

fn answered_gadget_host() -> (
    MidiConnections,
    crate::runtime_handoff::Receiver<MidiConnectEvent>,
    Instant,
) {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(gadget_backend(
        super::startup_tests::test_gadget_port_names(),
    ));
    host.set_usb_midi_out_enabled(true);
    let start = Instant::now();
    run_checks(&mut host, start, 1..=2);
    assert_eq!(statuses(&received).len(), 2, "the switch's answers");
    (host, received, start)
}

fn lose_gadget(host: &mut MidiConnections, start: Instant) {
    host.set_test_backend(gadget_backend((Vec::new(), Vec::new())));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    run_checks(host, start, 3..=5);
}

fn reports(
    received: &crate::runtime_handoff::Receiver<MidiConnectEvent>,
) -> Vec<(bool, Option<MidiPortDirection>, bool)> {
    received
        .try_iter()
        .filter_map(|event| match event {
            MidiConnectEvent::Result(RuntimeStoreResult::MidiStatus {
                ok,
                port,
                answers_pick,
                ..
            }) => Some((ok, port, answers_pick)),
            _ => None,
        })
        .collect()
}

/// A connected gadget that goes away after it reported reports each direction lost once, as no
/// pick's answer, when its appear checks run out.
#[test]
fn a_gadget_lost_after_it_reported_reports_each_direction_lost_once() {
    let (mut host, received, start) = answered_gadget_host();
    lose_gadget(&mut host, start);
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    run_checks(&mut host, start, 6..=checks * 2 + 6);
    assert_eq!(
        reports(&received),
        vec![
            (false, Some(MidiPortDirection::Out), false),
            (false, Some(MidiPortDirection::In), false)
        ]
    );
}

/// A lost gadget that comes back before its appear checks run out reports nothing.
#[test]
fn a_gadget_back_before_its_checks_run_out_reports_nothing() {
    let (mut host, received, start) = answered_gadget_host();
    lose_gadget(&mut host, start);
    host.set_test_backend(gadget_backend(
        super::startup_tests::test_gadget_port_names(),
    ));
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    run_checks(&mut host, start, 6..=checks * 2 + 6);
    assert!(host.midi_output_connected && host.midi_input_connected());
    assert!(reports(&received).is_empty());
}

/// A MIDI Out pick while the gadget is lost cancels MIDI Out's lost report: only the pick's
/// answer and MIDI In's lost report come out.
#[test]
fn a_pick_of_a_lost_direction_cancels_its_lost_report() {
    let (mut host, received, start) = answered_gadget_host();
    lose_gadget(&mut host, start);
    let answer = host
        .handle_selection(&playback_runtime::RuntimePlatformEffect::MidiSelectOutput { id: None });
    assert!(matches!(
        answer,
        Some(RuntimeStoreResult::MidiStatus {
            ok: false,
            answers_pick: true,
            port: Some(MidiPortDirection::Out),
            ..
        })
    ));
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    run_checks(&mut host, start, 6..=checks * 2 + 6);
    assert_eq!(
        reports(&received),
        vec![(false, Some(MidiPortDirection::In), false)]
    );
}
