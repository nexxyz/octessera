//! A tile's intensity through its layer's Link Intensity: Amount and Offset, the Velocity, Filter
//! Cutoff and Slot lanes, an X/Y Velocity lane scaled by it, and a Notes In key's velocity as its
//! intensity.

use super::binding_fixtures::volume_binding;
use super::key_model::keys_layers;
use super::*;
use crate::runtime::MidiNote;
use platform_core::{MusicalEvent, TileTriggerIntent, TileTriggerKind, DEFAULT_TILE_INTENSITY};

pub(super) fn intent_at(
    runner: &NativeRunner,
    (x, y): (usize, usize),
    intensity: u8,
) -> TileTriggerIntent {
    let profile = runner.interpretation_profile_for_layer(0);
    TileTriggerIntent {
        x,
        y,
        degree: platform_core::compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &profile),
        kind: TileTriggerKind::Activate,
        intensity,
    }
}

/// What layer 0's On of tile `(x, y)` at `intensity` sounds between steps.
pub(super) fn on_at(
    runner: &mut NativeRunner,
    tile: (usize, usize),
    intensity: u8,
) -> Vec<MusicalEvent> {
    ons_at(runner, &[(tile, intensity)])
}

/// What layer 0's Ons of `tiles`, each at its intensity, sound together between steps.
pub(super) fn ons_at(
    runner: &mut NativeRunner,
    tiles: &[((usize, usize), u8)],
) -> Vec<MusicalEvent> {
    let intents = tiles
        .iter()
        .map(|(tile, intensity)| intent_at(runner, *tile, *intensity))
        .collect::<Vec<_>>();
    let mapping = runner.mapping_config_for_layer(0);
    let mapped = platform_core::map_intents_to_musical_events(&intents, &mapping);
    let intents = mapped
        .event_intents
        .into_iter()
        .map(Some)
        .collect::<Vec<_>>();
    let messages = runner
        .routed_outside_step_messages(0, mapped.events, &intents)
        .unwrap();
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

pub(super) fn velocities(events: &[MusicalEvent]) -> Vec<u8> {
    events
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { velocity, .. } => Some(*velocity),
            _ => None,
        })
        .collect()
}

fn runner() -> NativeRunner {
    NativeRunner::new(NativeRunnerConfig::default()).unwrap()
}

#[test]
fn the_default_intensity_plays_each_level_as_that_velocity() {
    let link = NativeLinkLayer::default();
    for value in 1..=127 {
        assert_eq!(link.intensity.level(value), value);
        assert_eq!(link.intensity_velocity(value), value);
    }
    assert_eq!(link.intensity.level(0), 0);
    assert_eq!(DEFAULT_TILE_INTENSITY, 96);
}

#[test]
fn a_tile_plays_its_intensity_as_its_velocity() {
    let mut runner = runner();
    assert_eq!(velocities(&on_at(&mut runner, (2, 3), 96)), [96]);
    assert_eq!(velocities(&on_at(&mut runner, (2, 3), 40)), [40]);
    assert_eq!(velocities(&on_at(&mut runner, (2, 3), 127)), [127]);
}

#[test]
fn amount_scales_and_offset_moves_the_intensity_inside_0_to_127() {
    let mut runner = runner();
    let intensity = &mut runner.layers[0].link.intensity;
    intensity.amount_pct = 50;
    assert_eq!(intensity.level(96), 48);
    intensity.offset = 20;
    assert_eq!(intensity.level(96), 68);
    intensity.amount_pct = 200;
    assert_eq!(intensity.level(96), 127);
    intensity.amount_pct = 100;
    intensity.offset = -100;
    assert_eq!(intensity.level(96), 0);
    runner.layers[0].link.intensity.offset = 20;
    assert_eq!(velocities(&on_at(&mut runner, (2, 3), 50)), [70]);
}

#[test]
fn with_the_velocity_lane_off_every_intensity_plays_the_base_velocity() {
    let mut runner = runner();
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Intensity, LaneKind::Velocity)
        .enabled = false;
    assert_eq!(velocities(&on_at(&mut runner, (2, 3), 20)), [96]);
}

