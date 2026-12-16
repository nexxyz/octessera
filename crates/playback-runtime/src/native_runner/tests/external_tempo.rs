//! Under an external clock what follows the tempo follows the measured one, measured from the
//! first beat after the clock starts again, without a new runtime config for every bar.

use super::*;
use std::time::{Duration, Instant};

fn external_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.sync_source = SyncSource::External;
    runner
}

/// `pulses` clocks at `bpm` from `at`, which ends after the last.
fn clocks(runner: &mut NativeRunner, at: &mut Instant, bpm: f64, pulses: u32) {
    let pulse = Duration::from_secs_f64(60.0 / bpm / 24.0);
    for _ in 0..pulses {
        *at += pulse;
        runner.observe_external_clock_tempo_at(*at);
    }
}

/// A note-mode bus Delay takes the measured tempo, as the Gate and the Arp do.
#[test]
fn a_note_mode_bus_delay_follows_the_measured_clock() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 100.0, 96);

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 300);
    assert!(runner
        .outbox
        .drain_audio_commands()
        .iter()
        .any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam {
                param: realtime_engine::synth::FxParamId::TimeMs,
                value,
                ..
            } if *value == 300.0
        )));
}

/// A bus Delay takes the measured tempo with its fraction, and a tempo that then wobbles across
/// a whole BPM leaves its time alone.
#[test]
fn a_tempo_wobbling_across_a_whole_bpm_leaves_a_bus_delay_alone() {
    let mut runner = external_runner();
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 120.4, 96);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 249);
    clocks(&mut runner, &mut at, 120.6, 96);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 249);
    clocks(&mut runner, &mut at, 130.0, 200);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 231);
}

/// A slow master on a half BPM times the bus Delay to that half BPM and, wobbling around it,
/// leaves it alone.
#[test]
fn a_slow_master_on_a_half_bpm_leaves_a_bus_delay_alone() {
    let mut runner = external_runner();
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 44.51, 24);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 674);
    runner.outbox.drain_audio_commands();
    for bpm in [44.49, 44.51, 44.49, 44.51] {
        clocks(&mut runner, &mut at, bpm, 96);
        assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 674, "{bpm}");
    }
    assert!(runner.outbox.drain_audio_commands().is_empty());
}

/// A loaded patch's note-mode bus Delay takes the measured tempo at once, not the set one.
#[test]
fn loading_a_patch_retimes_a_note_mode_bus_delay_to_the_measured_clock() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 100.0, 96);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 300);

    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"]["timeMs"] = json!(250);
    runner.apply_config_payload(payload).unwrap();
    clocks(&mut runner, &mut at, 100.0, 25);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 300);
}

/// A bus Delay edited while the clock is stopped takes the last measured tempo, and the new one
/// once the first beat after the restart is timed.
#[test]
fn a_bus_delay_edited_during_a_clock_gap_takes_the_last_measured_tempo() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 100.0, 96);
    at += Duration::from_secs(5);
    runner.observe_external_clock_tempo_at(at);

    let key = "mixer.buses.0.slot1.delay.timeNote";
    runner.menu.set_enum_value_for_key(key, "1/4");
    runner.apply_or_schedule_menu_key(key).unwrap();
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 600);
    clocks(&mut runner, &mut at, 90.0, 24);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 667);
}

/// A master moving one whole BPM retimes the bus Delay once two bars confirm it, though that is
/// less than 1% of it.
#[test]
fn a_one_bpm_master_change_retimes_a_bus_delay() {
    let mut runner = external_runner();
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 120.0, 120);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    clocks(&mut runner, &mut at, 121.0, 96);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    clocks(&mut runner, &mut at, 121.0, 96);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 248);
}

