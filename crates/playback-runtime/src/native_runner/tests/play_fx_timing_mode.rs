//! Every Play FX Rate, Time or Length Mode works like a bus Delay's Time Mode: only the rows the
//! Mode picks show and sound, and a note follows the tempo.

use super::play_fx_takeover::{last_update_params, mapped_runner, press};
use super::tempo_modulation::{set_menu_enum, set_menu_number};
use super::*;
use crate::protocol::TempoAnchor;

fn shown(runner: &NativeRunner, key: &str) -> bool {
    runner.menu.item_for_key(key).is_some()
}

#[test]
fn a_rate_mode_shows_one_rate_row_and_sounds_only_that_one() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_menu_enum(&mut runner, "play.fx.type", "stutter");
    assert!(shown(&runner, "play.fx.stutter.rateHz"));
    assert!(!shown(&runner, "play.fx.stutter.rateNote"));
    let params = runner.play_fx_selected.audio_params();
    assert_eq!(params.get("rateHz"), Some(&json!(8)));
    for key in ["rateMode", "rateNote", "ratePulses"] {
        assert!(!params.contains_key(key), "{key} in {params:?}");
    }

    set_menu_number(&mut runner, "play.fx.stutter.rateMode", 1);

    assert!(!shown(&runner, "play.fx.stutter.rateHz"));
    assert!(shown(&runner, "play.fx.stutter.rateNote"));
    let params = runner.play_fx_selected.audio_params();
    assert_eq!(params.get("ratePulses"), Some(&json!(6)));
    assert!(!params.contains_key("rateHz"));
    assert_eq!(
        runner.play_fx_selected.params["rateHz"], 8,
        "the hidden rate keeps its value"
    );
}

/// A held effect sounds its note as clock pulses and the engine times them at its tempo clock,
/// so a tempo change sends that clock a new tempo and no held effect an update.
#[test]
fn a_tempo_change_retimes_held_effects_through_the_engine_tempo_clock() {
    let stutter = json!({
        "fxType": "stutter",
        "targetKey": "master",
        "params": { "rateMode": 1, "rateNote": 5 }
    });
    let dub = json!({
        "fxType": "dub_throw",
        "targetKey": "master",
        "params": { "delayMode": 0, "delayMs": 300 }
    });
    let mut runner = mapped_runner(vec![(0, stutter), (1, dub)]);
    let _ = press(&mut runner, 0);
    let _ = press(&mut runner, 1);
    let _ = runner.outbox.drain_audio_commands();
    runner.pending.tempo_anchor = None;

    assert!(runner.set_transport_bpm(90.0));

    assert!(runner
        .outbox
        .drain_audio_commands()
        .iter()
        .all(|command| !matches!(command, RuntimeAudioCommand::MomentaryFxUpdate { .. })));
    assert_eq!(
        runner.pending.tempo_anchor,
        Some(TempoAnchor::Tempo { bpm: 90.0 })
    );
}

#[test]
fn switching_the_mode_of_a_held_effect_sends_it_the_rate_it_now_shows() {
    let gate = json!({
        "fxType": "trance_gate",
        "targetKey": "master",
        "params": { "rateMode": 1, "rateHz": 8, "rateNote": 3, "depthPct": 100, "smoothPct": 20 }
    });
    let mut runner = mapped_runner(vec![(0, gate)]);
    let _ = press(&mut runner, 0);
    set_menu_enum(&mut runner, "play.fx.type", "trance_gate");
    let _ = runner.outbox.drain_audio_commands();

    set_menu_number(&mut runner, "play.fx.trance_gate.rateMode", 0);

    let params = last_update_params(&mut runner);
    assert_eq!(params.get("rateHz"), Some(&json!(8)));
    assert!(!params.contains_key("ratePulses"));
}

#[test]
fn the_aux_rate_turn_follows_the_row_its_mode_shows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_menu_enum(&mut runner, "play.fx.type", "dub_throw");
    assert!(runner.menu.focus_item_key("play.fx.dub_throw.mixPct"));
    let time_key = |runner: &NativeRunner| runner.effective_aux_slot(1).turn.map(|turn| turn.key);
    assert_eq!(
        time_key(&runner).as_deref(),
        Some("play.fx.dub_throw.delayNote")
    );
    set_menu_number(&mut runner, "play.fx.dub_throw.delayMode", 0);
    assert_eq!(
        time_key(&runner).as_deref(),
        Some("play.fx.dub_throw.delayMs")
    );
    assert_eq!(
        runner.aux_key_target_label("play.fx.dub_throw.delayNote"),
        Some("Time Note".into()),
        "a binding to the hidden row still names it"
    );
}

