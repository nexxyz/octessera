//! With the Arp on a Retrig strikes nothing of its own: each of an event's hits but the last keeps
//! its key in the pool for the Gate of the gap to the next hit, and the last one until the key's
//! Off, so a key held down never drops out of its pool.

use super::*;

/// Retrig 1 on a 12-pulse step hits at 12 and 18: at a Gate of 80% the first hit's window covers
/// the turn at 15, at 30% it does not; from the last hit on the key stays until its Off.
#[test]
fn retrig_windows_gate_the_key_inside_its_hits_and_the_last_hit_holds_it() {
    for (retrig, gate, expected) in [
        (0, 80, vec![12.0, 15.0, 18.0, 21.0, 24.0, 27.0, 30.0, 33.0]),
        (1, 80, vec![12.0, 15.0, 18.0, 21.0, 24.0, 27.0, 30.0, 33.0]),
        (1, 30, vec![12.0, 18.0, 21.0, 24.0, 27.0, 30.0, 33.0]),
    ] {
        let mut runner = arp_keys(ArpMode::Up, "1/32");
        runner.layers[0].link.activate.timing.retrigger_count = retrig;
        runner.layers[0].link.arp.gate_pct = gate;
        press(&mut runner, 2);
        assert_eq!(
            times(&turns(&mut runner, 35)),
            expected,
            "Retrig {retrig} at a {gate}% Gate"
        );
        assert_eq!(arp_pool_keys(&runner, 0).len(), 1, "still down");
    }
}

/// Three keys with Retrig 1 at a Gate of 100%: each first hit's window ends just as its last hit
/// brings the key back at 18, so the pool, emptied and filled at one instant, keeps its place and
/// the pattern goes on to the third key instead of starting again.
#[test]
fn windows_closing_as_their_keys_last_hits_land_keep_the_patterns_place() {
    let [a, b, c, _] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/32");
    runner.layers[0].link.activate.timing.retrigger_count = 1;
    runner.layers[0].link.arp.gate_pct = 100;
    for index in [1, 2, 3] {
        press(&mut runner, index);
    }
    assert_eq!(notes(&turns(&mut runner, 30)), [a, b, c, a, b, c, a]);
}

/// A finger held with an On Retrig splits the rest of the step from the press: its first hit's
/// window ends before the turn at 3, its last hit at 6 keeps it in the pool until the finger lets
/// go.
#[test]
fn a_held_finger_with_retrig_stays_in_the_pool_until_it_lets_go() {
    let mut runner = arp_keys(ArpMode::Up, "1/32");
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    runner.layers[0].link.activate.timing.retrigger_count = 1;
    runner.layers[0].link.arp.gate_pct = 30;
    press(&mut runner, 2);
    let held = turns(&mut runner, 30);
    release(&mut runner, 2);
    assert_eq!(
        times(&held),
        [6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 24.0, 27.0, 30.0]
    );
    assert!(arp_pool_keys(&runner, 0).is_empty());
}

/// Retrig 8 on a 3-pulse step at a Gate of 100%: on an external clock each pulse brings three
/// hits at once, the windows of the hits before them closed already, and the pattern still goes
/// on from its place as on the internal clock, one hit at a time.
#[test]
fn several_hits_of_one_pulse_keep_the_patterns_place() {
    let [a, b, c, _] = row_notes();
    for external in [false, true] {
        let mut runner = arp_keys(ArpMode::Up, "1/64");
        runner.set_layer_step_rate_pulses(0, 3);
        runner.layers[0].link.activate.timing.retrigger_count = 8;
        runner.layers[0].link.arp.gate_pct = 100;
        if external {
            runner.test_set_midi_enabled(true);
            runner.midi.clock_in_enabled = true;
            runner.transport.sync_source = SyncSource::External;
        }
        for index in [1, 2, 3] {
            press(&mut runner, index);
        }
        let played = (0..12)
            .flat_map(|_| {
                let messages = if external {
                    runner
                        .send(HostMessage::MidiRealtimeClock {
                            pulses: 1,
                            arrival: None,
                        })
                        .unwrap()
                } else {
                    internal_pulses(&mut runner, 1)
                };
                musical_note_ons(&messages)
            })
            .map(|(_, note)| note)
            .collect::<Vec<_>>();
        assert_eq!(played, [a, b, c, a, b, c, a], "external {external}");
    }
}

/// A Retrig window closing takes its key out the way a release does: the pattern goes on from the
/// note due next, so no key held is skipped.
#[test]
fn a_closing_window_keeps_the_patterns_place() {
    let [a, _, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/32");
    press(&mut runner, 3);
    press(&mut runner, 4);
    assert_eq!(notes(&turns(&mut runner, 12)), [c]);
    runner.layers[0].link.activate.timing.retrigger_count = 1;
    press(&mut runner, 1);
    // a joins at 24 with its first hit, leaves as its window closes at 28.8 and comes back for
    // good with its last hit at 30; every turn keeps the order c, d, a, c, d...
    assert_eq!(
        notes(&turns(&mut runner, 48)),
        [d, c, d, a, c, d, a, c, d, a, c, d, a, c, d, a]
    );
}

/// A Step Rate change that brings the layer's next step before a held key's remaining Retrig
/// hits drops them there, the last one included: the key, still down, stays in its pool until its
/// Off instead of leaving with them.
#[test]
fn flushed_retrig_copies_leave_a_held_key_in_the_pool() {
    let mut runner = arp_keys(ArpMode::Up, "1/32");
    runner.layers[0].link.activate.timing.retrigger_count = 3;
    press(&mut runner, 2);
    let mut played = turns(&mut runner, 14);
    runner.set_layer_step_rate_pulses(0, 6);
    played.extend(turns(&mut runner, 30));
    let expected = (0..11)
        .map(|turn| 12.0 + 3.0 * f64::from(turn))
        .collect::<Vec<_>>();
    assert_eq!(times(&played), expected);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 1);
}