#[test]
fn an_intensity_filter_lane_sends_its_value_with_the_note_and_averages_with_an_x_lane() {
    let mut runner = runner();
    let link = &mut runner.layers[0].link;
    link.lane_mut(ModulationAxis::Intensity, LaneKind::FilterCutoff)
        .enabled = true;
    link.lane_mut(ModulationAxis::Intensity, LaneKind::FilterCutoff)
        .from = 0;
    link.lane_mut(ModulationAxis::Intensity, LaneKind::FilterCutoff)
        .to = 127;
    let cutoff = |events: &[MusicalEvent]| {
        events.iter().find_map(|event| match event {
            MusicalEvent::Cc {
                controller: 74,
                value,
                ..
            } => Some(*value),
            _ => None,
        })
    };
    let events = on_at(&mut runner, (2, 3), 64);
    assert_eq!(cutoff(&events), Some(64));
    assert!(matches!(events.last(), Some(MusicalEvent::NoteOn { .. })));
    let x = runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff);
    x.enabled = true;
    x.from = 0;
    x.to = 0;
    assert_eq!(cutoff(&on_at(&mut runner, (2, 3), 64)), Some(32));
}

#[test]
fn an_x_velocity_lane_plays_its_value_at_the_default_intensity_and_scales_with_another() {
    let mut runner = runner();
    let lane = runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::Velocity);
    lane.enabled = true;
    lane.from = 1;
    lane.to = 127;
    assert_eq!(velocities(&on_at(&mut runner, (7, 3), 96)), [127]);
    assert_eq!(velocities(&on_at(&mut runner, (7, 3), 48)), [63]);
}

#[test]
fn an_intensity_slot_follows_the_loudest_event_of_the_step() {
    let mut runner = runner();
    runner.layers[0]
        .param_mods
        .slots_mut(ModulationAxis::Intensity)[0] = Some(volume_binding());
    let step = [40, 127, 60].map(|intensity| intent_at(&runner, (2, 3), intensity));
    runner.apply_runtime_modulation(&step, 0);
    assert_eq!(runner.instruments[0].volume, 100);
    let quiet = intent_at(&runner, (2, 3), 0);
    runner.apply_runtime_modulation(&[quiet], 0);
    assert_eq!(runner.instruments[0].volume, 0);
}

/// A finger on a Keys, a Looper and a Note Preview tile moves an Intensity Slot by the level after
/// Amount and Offset, as a step does, and by nothing when that level is 0.
#[test]
fn an_intensity_slot_follows_a_live_press_after_amount_and_offset() {
    for behavior in ["keys", "looper", "sequencer"] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: behavior.into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.layers[0].link.note_preview = true;
        runner.layers[0].link.intensity.amount_pct = 50;
        runner.layers[0].link.intensity.offset = 20;
        runner.layers[0]
            .param_mods
            .slots_mut(ModulationAxis::Intensity)[0] = Some(volume_binding());
        runner.refresh_all_layer_links();
        let press = json!({ "type": "grid_press", "x": 2, "y": 3 });
        device_input(&mut runner, press);
        assert_eq!(runner.instruments[0].volume, 54, "{behavior}: level 68");
        runner.layers[0].link.intensity.offset = -127;
        runner.refresh_all_layer_links();
        let press = json!({ "type": "grid_press", "x": 5, "y": 3 });
        device_input(&mut runner, press);
        assert_eq!(runner.instruments[0].volume, 54, "{behavior}: no note");
    }
}

fn key_velocities(runner: &mut NativeRunner, velocity: u8) -> Vec<u8> {
    let messages = runner
        .send_midi_note(MidiNote {
            channel: 0,
            note: 60,
            velocity,
        })
        .unwrap();
    runner
        .send_midi_note(MidiNote {
            channel: 0,
            note: 60,
            velocity: 0,
        })
        .unwrap();
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(velocities(events)),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn a_notes_in_key_plays_its_velocity_as_the_layers_intensity() {
    let mut runner = keys_layers(false);
    runner.test_set_midi_enabled(true);
    runner.midi.notes_in = true;
    assert_eq!(key_velocities(&mut runner, 70), [70]);
    runner.layers[0].link.intensity.amount_pct = 50;
    runner.refresh_all_layer_links();
    assert_eq!(key_velocities(&mut runner, 70), [35]);
    runner.layers[0].link.intensity.offset = -127;
    runner.refresh_all_layer_links();
    assert!(key_velocities(&mut runner, 70).is_empty());
}

#[test]
fn an_arp_turn_plays_the_intensity_its_key_went_down_at() {
    let mut runner = keys_layers(false);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    on_at(&mut runner, (2, 3), 40);
    let press = runner.link_arp.pools[0][0].keys[0].press.clone();
    let again = crate::native_runner::modulation::tile_routing::press_at_lanes(
        &press,
        runner.layers[0].lanes(),
        0,
    );
    assert_eq!(again.velocity, 40);
}
