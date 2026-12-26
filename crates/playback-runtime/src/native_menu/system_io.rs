use super::{
    action_item, bool_item, enum_item, enum_item_from_strings, group, number_item, selected_index,
    NativeMenuAction, NativeMenuConfig, NativeMenuItem, PlatformAction,
};
use crate::native_runner::system_scalars::MASTER_VOLUME_PCT;
use crate::native_runner::{MidiSendInstruments, UsbDataRole};
use realtime_engine::synth::VoiceStealingMode;

pub(super) const MIDI_HOST_LABEL: &str = "MIDI Host";
pub(super) const USB_MIDI_KEY: &str = "usb.midiOutEnabled";

pub(super) fn audio_group(config: &NativeMenuConfig, host_role: bool) -> NativeMenuItem {
    let mut children = vec![number_item(
        "Master Vol",
        "masterVolume",
        i32::from(config.master_volume),
        MASTER_VOLUME_PCT.0,
        MASTER_VOLUME_PCT.1,
        1,
    )];
    if !config.board {
        children.push(audio_out_group(&config.audio_out));
    }
    if config.board {
        if !host_role {
            children.push(usb_audio_item(config.audio_outputs.usb()));
        }
        children.push(bool_item(
            "HDMI Audio",
            "audioOutputs.hdmi",
            config.audio_outputs.hdmi(),
        ));
    }
    if config.audio_optimization_capacity_available {
        children.push(enum_item(
            "Perf. Mode",
            "sound.optimizeFor",
            vec!["latency", "capacity"],
            selected_index(
                &["latency", "capacity"],
                match config.audio_optimization {
                    crate::native_runner::AudioOptimization::Latency => "latency",
                    crate::native_runner::AudioOptimization::Capacity => "capacity",
                },
            ),
        ));
    }
    let cpu_guard_modes = VoiceStealingMode::ALL.map(VoiceStealingMode::wire_name);
    children.push(enum_item(
        "CPU Guard",
        "sound.voiceStealingMode",
        cpu_guard_modes.to_vec(),
        selected_index(&cpu_guard_modes, config.voice_stealing_mode.wire_name()),
    ));
    let engine_children = vec![
        enum_item(
            "CPU Warn",
            "dsp.workerWarningThreshold",
            vec!["70", "75", "80", "85", "90", "95"],
            selected_index(
                &["70", "75", "80", "85", "90", "95"],
                config.dsp_config.worker_warning_threshold.id(),
            ),
        ),
        enum_item(
            "Bus Idle",
            "dsp.busIdleThreshold",
            vec!["exact", "-140", "-120", "-100", "-80"],
            selected_index(
                &["exact", "-140", "-120", "-100", "-80"],
                config.dsp_config.bus_idle_threshold.id(),
            ),
        ),
    ];
    children.push(group("Engine", engine_children));
    group("Audio", children)
}

pub(super) fn midi_group(
    config: &NativeMenuConfig,
    sync_index: usize,
    host_role: bool,
) -> NativeMenuItem {
    let mut children = vec![
        bool_item("MIDI Active", "midiEnabled", config.midi_active),
        enum_item(
            "Send MIDI",
            "midi.sendInstruments",
            MidiSendInstruments::ALL
                .map(MidiSendInstruments::wire_name)
                .to_vec(),
            selected_index(
                &MidiSendInstruments::ALL.map(MidiSendInstruments::wire_name),
                config.midi_send_instruments.wire_name(),
            ),
        ),
        bool_item("Notes In", "midi.notesIn", config.midi_notes_in),
        bool_item("Notes Thru", "midi.notesThru", config.midi_notes_thru),
        bool_item(
            "In Transp.",
            "midi.notesInTranspose",
            config.midi_notes_in_transpose,
        ),
    ];
    if !config.usb_data_role_available || host_role {
        children.push(midi_host_group(&config.midi_outputs, &config.midi_inputs));
    }
    if config.board && !host_role {
        children.push(usb_midi_item(config.usb_midi_out_enabled));
    }
    children.push(group(
        "Sync / Clock",
        vec![
            enum_item_from_strings(
                "Sync",
                "midiSyncMode",
                vec!["internal".into(), "external".into()],
                sync_index,
            ),
            bool_item(
                "Clock Out",
                "midi.clockOutEnabled",
                config.midi_clock_out_enabled,
            ),
            bool_item(
                "Follow S/S",
                "midi.respondToStartStop",
                config.midi_respond_to_start_stop,
            ),
        ],
    ));
    group("MIDI", children)
}

