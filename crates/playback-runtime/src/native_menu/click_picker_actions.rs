use super::click_picker::ClickPickerSlot;
use super::{
    action_item, group, NativeMenuAction, NativeMenuConfig, NativeMenuItem, PlatformAction,
};
use crate::native_runner::drum_config::DRUM_SOUNDS;
use crate::native_runner::launch::LaunchAction;

/// The menu actions a click picker offers after the active layer's behavior actions and Restart
/// Layer: Sample, Drum and MIDI Drum Assign, Assign FX, Drum Preview, CC Learn, the trigger
/// probability, Delay Stamp, Note Mapping and Arp Pattern Assign, the Launch page's actions, and
/// Recording. Each runs from a
/// click as from its menu row.
pub(super) fn menu_action_groups(
    slot: ClickPickerSlot,
    config: &NativeMenuConfig,
) -> Vec<NativeMenuItem> {
    let root = slot.key_root();
    let entry = |label: String, key: String, action: NativeMenuAction| {
        action_item(
            label,
            format!("{root}.{key}"),
            slot.action(Some(Box::new(action))),
        )
    };
    let effect = |label: &str, key: String, action: PlatformAction| {
        let label = action.mapping_label().unwrap_or_else(|| label.into());
        entry(label, key, NativeMenuAction::PlatformEffect(action))
    };
    let instruments = || config.instrument_labels.iter().enumerate();
    let layers = 0..config.layer_labels.len();
    vec![
        group(
            "Sample Assign",
            instruments()
                .map(|(instrument, label)| {
                    let assign = PlatformAction::SampleAssign {
                        instrument_slot: instrument,
                        sample_slot: 0,
                    };
                    effect(label, format!("sample.{instrument}"), assign)
                })
                .collect(),
        ),
        group(
            "Drum Assign",
            instruments()
                .map(|(instrument, _)| {
                    let voices = (0..DRUM_SOUNDS.len()).map(|voice| {
                        let assign = PlatformAction::DrumAssign {
                            slot: instrument,
                            voice,
                        };
                        effect("", format!("drum_assign.{instrument}.{voice}"), assign)
                    });
                    group(format!("I{}", instrument + 1), voices.collect())
                })
                .collect(),
        ),
        group(
            "MIDI Drum Assign",
            instruments()
                .map(|(instrument, _)| {
                    let assign = PlatformAction::MidiDrumAssign(instrument);
                    effect("", format!("midi_drum_assign.{instrument}"), assign)
                })
                .collect(),
        ),
        group(
            "Actions",
            vec![effect(
                "Assign FX",
                "fx_map".into(),
                PlatformAction::PlayFxMap,
            )],
        ),
        group(
            "Drum Preview",
            instruments()
                .map(|(instrument, _)| {
                    let voices = (0..DRUM_SOUNDS.len()).map(|voice| {
                        let preview = PlatformAction::DrumPreview {
                            slot: instrument,
                            voice,
                        };
                        effect("", format!("drum_preview.{instrument}.{voice}"), preview)
                    });
                    group(format!("I{}", instrument + 1), voices.collect())
                })
                .collect(),
        ),
        group(
            "CC Learn",
            (0..config.midi_cc_mappings.len())
                .map(|cc| {
                    effect(
                        "",
                        format!("cc_learn.{cc}"),
                        PlatformAction::MidiCcLearn(cc),
                    )
                })
                .collect(),
        ),
        group(
            "Trigger Prob.",
            layers
                .clone()
                .map(|layer| {
                    let assign = PlatformAction::TriggerProbabilityAssign(layer);
                    effect("", format!("prob_assign.{layer}"), assign)
                })
                .collect(),
        ),
        group(
            "Delay Stamps",
            layers
                .clone()
                .map(|layer| {
                    let assign = PlatformAction::DelayStampAssign(layer);
                    effect("", format!("delay_assign.{layer}"), assign)
                })
                .collect(),
        ),
        group(
            "Note Mapping",
            layers
                .clone()
                .map(|layer| {
                    let assign = PlatformAction::NoteStampAssign(layer);
                    effect("", format!("note_assign.{layer}"), assign)
                })
                .collect(),
        ),
        group(
            "Arp Pattern",
            layers
                .clone()
                .map(|layer| {
                    let assign = PlatformAction::ArpPatternAssign(layer);
                    effect("", format!("arp_assign.{layer}"), assign)
                })
                .collect(),
        ),
        group(
            "Launch",
            LaunchAction::ALL
                .into_iter()
                .map(|action| {
                    let rows = layers.clone().map(|layer| {
                        let key = format!("launch.{}.{layer}", action.wire_name());
                        effect("", key, PlatformAction::Launch(action, layer))
                    });
                    group(action.label(), rows.collect())
                })
                .collect(),
        ),
        group(
            "Recording",
            vec![
                effect(
                    "Rec Audio",
                    "rec_audio".into(),
                    PlatformAction::RecordingStartAudio,
                ),
                effect(
                    "Rec A+V",
                    "rec_audio_oled".into(),
                    PlatformAction::RecordingStartAudioOled,
                ),
                effect("Stop", "rec_stop".into(), PlatformAction::RecordingStop),
            ],
        ),
    ]
}
