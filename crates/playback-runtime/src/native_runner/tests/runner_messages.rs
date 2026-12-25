use super::*;
pub(crate) use crate::protocol::{PadEvent, TileHit};

pub(crate) fn snapshot_from(messages: &[RunnerMessage]) -> Value {
    messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::Snapshot { snapshot } => Some(snapshot.clone()),
            _ => None,
        })
        .expect("snapshot message")
}

pub(crate) fn led_tiles(snapshot: &Value) -> Vec<Value> {
    let rgb = snapshot["leds"]["rgb"].as_array().expect("led rgb array");
    (0..64)
        .map(|index| {
            let offset = index * 3;
            json!({
                "r": rgb[offset].as_u64().unwrap(),
                "g": rgb[offset + 1].as_u64().unwrap(),
                "b": rgb[offset + 2].as_u64().unwrap(),
            })
        })
        .collect()
}

/// Audio or MIDI events in order; internal tile hits and releases appear as notes keyed `(slot, tile)`.
pub(crate) fn routed_events(
    messages: &[RunnerMessage],
    midi: bool,
) -> Vec<platform_core::MusicalEvent> {
    messages
        .iter()
        .flat_map(|message| match (midi, message) {
            (false, RunnerMessage::MusicalEvents { events })
            | (true, RunnerMessage::MidiEvents { events }) => events.clone(),
            (false, RunnerMessage::PadEvents { events }) => events
                .iter()
                .map(|event| match *event {
                    PadEvent::Release {
                        instrument_slot,
                        tile,
                        ..
                    } => platform_core::MusicalEvent::NoteOff {
                        channel: instrument_slot,
                        note: tile,
                    },
                    PadEvent::Hit(TileHit {
                        instrument_slot,
                        tile,
                        velocity,
                        ..
                    }) => platform_core::MusicalEvent::NoteOn {
                        channel: instrument_slot,
                        note: tile,
                        velocity,
                        duration_ms: None,
                    },
                })
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

pub(crate) fn pad_events(messages: &[RunnerMessage]) -> Vec<PadEvent> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::PadEvents { events } => events.as_slice(),
            _ => &[],
        })
        .cloned()
        .collect()
}

pub(crate) fn tile_hits(messages: &[RunnerMessage]) -> Vec<TileHit> {
    pad_events(messages)
        .iter()
        .filter_map(|event| event.hit().cloned())
        .collect()
}

/// The `(voice, tile)` of each tile release in `messages`.
pub(crate) fn pad_releases(messages: &[RunnerMessage]) -> Vec<(u8, u8)> {
    pad_events(messages)
        .iter()
        .filter_map(|event| match *event {
            PadEvent::Release { voice, tile, .. } => Some((voice, tile)),
            PadEvent::Hit(_) => None,
        })
        .collect()
}

pub(crate) fn tile_hit_ons(messages: &[RunnerMessage]) -> Vec<(u8, u8)> {
    tile_hits(messages)
        .iter()
        .map(|hit| (hit.instrument_slot, hit.voice))
        .collect()
}

pub(crate) fn musical_note_ons(messages: &[RunnerMessage]) -> Vec<(u8, u8)> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => events.as_slice(),
            _ => &[],
        })
        .filter_map(|event| match event {
            platform_core::MusicalEvent::NoteOn { channel, note, .. } => Some((*channel, *note)),
            _ => None,
        })
        .collect()
}

pub(crate) fn effects(messages: &[RunnerMessage]) -> Vec<RuntimePlatformEffect> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => Some(effects.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

pub(crate) fn audio_commands(messages: &[RunnerMessage]) -> Vec<RuntimeAudioCommand> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

pub(crate) fn assert_deferred_autosave_payload(messages: &[RunnerMessage]) {
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveDefault { mode, .. }
                    if matches!(mode, Some(crate::DefaultSaveMode::Deferred))
            ))
    )));
}

/// The notes in `messages` on the internal (`midi` false) or MIDI lane, as `+note` and `-note`.
pub(crate) fn words(messages: &[RunnerMessage], midi: bool) -> Vec<String> {
    routed_events(messages, midi)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(format!("+{note}")),
            MusicalEvent::NoteOff { note, .. } => Some(format!("-{note}")),
            MusicalEvent::Cc { .. } => None,
        })
        .collect()
}
