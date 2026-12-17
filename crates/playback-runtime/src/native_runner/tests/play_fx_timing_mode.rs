//! Stutter's Rate Mode and the Time Modes of Trance Gate and Dub Throw work like a bus Delay's
//! Time Mode: only the row the Mode picks shows and sounds, and a note follows the tempo.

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
