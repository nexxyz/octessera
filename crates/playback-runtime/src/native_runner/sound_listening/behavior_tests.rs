//! The behaviors that listen to the sound, from the sound to the tiles and the notes: through the
//! real engine once per form, else with levels raised by hand.

use super::{ListenTo, SoundListening};
use crate::musical_engine_event;
use crate::native_menu::NativeMenuValue;
use crate::native_runner::tests::*;
use crate::native_runner::*;
use platform_core::grid_index;
use realtime_engine::synth::{
    normalize_audio_config, EngineEvent, MixerRoute, SignalSource, SignalTap, SynthEngine,
    DEFAULT_AUDIO_SAMPLE_RATE,
};

const LISTENERS: [&str; 3] = ["spectrum", "volumes", "waveform"];
const LISTEN_TO: &str = "layers.0.build.listenTo";
/// The clock pulses of a step of layer 1, 1/16.
const STEP: u32 = 6;

fn set_menu_enum(runner: &mut NativeRunner, key: &str, value: &str) {
    runner.menu.set_enum_value_for_key(key, value);
    runner.apply_or_schedule_menu_key(key).unwrap();
}

fn press_play_key(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "button_s", "pressed": true }))
}

fn private_tap() -> &'static SignalTap {
    Box::leak(Box::new(SignalTap::new()))
}

/// L1 runs `behavior` at 1/16 beside empty layers and hears `tap`.
fn listening(behavior: &str, tap: &'static SignalTap) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for layer in 1..LAYER_COUNT {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    runner.select_layer_behavior(0, behavior).unwrap();
    runner.sound_listening = SoundListening::new(tap);
    runner.skip_startup_splash();
    runner.rebuild_menu();
    if behavior != "none" {
        set_menu_enum(&mut runner, "algorithmStep", "1/16");
    }
    runner
}

/// How many tiles each column has lit.
fn heights(runner: &NativeRunner) -> [usize; GRID_WIDTH] {
    let tiles = runner.layers[0].engine.model().unwrap().tiles;
    std::array::from_fn(|x| {
        (0..GRID_HEIGHT)
            .filter(|y| tiles[grid_index(x, *y)])
            .count()
    })
}

/// A runner and the engine that plays it, whose sound it hears.
struct Rig {
    runner: NativeRunner,
    engine: SynthEngine,
    tap: &'static SignalTap,
}

impl Rig {
    fn new(behavior: &str) -> Self {
        let tap = private_tap();
        let mut runner = listening(behavior, tap);
        // Nothing the layer hears comes back as a note of its own.
        runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Zero;
        for instrument in &mut runner.instruments {
            instrument.kind = InstrumentType::Synth;
            instrument.route = MixerRoute::Direct;
            let synth = Arc::make_mut(&mut instrument.synth_config);
            synth["osc1"]["waveform"] = json!("sine");
            synth["osc2"]["levelPct"] = json!(0);
            synth["filter"]["cutoffHz"] = json!(12_000);
        }
        runner.refresh_all_layer_links();
        let mut engine = SynthEngine::new(DEFAULT_AUDIO_SAMPLE_RATE);
        let audio = normalize_audio_config(&runner.audio_snapshot_payload()).unwrap();
        engine.set_instruments(audio.instruments_config());
        engine.set_signal_tap(tap);
        let mut rig = Self {
            runner,
            engine,
            tap,
        };
        let messages = press_play_key(&mut rig.runner);
        rig.hear(&messages);
        rig
    }