/// Clock jitter of about 0.2%, a bar 3 ms late and one outlier bar leave a bus Delay's time alone,
/// at 120 and at 240 BPM, where a bar is only a second long.
#[test]
fn clock_jitter_and_one_outlier_bar_leave_a_bus_delay_alone() {
    for (master, outlier, time_ms) in [(120.0, 120.8, 250), (240.0, 240.8, 125)] {
        let mut runner = external_runner();
        runner.fx_buses[0].slots[0].fx_type = "delay".into();
        runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
        let mut at = Instant::now();
        runner.observe_external_clock_tempo_at(at);
        clocks(&mut runner, &mut at, master, 24);
        assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], time_ms);
        runner.outbox.drain_audio_commands();
        let late_bar = 240.0 / (240.0 / master + 0.003);
        let jitter = [1.002, 0.998, 1.002, 0.998].map(|share| master * share);
        for bar in jitter
            .into_iter()
            .chain([late_bar, outlier, master, master])
        {
            clocks(&mut runner, &mut at, bar, 96);
            assert_eq!(
                runner.fx_buses[0].slots[0].params["timeMs"], time_ms,
                "{master}: {bar}"
            );
        }
        assert!(runner.outbox.drain_audio_commands().is_empty(), "{master}");
    }
}

/// One late clock at a bar line reads one bar slow and the next as fast by the same amount; that
/// leaves a bus Delay's time alone, at 120 and at 240 BPM.
#[test]
fn one_late_clock_at_a_bar_line_leaves_a_bus_delay_alone() {
    for (master, late, time_ms) in [(120.0, 0.014, 250), (240.0, 0.0035, 125)] {
        let mut runner = external_runner();
        runner.fx_buses[0].slots[0].fx_type = "delay".into();
        runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
        let mut at = Instant::now();
        runner.observe_external_clock_tempo_at(at);
        clocks(&mut runner, &mut at, master, 24 + 96);
        runner.outbox.drain_audio_commands();
        let pulse = Duration::from_secs_f64(60.0 / master / 24.0);
        let late = Duration::from_secs_f64(late);
        clocks(&mut runner, &mut at, master, 95);
        at += pulse + late;
        runner.observe_external_clock_tempo_at(at);
        at += pulse - late;
        runner.observe_external_clock_tempo_at(at);
        clocks(&mut runner, &mut at, master, 95 + 96 * 3);
        assert_eq!(
            runner.fx_buses[0].slots[0].params["timeMs"], time_ms,
            "{master}"
        );
        assert!(runner.outbox.drain_audio_commands().is_empty(), "{master}");
    }
}

/// A config apply keeps the measured master tempo instead of measuring it anew from the set BPM.
#[test]
fn a_config_apply_keeps_the_measured_clock_tempo() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 100.0, 96);
    runner
        .apply_config_payload(runner.config_payload())
        .unwrap();
    assert_eq!(runner.clock_bpm().round(), 100.0);
}

/// After a clock restart the last measured tempo holds until the first beat is timed; the set
/// BPM is used only before the clock was ever measured.
#[test]
fn the_last_measured_tempo_holds_across_a_clock_restart() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    assert_eq!(runner.clock_bpm(), 120.0);
    clocks(&mut runner, &mut at, 100.0, 96);
    at += Duration::from_secs(5);
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 90.0, 23);
    assert_eq!(runner.clock_bpm().round(), 100.0);
    clocks(&mut runner, &mut at, 90.0, 1);
    assert_eq!(runner.clock_bpm().round(), 90.0);
}

/// Leaving external sync, by the menu or a config apply, forgets the measured tempo: back on
/// External the set BPM holds until the first beat is timed.
#[test]
fn returning_to_external_sync_starts_from_the_set_bpm() {
    for by_menu in [true, false] {
        let mut runner = external_runner();
        runner.transport.bpm = 100.0;
        let mut at = Instant::now();
        runner.observe_external_clock_tempo_at(at);
        clocks(&mut runner, &mut at, 140.0, 96);
        assert_eq!(runner.clock_bpm().round(), 140.0);
        for mode in ["internal", "external"] {
            if by_menu {
                runner.menu.set_enum_value_for_key("midiSyncMode", mode);
                runner.apply_or_schedule_menu_key("midiSyncMode").unwrap();
            } else {
                let mut payload = runner.config_payload();
                payload["runtimeConfig"]["midi"]["syncMode"] = json!(mode);
                runner.apply_config_payload(payload).unwrap();
            }
        }
        assert_eq!(runner.transport.sync_source, SyncSource::External);
        assert_eq!(runner.clock_bpm(), 100.0, "by menu {by_menu}");
    }
}