/// Each two-length type has one Time Mode row that switches both lengths, and Reverse a Length
/// Mode; the note rows go out as clock pulses.
#[test]
fn a_time_mode_switches_both_lengths_and_sends_them_as_clock_pulses() {
    for (fx_type, mode, fixed, notes) in [
        (
            "filter_sweep",
            "timeMode",
            ["sweepInMs", "sweepOutMs"],
            [
                ("sweepInNote", "sweepInPulses", 24),
                ("sweepOutNote", "sweepOutPulses", 12),
            ],
        ),
        (
            "hp_riser",
            "timeMode",
            ["sweepInMs", "sweepOutMs"],
            [
                ("sweepInNote", "sweepInPulses", 96),
                ("sweepOutNote", "sweepOutPulses", 12),
            ],
        ),
        (
            "tape_stop",
            "timeMode",
            ["stopMs", "startMs"],
            [
                ("stopNote", "stopPulses", 24),
                ("startNote", "startPulses", 12),
            ],
        ),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        set_menu_enum(&mut runner, "play.fx.type", fx_type);
        let key = |row: &str| format!("play.fx.{fx_type}.{row}");
        for row in fixed {
            assert!(shown(&runner, &key(row)), "{fx_type} {row}");
        }
        for (note, _, _) in notes {
            assert!(!shown(&runner, &key(note)), "{fx_type} {note}");
        }

        set_menu_number(&mut runner, &key(mode), 1);

        let params = runner.play_fx_selected.audio_params();
        for row in fixed {
            assert!(!shown(&runner, &key(row)), "{fx_type} {row}");
            assert!(!params.contains_key(row), "{fx_type} {row} in {params:?}");
        }
        for (note, pulses, expected) in notes {
            assert!(shown(&runner, &key(note)), "{fx_type} {note}");
            assert_eq!(params.get(pulses), Some(&json!(expected)), "{fx_type}");
        }
        assert!(!params.contains_key(mode));
    }

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_menu_enum(&mut runner, "play.fx.type", "reverse");
    assert!(shown(&runner, "play.fx.reverse.lengthMs"));
    set_menu_number(&mut runner, "play.fx.reverse.lengthMode", 1);
    assert!(!shown(&runner, "play.fx.reverse.lengthMs"));
    assert!(shown(&runner, "play.fx.reverse.lengthNote"));
    let params = runner.play_fx_selected.audio_params();
    assert_eq!(params.get("lengthPulses"), Some(&json!(12)));
    assert!(!params.contains_key("lengthMs"));
}

/// Back in ms, each length keeps the time its note played at the clock's tempo, inside the ms
/// row's range, as a bus Delay's Time does; a held effect gets those times.
#[test]
fn back_in_ms_each_length_keeps_the_time_its_note_played() {
    let tape = json!({
        "fxType": "tape_stop",
        "targetKey": "master",
        "params": { "timeMode": 1, "stopMs": 700, "stopNote": 7, "startMs": 300, "startNote": 5 }
    });
    let mut runner = mapped_runner(vec![(0, tape)]);
    assert!(runner.set_transport_bpm(90.0));
    let _ = press(&mut runner, 0);
    set_menu_enum(&mut runner, "play.fx.type", "tape_stop");
    set_menu_number(&mut runner, "play.fx.tape_stop.timeMode", 1);
    let _ = runner.outbox.drain_audio_commands();

    set_menu_number(&mut runner, "play.fx.tape_stop.timeMode", 0);

    let stored = &runner.play_fx_selected.params;
    assert_eq!((stored["stopMs"], stored["startMs"]), (667, 333));
    assert_eq!(
        runner.menu.number_for_key("play.fx.tape_stop.stopMs"),
        Some(667)
    );
    let params = last_update_params(&mut runner);
    assert_eq!(params.get("stopMs"), Some(&json!(667)));
    assert_eq!(params.get("startMs"), Some(&json!(333)));
    assert!(!params.contains_key("stopPulses"));

    set_menu_number(&mut runner, "play.fx.tape_stop.timeMode", 1);
    assert_eq!(
        runner.play_fx_selected.params["stopMs"], 667,
        "switching to note leaves the ms rows alone"
    );

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.set_transport_bpm(60.0));
    set_menu_enum(&mut runner, "play.fx.type", "hp_riser");
    set_menu_number(&mut runner, "play.fx.hp_riser.timeMode", 1);
    set_menu_number(&mut runner, "play.fx.hp_riser.sweepInNote", 15);
    set_menu_number(&mut runner, "play.fx.hp_riser.timeMode", 0);
    assert_eq!(
        runner.play_fx_selected.params["sweepInMs"], 8_000,
        "a 4/1 at 60 BPM stops at Sweep In's 8 s"
    );

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.set_transport_bpm(90.0));
    set_menu_enum(&mut runner, "play.fx.type", "dub_throw");
    set_menu_number(&mut runner, "play.fx.dub_throw.delayNote", 5);
    set_menu_number(&mut runner, "play.fx.dub_throw.delayMode", 0);
    assert_eq!(
        runner.play_fx_selected.params["delayMs"], 333,
        "a dub throw's 1/8 at 90 BPM"
    );
}