    fn hear(&mut self, messages: &[RunnerMessage]) {
        for message in messages {
            match message {
                RunnerMessage::MusicalEvents { events } => {
                    for event in events {
                        if let EngineEvent::NoteOn {
                            instrument_slot,
                            note,
                            velocity,
                            duration_ms,
                            ..
                        } = musical_engine_event(event, None)
                        {
                            self.engine
                                .note_on(instrument_slot, note, velocity, duration_ms);
                        }
                    }
                }
                RunnerMessage::AudioCommands { commands } => {
                    for command in commands {
                        if let RuntimeAudioCommand::SetInstrumentMixer {
                            instrument_slot,
                            volume_pct,
                            pan_pos,
                            ..
                        } = command
                        {
                            self.engine.set_instrument_mixer(
                                *instrument_slot,
                                *volume_pct,
                                *pan_pos,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn play(&mut self, pulses: u32) {
        let frames = DEFAULT_AUDIO_SAMPLE_RATE as usize / 48;
        let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..pulses {
            self.engine
                .render_interleaved_block(frames, &mut left, &mut right, &mut out);
            // The output hands over the finished mix.
            self.tap
                .publish_master(&out, frames, DEFAULT_AUDIO_SAMPLE_RATE);
            let messages = internal_pulses(&mut self.runner, 1);
            self.hear(&messages);
        }
    }
}

#[test]
fn a_sine_lights_its_band() {
    for (to, slot) in [(ListenTo::Master, 5), (ListenTo::Instrument(2), 2)] {
        let mut rig = Rig::new("spectrum");
        set_menu_enum(&mut rig.runner, LISTEN_TO, &to.wire_name());
        rig.engine.note_on(slot, 79, 127, 60_000);
        rig.play(4 * STEP);
        let bars = heights(&rig.runner);
        assert!(bars[3] >= 5, "784 Hz, between 440 and 980 Hz: {bars:?}");
        assert!(
            (0..GRID_WIDTH).all(|band| band == 3 || bars[band] < bars[3]),
            "{bars:?}"
        );
        assert_eq!((bars[0], bars[7]), (0, 0), "{bars:?}");
    }
    let mut rig = Rig::new("spectrum");
    set_menu_enum(&mut rig.runner, LISTEN_TO, "I4");
    rig.engine.note_on(2, 79, 127, 60_000);
    rig.play(4 * STEP);
    assert_eq!(heights(&rig.runner), [0; 8], "I4 plays nothing");
}

#[test]
fn a_loud_instrument_stands_tall_and_a_muted_one_dark() {
    let mut rig = Rig::new("volumes");
    rig.runner.toggle_instrument_mute(1);
    rig.play(STEP);
    for slot in 0..3 {
        rig.engine
            .note_on(slot, 69, if slot == 2 { 20 } else { 127 }, 60_000);
    }
    rig.play(4 * STEP);
    let bars = heights(&rig.runner);
    assert!(
        bars[0] >= 5 && bars[1] == 0 && 0 < bars[2] && bars[2] < bars[0],
        "loud, muted and soft: {bars:?}"
    );
    assert_eq!(bars[3..], [0; 5]);
    rig.runner.toggle_instrument_mute(1);
    rig.play(4 * STEP);
    let bars = heights(&rig.runner);
    assert_eq!(bars[1], bars[0], "unmuted: {bars:?}");
}

#[test]
fn a_wave_is_dark_until_something_sounds() {
    let mut rig = Rig::new("waveform");
    rig.play(4 * STEP);
    assert_eq!(heights(&rig.runner), [0; 8]);
    rig.engine.note_on(0, 69, 127, 60_000);
    rig.play(4 * STEP);
    assert_eq!(heights(&rig.runner), [1; 8]);
}

#[test]
fn listen_to_shows_for_a_behavior_that_listens_with_what_it_can_hear() {
    let tap = private_tap();
    for behavior in platform_core::list_native_behavior_ids() {
        let runner = listening(behavior, tap);
        let listens = LISTENERS.contains(behavior);
        let shown = |key: &str| runner.menu.item_for_key(key).is_some();
        assert_eq!(shown(LISTEN_TO), listens, "{behavior}");
        if listens {
            assert!(!shown("layers.0.build.seeded"), "{behavior}");
            let count = match *behavior {
                "volumes" => 3,
                _ => 2 + INSTRUMENT_COUNT + BUS_COUNT,
            };
            let row = runner.menu.item_for_key(LISTEN_TO).unwrap();
            assert!(
                matches!(row.value, NativeMenuValue::Enum { options, .. } if options.len() == count)
            );
            assert!(!shown("behavior.typeDefaults"), "{behavior}");
        }
    }
}

#[test]
fn a_pick_starts_listen_to_afresh_and_a_saved_patch_keeps_it() {
    let tap = private_tap();
    let mut runner = listening("spectrum", tap);
    let shows = |runner: &NativeRunner| runner.menu.value_for_key(LISTEN_TO);
    for (behavior, shown) in [
        ("volumes", Some("instruments")),
        ("life", None),
        ("waveform", Some("master")),
        ("spectrum", Some("master")),
    ] {
        runner.listen_to[0] = ListenTo::Bus(2);
        runner.select_layer_behavior(0, behavior).unwrap();
        assert_eq!(shows(&runner).as_deref(), shown, "{behavior}");
        if shown.is_none() {
            assert_eq!(runner.listen_to[0], ListenTo::Off);
        }
    }
    for choice in ["B3", "off"] {
        set_menu_enum(&mut runner, LISTEN_TO, choice);
        let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        loaded
            .apply_config_payload(runner.config_payload())
            .unwrap();
        assert_eq!(shows(&loaded).as_deref(), Some(choice));
        assert_eq!(loaded.listen_to[0], runner.listen_to[0]);
    }
}

#[test]
fn off_is_dark_and_takes_no_sound() {
    for behavior in LISTENERS {
        let tap = private_tap();
        let mut runner = listening(behavior, tap);
        press_play_key(&mut runner);
        let play = |runner: &mut NativeRunner| {
            for _ in 0..12 {
                strike(tap, false);
                let wave = (0..2048).map(|at| (at as f32 * 0.05).sin());
                tap.publish_mono(SignalSource::Master, wave, DEFAULT_AUDIO_SAMPLE_RATE);
                internal_pulses(runner, 1);
            }
            (
                heights(runner) != [0; 8],
                tap.measures_peaks() || !tap.selected().is_empty(),
            )
        };
        assert_eq!(play(&mut runner), (true, true), "{behavior}");
        set_menu_enum(&mut runner, LISTEN_TO, "off");
        assert_eq!(play(&mut runner), (false, false), "{behavior}");
    }
}

/// I1 at full level, or with `quiet` 27 dB below it, half as high.
fn strike(tap: &SignalTap, quiet: bool) {
    let peak = if quiet { 0.045 } else { 1.0 };
    tap.raise_peak(SignalSource::Instrument(0), peak);
}

#[test]
fn the_bars_move_on_the_step_rate_and_the_line_reads_them_on_its_own() {
    let tap = private_tap();
    let mut runner = listening("volumes", tap);
    set_menu_enum(&mut runner, "algorithmStep", "1/4");
    set_menu_enum(&mut runner, "layers.0.link.scanMode", "scanning");
    set_menu_enum(&mut runner, "layers.0.link.scanUnit", "1/16");
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_all_layer_links();
    press_play_key(&mut runner);
    let (mut moves, mut reads) = (Vec::new(), Vec::new());
    for pulse in 1..=192 {
        strike(tap, (pulse - 1) / 24 % 2 == 0);
        let before = heights(&runner);
        let messages = internal_pulses(&mut runner, 1);
        if heights(&runner) != before {
            moves.push(pulse);
        }
        if !musical_note_ons(&messages).is_empty() {
            reads.push(pulse);
        }
    }
    assert_eq!(moves, [24, 48, 72, 96, 120, 144, 168, 192][..]);
    assert_eq!(reads, [48, 96, 144, 192], "the line on column 1");
}

fn note_on_velocities(messages: &[RunnerMessage]) -> Vec<u8> {
    let events = messages.iter().flat_map(|message| match message {
        RunnerMessage::MusicalEvents { events } => events.as_slice(),
        _ => &[],
    });
    events
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { velocity, .. } => Some(*velocity),
            _ => None,
        })
        .collect()
}

#[test]
fn a_wave_that_stops_plays_its_tile_off_notes_softly() {
    let tap = private_tap();
    let mut runner = listening("waveform", tap);
    let link = &mut runner.layers[0].link;
    link.activate.action = TriggerAction::None;
    link.deactivate.action = TriggerAction::NoteOn;
    runner.refresh_all_layer_links();
    press_play_key(&mut runner);
    let mut play = |amplitude: f32| {
        let mut velocities = Vec::new();
        for _ in 0..STEP {
            let wave = (0..2048).map(|at| amplitude * (at as f32 * 0.05).sin());
            tap.publish_mono(SignalSource::Master, wave, DEFAULT_AUDIO_SAMPLE_RATE);
            velocities.extend(note_on_velocities(&internal_pulses(&mut runner, 1)));
        }
        velocities
    };
    play(1.0);
    play(1.0);
    let off: Vec<_> = [play(0.0), play(0.0)].concat();
    assert!(
        !off.is_empty() && off.iter().all(|velocity| *velocity < 64),
        "{off:?}"
    );
}

#[test]
fn a_louder_bar_plays_harder_and_a_press_sounds_and_holds_its_column_one_step() {
    let tap = private_tap();
    let mut runner = listening("volumes", tap);
    press_play_key(&mut runner);
    internal_pulses(&mut runner, 1);
    let mut velocities = Vec::new();
    for quiet in [true, false] {
        for _ in 0..STEP {
            strike(tap, quiet);
            let messages = internal_pulses(&mut runner, 1);
            velocities.extend(note_on_velocities(&messages));
        }
    }
    let (soft, loud) = (velocities[0], *velocities.last().unwrap());
    assert!(soft + 20 < loud, "{velocities:?}");

    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 5, "y": 2 }));
    assert_eq!(musical_note_ons(&pressed).len(), 1);
    assert_eq!(heights(&runner)[5], 3);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 5, "y": 2 }),
    );
    internal_pulses(&mut runner, STEP);
    assert_eq!(heights(&runner)[5], 3, "through the next step");
    internal_pulses(&mut runner, STEP);
    assert_eq!(heights(&runner)[5], 0);
}