/// Switching to external sync retimes a note-mode bus Delay to the clock already measured.
#[test]
fn switching_to_external_sync_retimes_a_note_mode_bus_delay() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 100.0, 96);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);

    runner
        .menu
        .set_enum_value_for_key("midiSyncMode", "external");
    runner.apply_or_schedule_menu_key("midiSyncMode").unwrap();
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 300);
}

/// After a gap the clock's first beat sets the tempo, rather than the last bar before the gap
/// holding until a whole new bar is in.
#[test]
fn the_first_beat_after_a_clock_gap_sets_the_tempo() {
    let mut runner = external_runner();
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 120.0, 96);
    at += Duration::from_secs(5);
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 90.0, 24);
    assert_eq!(runner.clock_bpm().round(), 90.0);
}

/// A measured tempo that wanders in its low bits sends no new runtime config: the runtime's own
/// clock does not run under an external one.
#[test]
fn a_wandering_measured_tempo_sends_no_new_runtime_config() {
    let mut runner = external_runner();
    let mut messages = Vec::new();
    runner.append_runtime_config_if_changed(&mut messages);
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    for bpm in [120.01, 119.98, 120.02] {
        clocks(&mut runner, &mut at, bpm, 96);
        messages.clear();
        runner.append_runtime_config_if_changed(&mut messages);
        assert!(messages.is_empty(), "{bpm}: {messages:?}");
    }
}