#[test]
fn back_in_hz_a_rate_keeps_the_rate_its_note_played_in_whole_hz_within_its_row() {
    let rate_back_in_hz = |fx_type: &str, bpm: f64, note: i32| {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        assert!(runner.set_transport_bpm(bpm));
        set_menu_enum(&mut runner, "play.fx.type", fx_type);
        if runner.play_fx_selected.params["rateMode"] == 0 {
            set_menu_number(&mut runner, &format!("play.fx.{fx_type}.rateMode"), 1);
        }
        set_menu_number(&mut runner, &format!("play.fx.{fx_type}.rateNote"), note);
        set_menu_number(&mut runner, &format!("play.fx.{fx_type}.rateMode"), 0);
        runner.play_fx_selected.params["rateHz"]
    };

    assert_eq!(
        rate_back_in_hz("stutter", 100.0, 5),
        3,
        "a 1/8 at 100 BPM is 3.33 Hz"
    );
    assert_eq!(
        rate_back_in_hz("trance_gate", 90.0, 2),
        9,
        "a 1/16T at 90 BPM"
    );
    assert_eq!(
        rate_back_in_hz("stutter", 240.0, 0),
        32,
        "a 1/32T at 240 BPM is 48 Hz"
    );
}

#[test]
fn a_mapped_note_past_its_range_stores_the_last_note() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_menu_enum(&mut runner, "play.fx.type", "reverse");
    assert!(runner.apply_param_binding_value(
        "play.fx.reverse.lengthNote",
        json!(40),
        &mut Default::default()
    ));
    assert_eq!(runner.play_fx_selected.params["lengthNote"], 7);
}

#[test]
fn the_aux_length_turns_follow_the_rows_their_mode_shows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_menu_enum(&mut runner, "play.fx.type", "tape_stop");
    assert!(runner.menu.focus_item_key("play.fx.tape_stop.timeMode"));
    let turn_key =
        |runner: &NativeRunner, slot| runner.effective_aux_slot(slot).turn.map(|turn| turn.key);
    assert_eq!(
        turn_key(&runner, 0).as_deref(),
        Some("play.fx.tape_stop.stopMs")
    );
    assert_eq!(
        turn_key(&runner, 1).as_deref(),
        Some("play.fx.tape_stop.startMs")
    );
    set_menu_number(&mut runner, "play.fx.tape_stop.timeMode", 1);
    assert_eq!(
        turn_key(&runner, 0).as_deref(),
        Some("play.fx.tape_stop.stopNote")
    );
    assert_eq!(
        turn_key(&runner, 1).as_deref(),
        Some("play.fx.tape_stop.startNote")
    );
    assert_eq!(
        runner.aux_key_target_label("play.fx.tape_stop.stopMs"),
        Some("Stop".into()),
        "a binding to the hidden row still names it"
    );
}

/// A setup saved before the length Modes existed loads in ms and sends the engine exactly the
/// params it sent before, so it sounds bit-identical.
#[test]
fn a_length_setup_saved_before_its_mode_sends_the_same_params() {
    use crate::native_runner::play_fx::config::PlayFxConfig;
    for (fx_type, saved) in [
        (
            "filter_sweep",
            json!({ "cutoffPct": 63, "resonancePct": 60, "sweepInMs": 120, "sweepOutMs": 300 }),
        ),
        (
            "hp_riser",
            json!({ "cutoffPct": 60, "resonancePct": 30, "sweepInMs": 4000, "sweepOutMs": 150 }),
        ),
        ("tape_stop", json!({ "stopMs": 1600, "startMs": 700 })),
        ("reverse", json!({ "mixPct": 100, "lengthMs": 125 })),
    ] {
        let config = PlayFxConfig::with_params(fx_type, "master", &saved);
        let sent = config.audio_params();
        let expected = saved.as_object().unwrap().clone().into_iter().collect();
        assert_eq!(sent, expected, "{fx_type}");
    }
}
