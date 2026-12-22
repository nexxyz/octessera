use super::midi_note_in::audio;
use super::*;
use crate::native_runner::glide_unison::{NativeGlideUnison, GLIDE_TIME};
use crate::native_runner::modulation::audio::instrument_modulation_audio_command;
use crate::native_runner::modulation::target::{classify_key, TargetMode, TargetValueKind};

const FIELDS: [&str; 5] = [
    "glide.timeMs",
    "glide.mode",
    "unison.voices",
    "unison.detuneCents",
    "maxVoices",
];

fn glide_unison_commands(messages: &[RunnerMessage]) -> Vec<(usize, String, f32)> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetGlideUnisonParam {
                instrument_slot,
                path,
                value,
                ..
            } => Some((*instrument_slot, path.clone(), *value)),
            _ => None,
        })
        .collect()
}

fn device_step(runner: &mut NativeRunner, key: &str, delta: i32) -> Vec<RunnerMessage> {
    assert!(runner.menu.focus_item_key(key), "{key} is not in the menu");
    runner.menu.state.editing = true;
    let messages = turn_main(runner, delta);
    runner.menu.state.editing = false;
    messages
}

#[test]
fn glide_shows_on_pitched_internal_types_unison_on_the_oscillator_ones_and_max_voices_on_all_internal_ones(
) {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for kind in InstrumentType::ALL {
        runner.instruments[0].kind = kind;
        runner.rebuild_menu();
        let glides = matches!(
            kind,
            InstrumentType::Synth
                | InstrumentType::Fm
                | InstrumentType::Pluck
                | InstrumentType::Sampler
        );
        let doubles = glides && kind != InstrumentType::Sampler;
        for field in FIELDS {
            let expected = if field.starts_with("glide.") {
                glides
            } else if field == "maxVoices" {
                kind.sounds_internally()
            } else {
                doubles
            };
            assert_eq!(
                runner
                    .menu
                    .focus_item_key(&format!("instruments.0.{field}")),
                expected,
                "{kind:?} {field}"
            );
        }
    }
}

#[test]
fn device_edits_send_the_engine_each_value_and_save_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[1].kind = InstrumentType::Fm;
    runner.rebuild_menu();
    let _ = runner.messages_with_snapshot().unwrap();
    for field in FIELDS {
        let messages = device_step(&mut runner, &format!("instruments.1.{field}"), 1);
        let settings = runner.instruments[1].glide_unison;
        let stored = settings
            .number(field)
            .unwrap_or(f64::from(u8::from(settings.legato)));
        assert_eq!(
            glide_unison_commands(&messages),
            [(1, field.to_string(), stored as f32)],
            "{field}"
        );
    }
    let settings = runner.instruments[1].glide_unison;
    assert!(settings.legato);
    let [time, voices, detune, max_voices] = settings.values;
    assert!(
        time > 0 && voices == 2 && detune > 12 && max_voices > 8,
        "{:?}",
        settings.values
    );
    assert_eq!(runner.audio_revisions.revision, 0, "no slot rebuild");
    let saved = &runner.config_payload()["runtimeConfig"]["instruments"][1];
    assert_eq!(saved["glide"], json!({ "timeMs": time, "mode": "legato" }));
    assert_eq!(
        saved["unison"],
        json!({ "voices": 2, "detuneCents": detune })
    );
    assert_eq!(saved["maxVoices"], json!(max_voices));
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded
        .apply_config_payload(runner.config_payload())
        .unwrap();
    assert_eq!(loaded.instruments[1].glide_unison, settings);
}

#[test]
fn the_slot_config_carries_glide_and_unison_to_the_engine() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let settings = &mut runner.instruments[0].glide_unison;
    settings.set_number("glide.timeMs", 250.0);
    settings.set_mode("legato");
    settings.set_number("unison.voices", 3.0);
    settings.set_number("maxVoices", 1.0);
    let payload =
        super::super::instrument_audio_payload::instrument_audio_payload(&runner.instruments[0]);
    let slot: realtime_engine::synth::InstrumentSlotConfig =
        serde_json::from_value(payload).unwrap();
    assert_eq!(slot.voicing.glide.time_ms, 250.0);
    assert_eq!(
        slot.voicing.glide.mode,
        realtime_engine::synth::GlideMode::Legato
    );
    assert_eq!(slot.voicing.unison.voices, 3);
    assert_eq!(slot.voicing.unison.detune_cents, 12.0);
    assert_eq!(slot.voicing.max_voices, 1);
}

