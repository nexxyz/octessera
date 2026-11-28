//! Drum and Sampler tiles through the Arp: a tile arp note holds like its tile until the tile's
//! release, and a turn that would land with or after that release does not play.

use super::sampler_tiles::{intent, route, sampler_runner};
use super::*;
use platform_core::TileTriggerKind::{Activate, Deactivate};

/// A Keys layer at step quantize on the Hold Sampler with an Up Arp, its tiles pressed on one step
/// and let go on the next, every press and release routed at a layer step.
#[test]
fn tiles_let_go_a_step_after_their_press_leave_no_arp_turn_ringing() {
    for tiles in [2, 3] {
        let mut runner = sampler_runner("hold");
        runner
            .replace_layer_engine_with_config(
                0,
                NativeBehavior::Keys,
                json!({ "quantize": "step" }),
                None,
            )
            .unwrap();
        runner.layers[0].link.arp.mode = ArpMode::Up;
        runner.layers[0].link.arp.source = ArpSource::Held;
        runner.layers[0].link.arp.step_interval_steps = 1;
        runner.layers[0].link.deactivate_timing.delay_steps = 0;
        // Each tile its own pad, so no two tiles share a voice.
        for (pad, assignment) in runner.instruments[0]
            .sample_assignments
            .iter_mut()
            .enumerate()
        {
            assignment.sample_slot = pad;
        }
        let mut hits = Vec::new();
        let mut step = |runner: &mut NativeRunner| {
            let messages = runner
                .send(HostMessage::TransportPulseStep {
                    pulses: runner.step_pulses_for_layer(0),
                    source: SyncSource::Internal,
                    at_ppqn_pulse: None,
                    request_snapshot: Some(false),
                })
                .unwrap();
            for message in messages {
                if let RunnerMessage::TileHits { hits: step } = message {
                    hits.extend(step);
                }
            }
        };
        for x in 1..=tiles {
            device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 0 }));
        }
        step(&mut runner);
        for x in 1..=tiles {
            device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": x, "y": 0 }),
            );
        }
        for _ in 0..4 {
            step(&mut runner);
        }
        let ringing = (1..=tiles as u8)
            .map(|tile| {
                hits.iter()
                    .filter(|hit| hit.tile == tile)
                    .map(|hit| if hit.velocity > 0 { 1 } else { -1 })
                    .sum::<i32>()
            })
            .collect::<Vec<_>>();
        assert!(
            ringing.iter().all(|count| *count <= 0),
            "{tiles} tiles: {ringing:?} from {hits:?}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "{tiles} tiles");
    }
}

/// Two Sampler tiles tapped for one step on a Hold slot through an Up Arp, simultaneous or held:
/// the second tile's arp turn comes after both let go, so it never plays, and nothing rings on,
/// a looping pad included.
#[test]
fn a_tile_released_before_its_arp_turn_never_plays() {
    for (source, looping) in [
        (ArpSource::Simultaneous, false),
        (ArpSource::Held, false),
        (ArpSource::Held, true),
    ] {
        let mut runner = sampler_runner("hold");
        if looping {
            let mut payload = runner.config_payload();
            payload["runtimeConfig"]["instruments"][0]["sample"]["slots"][2]["loop"] =
                json!("forward");
            runner.apply_config_payload(payload).unwrap();
            runner.transport.transport = RuntimeTransportState::Playing;
        }
        runner.layers[0].link.arp.mode = ArpMode::Up;
        runner.layers[0].link.arp.source = source;
        let note = |note: u8, on: bool| {
            if on {
                MusicalEvent::NoteOn {
                    channel: 0,
                    note,
                    velocity: 100,
                    duration_ms: None,
                }
            } else {
                MusicalEvent::NoteOff { channel: 0, note }
            }
        };
        let both = |kind| [Some(intent(1, kind)), Some(intent(2, kind))];
        let mut hits = route(
            &mut runner,
            vec![note(60, true), note(62, true)],
            &both(Activate),
        );
        hits.extend(route(
            &mut runner,
            vec![note(60, false), note(62, false)],
            &both(Deactivate),
        ));
        for _ in 0..4 {
            let messages = runner
                .send(HostMessage::TransportPulseStep {
                    pulses: runner.step_pulses_for_layer(0),
                    source: SyncSource::Internal,
                    at_ppqn_pulse: None,
                    request_snapshot: Some(false),
                })
                .unwrap();
            for message in messages {
                if let RunnerMessage::TileHits { hits: step } = message {
                    hits.extend(step);
                }
            }
        }
        let ringing = (1..=2).map(|tile| {
            hits.iter()
                .filter(|hit| hit.tile == tile)
                .map(|hit| if hit.velocity > 0 { 1 } else { -1 })
                .sum::<i32>()
        });
        assert!(
            ringing.clone().all(|count| count <= 0),
            "{source:?}, looping {looping}: {:?} from {hits:?}",
            ringing.collect::<Vec<_>>()
        );
        assert_eq!(
            runner.held_keys.held_count(),
            0,
            "{source:?}, looping {looping}"
        );
    }
}