/// The same at a Gate of 30%, where the window of the hit at 15 closes at 15.9, before the moved
/// step at 18 drops the hits still to come: the key, still down, comes back into its pool there
/// and plays on until its Off.
#[test]
fn flushed_retrig_copies_bring_back_a_held_key_whose_window_closed() {
    let mut runner = arp_keys(ArpMode::Up, "1/32");
    runner.layers[0].link.activate.timing.retrigger_count = 3;
    runner.layers[0].link.arp.gate_pct = 30;
    press(&mut runner, 2);
    let mut played = turns(&mut runner, 14);
    runner.set_layer_step_rate_pulses(0, 6);
    played.extend(turns(&mut runner, 30));
    assert_eq!(arp_pool_keys(&runner, 0).len(), 1, "{played:?}");
    assert_eq!(times(&played).last(), Some(&42.0), "{played:?}");
}

/// A key the moved step at 18 brings back into its empty pool starts it as a key joining it
/// does: Synced on the next turn of the 1/16T grid at 20 rather than at once for the turn the
/// empty pool skipped at 16, Free on a grid from 18 rather than on the one its hit at 15 started.
#[test]
fn a_key_brought_back_into_an_empty_pool_starts_it_again() {
    for (timing, expected) in [
        (ArpTiming::Synced, vec![12.0, 20.0, 24.0, 28.0]),
        (ArpTiming::Free, vec![12.0, 15.0, 18.0, 22.0, 26.0]),
    ] {
        let mut runner = arp_keys(ArpMode::Up, "1/16T");
        runner.layers[0].link.arp.timing = timing;
        runner.layers[0].link.activate.timing.retrigger_count = 3;
        runner.layers[0].link.arp.gate_pct = 30;
        press(&mut runner, 2);
        let mut played = turns(&mut runner, 14);
        runner.set_layer_step_rate_pulses(0, 6);
        played.extend(turns(&mut runner, 15));
        assert_eq!(times(&played), expected, "{timing:?}");
    }
}

/// A finger pressed at 1 with Retrig 8 on a 3-pulse step at a Gate of 100%: the hits up to 1.889
/// the sent pulse already reached sound with the press, and the key stays in its Free pool until
/// the next hit lands at 2.111, so its turns keep the grid from the press instead of starting it
/// again at that hit.
#[test]
fn hits_merged_into_a_press_keep_a_one_key_pool_going() {
    let mut runner = arp_keys(ArpMode::Up, "1/64");
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    runner.set_layer_step_rate_pulses(0, 3);
    runner.layers[0].link.activate.timing.retrigger_count = 8;
    runner.layers[0].link.arp.gate_pct = 100;
    runner.layers[0].link.arp.timing = ArpTiming::Free;
    turns(&mut runner, 1);
    press(&mut runner, 2);
    assert_eq!(
        times(&turns(&mut runner, 12)),
        [2.5, 4.0, 5.5, 7.0, 8.5, 10.0, 11.5, 13.0]
    );
}

/// A step at 18 that the swung clock reaches at 20 brings a key back into its empty Synced 1/64
/// pool as a key joining at the step does: its first turn falls on the grid at 18, the step, not
/// at 21, the first grid turn after the pulse.
#[test]
fn a_key_brought_back_by_a_swung_step_is_clocked_from_the_step() {
    let positions = link_step_span::POSITIONS_PER_PULSE;
    let mut runner = arp_keys(ArpMode::Up, "1/64");
    runner.layers[0].link.arp.timing = ArpTiming::Synced;
    runner.transport.swung_ppqn_pulse = 20;
    runner.transport.layer_pulse_accumulators[0] = 2;
    let mut press = arp_key(0, 60);
    press.arp_gap = Some(crate::native_runner::link_arp_pool::ArpGap {
        gap: 6 * positions,
        first: 12 * positions,
        end: 24 * positions,
        at: None,
    });
    let events = RoutedMusicalEvents {
        keys: vec![crate::native_runner::held_keys::KeyEvent::Press(press)],
        ..RoutedMusicalEvents::default()
    };
    runner.queue_link_events(0, std::iter::once(24 * positions), &events, None);
    runner.flush_link_events(0);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, 60)]);
    let next = runner.link_arp.pools[0][0].next;
    let step = crate::native_runner::link_arp_clock::ArpTime::At(18 * positions);
    assert_eq!(next, Some(step));
}