#[test]
fn a_patch_saved_before_glide_unison_and_max_voices_loads_them_at_their_defaults() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0]
        .glide_unison
        .set_number("unison.voices", 4.0);
    runner.instruments[0]
        .glide_unison
        .set_number("maxVoices", 30.0);
    let mut patch = runner.config_payload();
    for instrument in patch["runtimeConfig"]["instruments"]
        .as_array_mut()
        .unwrap()
    {
        let instrument = instrument.as_object_mut().unwrap();
        instrument.remove("glide");
        instrument.remove("unison");
        instrument.remove("maxVoices");
    }
    let loaded = super::super::with_added_keys(&patch);
    let slot = &loaded["runtimeConfig"]["instruments"][0];
    assert_eq!(slot["glide"], json!({ "timeMs": 0, "mode": "always" }));
    assert_eq!(slot["unison"], json!({ "voices": 1, "detuneCents": 12 }));
    assert_eq!(slot["maxVoices"], json!(8));
    let mut fresh = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    fresh.apply_config_payload(loaded).unwrap();
    assert_eq!(
        fresh.instruments[0].glide_unison,
        NativeGlideUnison::default()
    );
}

#[test]
fn every_row_is_a_binding_target_time_and_detune_numeric_voices_max_voices_and_mode_discrete() {
    for field in FIELDS {
        let key = format!("instruments.2.{field}");
        assert!(supported_param_binding_key(&key), "{key}");
        let (kind, mode, _) = classify_key(&key).unwrap();
        let expected = match field {
            "glide.mode" => (TargetValueKind::Enum, TargetMode::Discrete),
            "unison.voices" | "maxVoices" => (TargetValueKind::Numeric, TargetMode::Discrete),
            _ => (TargetValueKind::Numeric, TargetMode::Numeric),
        };
        assert_eq!((kind, mode), expected, "{key}");
        assert_eq!(
            crate::native_runner::is_live_link_lfo_target_for_picker(&key),
            matches!(field, "glide.timeMs" | "unison.detuneCents"),
            "{key}"
        );
    }
    assert!(matches!(
        instrument_modulation_audio_command(2, "unison.detuneCents", &json!(22.5)),
        Some(RuntimeAudioCommand::SetGlideUnisonParam { instrument_slot: 2, path, value, .. })
            if path == "unison.detuneCents" && value == 22.5
    ));
    assert!(matches!(
        instrument_modulation_audio_command(2, "glide.mode", &json!("legato")),
        Some(RuntimeAudioCommand::SetGlideUnisonParam { value, .. }) if value == 1.0
    ));

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Pluck;
    runner.rebuild_menu();
    let mut offered = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    for field in FIELDS {
        let key = format!("instruments.0.{field}");
        assert!(
            offered.iter().any(|binding| binding.key == key),
            "{key} is offered"
        );
    }
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].target = Some(numeric_binding("instruments.0.glide.timeMs", 0.0, 2000.0));
    runner.link_lfos[0].phase_pulses = 3;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.recompose_lfo_audio(false).unwrap();
    assert!(
        matches!(&runner.outbox.drain_audio_commands()[..], [RuntimeAudioCommand::SetGlideUnisonParam { instrument_slot: 0, path, .. }] if path == "glide.timeMs")
    );
}

/// The engine slot of `runner`'s instrument 0, mixed direct so a render hears it.
fn engine_for(runner: &NativeRunner) -> realtime_engine::synth::SynthEngine {
    let mut payload =
        super::super::instrument_audio_payload::instrument_audio_payload(&runner.instruments[0]);
    payload["mixer"] = json!({ "route": "direct", "pan": 16, "volume": 100.0 });
    let mut engine = realtime_engine::synth::SynthEngine::new(48_000);
    engine.set_instruments(realtime_engine::synth::InstrumentsConfig {
        instruments: vec![serde_json::from_value(payload).unwrap()],
        mixer: None,
        pan_positions: 33,
        master_volume: 100.0,
    });
    engine
}

/// Renders an A2 then `note` 50 ms later through `runner`'s slot: with Glide the note starts
/// sliding up from A2, so it renders unlike the same slot with Glide Time 0.
fn note_glides_in_engine(runner: &mut NativeRunner, note: u8) -> bool {
    let render = |runner: &NativeRunner| {
        let mut engine = engine_for(runner);
        let (mut left, mut right, mut out, mut all) = (vec![], vec![], vec![], vec![]);
        engine.note_on(0, 45, 100, 40);
        for block in 0..40 {
            if block == 19 {
                engine.note_on(0, note, 100, 500);
            }
            engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
            all.extend_from_slice(&out);
        }
        all
    };
    let glided = render(runner);
    let stored = runner.instruments[0].glide_unison;
    runner.instruments[0]
        .glide_unison
        .set_number("glide.timeMs", 0.0);
    let straight = render(runner);
    runner.instruments[0].glide_unison = stored;
    glided
        .iter()
        .zip(&straight)
        .any(|(a, b)| a.to_bits() != b.to_bits())
}