/// The outputs by name, the one the sound plays on marked; `System Default` when it is none of
/// them.
pub(super) fn audio_out_group(outputs: &[(String, String, bool)]) -> NativeMenuItem {
    let mut out = midi_ports_group("Audio Out", PlatformAction::AudioOutput, outputs);
    let system_default = &mut out.children[0];
    system_default.label = "System Default".into();
    if !outputs.iter().any(|(_, _, playing)| *playing) {
        system_default.pick = super::NativeMenuPick::Active;
    }
    out
}

pub(super) fn usb_audio_item(enabled: bool) -> NativeMenuItem {
    bool_item("USB Audio", "audioOutputs.usb", enabled)
}

pub(super) fn midi_host_group(
    outputs: &[(String, String, bool)],
    inputs: &[(String, String, bool)],
) -> NativeMenuItem {
    group(
        MIDI_HOST_LABEL,
        vec![
            midi_ports_group("MIDI Out", PlatformAction::MidiOutput, outputs),
            midi_ports_group("MIDI In", PlatformAction::MidiInput, inputs),
        ],
    )
}

pub(super) fn usb_midi_item(usb_midi_out_enabled: bool) -> NativeMenuItem {
    bool_item("USB MIDI", USB_MIDI_KEY, usb_midi_out_enabled)
}

pub(super) fn midi_ports_group(
    label: &str,
    action: fn(Option<String>) -> PlatformAction,
    ports: &[(String, String, bool)],
) -> NativeMenuItem {
    let key_prefix = midi_ports_key_prefix(action);
    let mut children = vec![action_item(
        "Disconnect",
        format!("{key_prefix}.none"),
        NativeMenuAction::PlatformEffect(action(None)),
    )];
    children.extend(ports.iter().map(|(id, name, picked)| {
        let mut item = action_item(
            name.clone(),
            format!("{key_prefix}.{id}"),
            NativeMenuAction::PlatformEffect(action(Some(id.clone()))),
        );
        if *picked {
            item.pick = super::NativeMenuPick::Active;
        }
        item
    }));
    group(label, children)
}

/// The row key prefix of a port list, the action's wire family (`midi.output`, `midi.input`).
pub(super) fn midi_ports_key_prefix(action: fn(Option<String>) -> PlatformAction) -> String {
    action(None).as_wire().trim_end_matches(':').to_owned()
}

pub(super) fn usb_data_role_item(config: &NativeMenuConfig) -> NativeMenuItem {
    enum_item_from_strings(
        "USB Role",
        "usb.dataRole",
        vec!["Gadget".into(), "Host".into()],
        usize::from(config.usb_data_role == UsbDataRole::Host),
    )
}

pub(super) fn sd_card_2_group(host_role: bool) -> NativeMenuItem {
    let mut children = Vec::new();
    if !host_role {
        children.push(sd_transfer_start_item());
    }
    children.push(action_item(
        "Stop Transfer",
        "usb.sdTransferStop",
        NativeMenuAction::PlatformEffect(PlatformAction::UsbSdTransferStop),
    ));
    group("SD Card 2", children)
}

pub(super) fn sd_transfer_start_item() -> NativeMenuItem {
    action_item(
        "Start Transfer",
        "usb.sdTransferStart",
        NativeMenuAction::PlatformEffect(PlatformAction::UsbSdTransferStart),
    )
}

pub(super) fn hdmi_video_group(config: &NativeMenuConfig) -> NativeMenuItem {
    let mode_values = crate::NativeHdmiMode::ALL.map(crate::NativeHdmiMode::wire_name);
    let mut children = vec![enum_item(
        "Mode",
        "hdmi.mode",
        vec![
            "terminal",
            "live-grid",
            "plain-grid",
            "active-behavior",
            "cycle-behaviors",
        ],
        selected_index(&mode_values, config.hdmi_mode.wire_name()),
    )];
    if config.hdmi_mode == crate::NativeHdmiMode::CycleBehaviors {
        children.push(hdmi_cycle_measures_item(config.hdmi_cycle_measures));
    }
    children.push(bool_item(
        "Grid Lines",
        "hdmi.showGridlines",
        config.hdmi_show_gridlines,
    ));
    group("HDMI Video", children)
}

pub(super) fn hdmi_cycle_measures_item(measures: u8) -> NativeMenuItem {
    number_item(
        "Bars per Cycle",
        "hdmi.cycleMeasures",
        i32::from(measures),
        1,
        64,
        1,
    )
}