#[test]
fn a_song_at_rest_hears_nothing_and_play_starts_from_silence() {
    for button in ["button_s", "stop"] {
        let tap = private_tap();
        let mut runner = listening("volumes", tap);
        press_play_key(&mut runner);
        internal_pulses(&mut runner, 1);
        strike(tap, false);
        internal_pulses(&mut runner, STEP);
        assert!(heights(&runner)[0] > 0 && tap.measures_peaks());
        match button {
            "stop" => drop(runner.send(HostMessage::TransportStop).unwrap()),
            _ => drop(press_play_key(&mut runner)),
        }
        assert!(!tap.measures_peaks(), "{button}");
        strike(tap, false);
        press_play_key(&mut runner);
        internal_pulses(&mut runner, STEP);
        assert_eq!(heights(&runner), [0; 8], "{button}");
    }
}

#[test]
fn a_layer_out_of_sight_hears_as_the_selected_one_does() {
    let tap = private_tap();
    let mut runner = listening("volumes", tap);
    runner.select_active_layer(3).unwrap();
    press_play_key(&mut runner);
    internal_pulses(&mut runner, 1);
    strike(tap, false);
    internal_pulses(&mut runner, STEP);
    assert_eq!(heights(&runner), [8, 0, 0, 0, 0, 0, 0, 0]);
}