/// Glide set from the device: every path that sounds a note on the slot (a scan step, a Delay
/// Stamp copy, an Arp turn, a Looper replay, a live press, a Notes In key) reaches the engine
/// as a plain note-on of the slot, which the engine glides from the slot's previous chord.
#[test]
fn every_note_path_reaches_the_engine_slot_that_glides() {
    use super::delay_stamps::scan_with_stamps;
    use super::step_landing::pulse_by_pulse;
    let set_glide = |runner: &mut NativeRunner| {
        assert!(runner
            .menu
            .set_number_value_for_key("instruments.0.glide.timeMs", 200));
        runner
            .apply_or_schedule_menu_key("instruments.0.glide.timeMs")
            .unwrap();
        assert_eq!(runner.instruments[0].glide_unison.values[GLIDE_TIME], 200);
    };
    let first_note = |messages: &[RunnerMessage]| {
        audio(messages).into_iter().find_map(|event| match event {
            MusicalEvent::NoteOn {
                channel: 0, note, ..
            } => Some(note),
            _ => None,
        })
    };
    let check = |runner: &mut NativeRunner, messages: Vec<RunnerMessage>, path: &str| {
        let note = first_note(&messages).unwrap_or_else(|| panic!("{path} sounds no note"));
        assert!(note_glides_in_engine(runner, note), "{path}");
    };

    let mut scan = super::scan_events::scan_runner("hold", &[1]);
    set_glide(&mut scan);
    scan.transport.transport = RuntimeTransportState::Playing;
    let messages = pulse_by_pulse(&mut scan, 24);
    check(&mut scan, messages, "step");

    let mut stamped = scan_with_stamps(ScanLanes::Poly, 1, 0);
    set_glide(&mut stamped);
    let messages = pulse_by_pulse(&mut stamped, 24);
    check(&mut stamped, messages, "Delay copy");

    let mut arp = super::arp_pool::arp_keys(ArpMode::Up, "1/16");
    set_glide(&mut arp);
    arp.transport.transport = RuntimeTransportState::Playing;
    for index in [1, 2] {
        super::arp_pool::press(&mut arp, index);
    }
    let messages = pulse_by_pulse(&mut arp, 24);
    check(&mut arp, messages, "Arp turn");

    let mut looper = super::midi_note_in::playing_looper();
    set_glide(&mut looper);
    let note = super::midi_note_in::tile_notes()[0];
    super::midi_note_in::send_note(&mut looper, [0x90, note, 100]);
    super::midi_note_in::send_note(&mut looper, [0x80, note, 0]);
    let messages = pulse_by_pulse(&mut looper, 96);
    check(&mut looper, messages, "Looper replay");

    let mut keys = super::midi_note_in::keyboard_runner("keys");
    set_glide(&mut keys);
    let messages = device_input(&mut keys, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    check(&mut keys, messages, "live press");
    let messages = super::midi_note_in::send_note(&mut keys, [0x90, 64, 100]);
    check(&mut keys, messages, "Notes In key");
}

#[test]
fn a_config_with_an_unknown_or_out_of_range_glide_unison_or_max_voices_key_is_rejected_whole() {
    for (group, value) in [
        ("glide", json!({ "timeMs": 10, "slide": 3 })),
        ("glide", json!({ "timeMs": 2001 })),
        ("glide", json!({ "mode": "sometimes" })),
        ("glide", json!({ "mode": 1 })),
        ("unison", json!({ "voices": 0 })),
        ("unison", json!({ "voices": 5 })),
        ("unison", json!({ "detuneCents": 51 })),
        ("unison", json!({ "spreadPct": 50 })),
        ("maxVoices", json!(0)),
        ("maxVoices", json!(65)),
        ("maxVoices", json!("all")),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["instruments"][0][group] = value;
        assert_rejected_without_byte_changes(&mut runner, payload);
    }
}

/// A step's chord leaves the runtime in one batch on one stamp, with no Sequenced Offset between
/// its notes, so the host times them to one frame and the engine glides them as one chord (the
/// engine side: `rodio-engine-source`'s `timed_chord_glide_tests`).
#[test]
fn a_steps_chord_leaves_the_runtime_on_one_stamp() {
    use super::step_landing::pulse_by_pulse;
    let mut runner = super::scan_events::scan_runner("hold", &[1]);
    for y in [4, 6] {
        grid_tap(&mut runner, 1, y);
    }
    runner.transport.transport = RuntimeTransportState::Playing;
    let mut stamps = Vec::new();
    for _ in 0..24 {
        stamps.push(Vec::new());
        for message in pulse_by_pulse(&mut runner, 1) {
            match message {
                RunnerMessage::SequencedOffset { .. } => stamps.push(Vec::new()),
                RunnerMessage::MusicalEvents { events } => stamps.last_mut().unwrap().extend(
                    events.iter().filter_map(|event| match event {
                        MusicalEvent::NoteOn {
                            channel: 0, note, ..
                        } => Some(*note),
                        _ => None,
                    }),
                ),
                _ => {}
            }
        }
    }
    let chords: Vec<_> = stamps
        .into_iter()
        .filter(|notes| !notes.is_empty())
        .collect();
    assert_eq!(chords.len(), 1, "{chords:?}");
    assert_eq!(chords[0].len(), 3, "{chords:?}");
}