/// Each Arp note-on of `reads` (pulses, the first one's arrival, apart): when it sounds, its
/// note and its length; and the tempo they measured.
fn arp_notes(reads: &[(u32, Instant, Duration)]) -> (Vec<(Instant, u8, Option<u32>)>, f64) {
    let mut runner = super::substep_key_release::externally_clocked_keys();
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.speed =
        crate::native_runner::ArpSpeed::from_wire_name("1/16").unwrap();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 1, "y": 1 }));
    let mut notes = Vec::new();
    for &(pulses, at, apart) in reads {
        let arrival = Some(crate::protocol::ClockArrival { at, apart });
        let messages = runner
            .send(HostMessage::MidiRealtimeClock { pulses, arrival })
            .unwrap();
        let mut offset = 0;
        for message in messages {
            match message {
                RunnerMessage::SequencedOffset { nanos } => offset = nanos,
                RunnerMessage::MusicalEvents { events } => {
                    notes.extend(events.iter().filter_map(|event| match *event {
                        MusicalEvent::NoteOn {
                            note, duration_ms, ..
                        } => Some((at + Duration::from_nanos(offset), note, duration_ms)),
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
    }
    (notes, runner.clock_bpm())
}

/// A read of several clocks that arrived a pulse apart measures the clock's first beat, and so
/// gives the Arp the same Gate at the same times, as those clocks arriving one at a time.
#[test]
fn clocks_read_together_are_each_timed_by_their_own_arrival() {
    let pulse = Duration::from_secs_f64(60.0 / 120.0 / 24.0);
    let start = Instant::now();
    let one_by_one = (1..=36)
        .map(|clock| (1, start + pulse * clock, Duration::ZERO))
        .collect::<Vec<_>>();
    let batched = [(25, start + pulse, pulse), (11, start + pulse * 26, pulse)];
    let (alone, alone_bpm) = arp_notes(&one_by_one);
    let (together, together_bpm) = arp_notes(&batched);
    assert_eq!(alone_bpm.round(), 120.0);
    assert_eq!(together_bpm, alone_bpm);
    assert_eq!(together, alone);
    let lengths = alone.iter().map(|note| note.2).collect::<Vec<_>>();
    assert!(lengths.first() != lengths.last(), "{lengths:?}");
}

/// A note-mode bus Delay and the engine tempo clock a held Trance Gate follows retime by one
/// rule: on the same bar, once a confirmed master move of 0.5% has taken the tempo more than
/// 0.25% off the one they were timed to, and not for a move under it.
#[test]
fn a_bus_delay_and_the_engine_tempo_clock_retime_on_the_same_bar() {
    let gate =
        json!({ "fxType": "trance_gate", "targetKey": "master", "params": { "rateNote": 3 } });
    let mut runner = super::play_fx_takeover::mapped_runner(vec![(0, gate)]);
    runner.transport.sync_source = SyncSource::External;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/4", "timeMs": 500, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 120.0, 24 + 96);
    let _ = super::play_fx_takeover::press(&mut runner, 0);
    let retimes = |runner: &mut NativeRunner| {
        let messages = runner.messages_with_snapshot().unwrap();
        let delay = messages.iter().any(|message| {
            matches!(message, RunnerMessage::AudioCommands { commands } if commands.iter().any(
                |command| matches!(
                    command,
                    RuntimeAudioCommand::SetFxBusParam {
                        param: realtime_engine::synth::FxParamId::TimeMs,
                        ..
                    }
                )
            ))
        });
        let clock = messages
            .iter()
            .any(|message| matches!(message, RunnerMessage::TempoAnchor { .. }));
        (delay, clock)
    };
    let _ = retimes(&mut runner);
    for _ in 0..3 {
        clocks(&mut runner, &mut at, 120.24, 96);
        assert_eq!(retimes(&mut runner), (false, false), "0.2% stays");
    }
    clocks(&mut runner, &mut at, 120.6, 96);
    assert_eq!(
        retimes(&mut runner),
        (false, false),
        "one reading is not a move"
    );
    clocks(&mut runner, &mut at, 120.6, 96);
    assert_eq!(retimes(&mut runner), (true, true));
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 498);
}

/// Switching back to internal sync retimes a note-mode bus Delay from the measured tempo to the
/// set one; a switch whose tempo is within 0.25% of the timed one sends nothing.
#[test]
fn a_sync_switch_retimes_a_bus_delay_only_when_the_tempo_moves() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 100.0, 24);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 300);
    let time_sends = |runner: &mut NativeRunner| {
        runner
            .outbox
            .drain_audio_commands()
            .iter()
            .filter(|command| {
                matches!(
                    command,
                    RuntimeAudioCommand::SetFxBusParam {
                        param: realtime_engine::synth::FxParamId::TimeMs,
                        ..
                    }
                )
            })
            .count()
    };
    time_sends(&mut runner);

    runner
        .menu
        .set_enum_value_for_key("midiSyncMode", "internal");
    runner.apply_or_schedule_menu_key("midiSyncMode").unwrap();
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    assert_eq!(time_sends(&mut runner), 1);

    runner
        .menu
        .set_enum_value_for_key("midiSyncMode", "external");
    runner.apply_or_schedule_menu_key("midiSyncMode").unwrap();
    assert_eq!(
        runner.clock_bpm(),
        120.0,
        "the measured tempo was forgotten"
    );
    assert_eq!(time_sends(&mut runner), 0, "the tempo did not move");
}

/// A patch loaded under an external clock measured at a fractional tempo times its note-mode bus
/// Delay to that tempo, not the patch's whole BPM.
#[test]
fn a_patch_load_times_a_bus_delay_to_a_fractional_measured_tempo() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(at);
    clocks(&mut runner, &mut at, 99.5, 24);
    let mut patch = runner.patch_payload().unwrap();
    patch["runtimeConfig"]["mixer"]["buses"][0]["slot1"] = json!({
        "type": "delay",
        "delay": { "timeMode": "note", "timeNote": "1/4", "timeMs": 500, "feedback": 0.35, "mixPct": 35 }
    });

    runner.apply_patch_payload_preserving_device(patch).unwrap();

    assert_eq!(runner.fx_buses[0].slots[0].fx_type, "delay");
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 603);
}