/// A layer at 1/16 that hit at full level at pulse 1 and has been quiet since, up to pulse `until`.
fn hit_then_quiet(tap: &'static SignalTap, runner: &mut NativeRunner, until: u32) {
    press_play_key(runner);
    internal_pulses(runner, 1);
    for pulse in 2..=until {
        strike(tap, pulse > 2);
        internal_pulses(runner, 1);
    }
}

const QUIET: usize = 4;

#[test]
fn a_paused_behavior_goes_on_with_what_sounds_now() {
    for (loud_ago, height) in [(20, QUIET), (1, 8)] {
        let tap = private_tap();
        let mut runner = listening("volumes", tap);
        hit_then_quiet(tap, &mut runner, 12);
        runner.transport.layer_clocks[0].behavior.paused = true;
        for pulse in 13..48 {
            strike(tap, pulse != 48 - loud_ago);
            internal_pulses(&mut runner, 1);
        }
        assert_eq!(heights(&runner)[0], QUIET);
        runner.transport.layer_clocks[0].behavior.paused = false;
        runner.count_in_time(0, LayerClock::Behavior);
        strike(tap, true);
        internal_pulses(&mut runner, 1);
        assert_eq!(heights(&runner)[0], height, "loud {loud_ago} pulses ago");
    }
}

#[test]
fn a_new_listener_or_choice_hears_nothing_from_before_it() {
    let tap = private_tap();
    let mut runner = listening("life", tap);
    runner.select_layer_behavior(1, "volumes").unwrap();
    hit_then_quiet(tap, &mut runner, 2);
    runner.select_layer_behavior(0, "volumes").unwrap();
    for pulse in 3..=12 {
        strike(tap, true);
        internal_pulses(&mut runner, 1);
        assert!(heights(&runner)[0] <= QUIET, "pulse {pulse}");
    }
    assert_eq!(heights(&runner)[0], QUIET);

    set_menu_enum(&mut runner, LISTEN_TO, "buses");
    tap.raise_peak(SignalSource::Bus(0), 0.045);
    internal_pulses(&mut runner, 6);
    assert_eq!(heights(&runner), [QUIET, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn a_step_by_hand_at_rest_shows_silence() {
    for behavior in LISTENERS {
        let tap = private_tap();
        let mut runner = listening(behavior, tap);
        let silent = {
            let engine = &runner.layers[0].engine;
            engine.model().unwrap().tiles
        };
        press_play_key(&mut runner);
        for _ in 0..12 {
            strike(tap, false);
            tap.publish_mono(
                SignalSource::Master,
                (0..2048).map(|at| (at as f32 * 0.05).sin()),
                DEFAULT_AUDIO_SAMPLE_RATE,
            );
            internal_pulses(&mut runner, 1);
        }
        assert_ne!(runner.layers[0].engine.model().unwrap().tiles, silent);
        press_play_key(&mut runner);
        device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
        device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
        );
        let shown = runner.layers[0].engine.model().unwrap().tiles;
        assert_eq!(shown, silent, "{behavior}");
    }
}
