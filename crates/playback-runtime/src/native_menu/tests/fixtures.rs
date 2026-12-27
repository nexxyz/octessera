use super::*;
use crate::native_runner::{
    ArpMode, ArpSpeed, ArpTiming, AudioOutputSet, ChangeAt, LaneCurve, NativeFxBus,
    NativeInstrumentSlot, NativeLinkArp, NativeLinkAxis, NativeLinkEvent, NativeLinkIntensity,
    NativeLinkLayer, NativeValueLane, ScanAxis, ScanDirection, ScanLanes, ScanMapping, ScanMode,
    TriggerProbabilityMode,
};
use platform_core::{RangeMode, TriggerAction};
use realtime_engine::synth::DspRuntimeConfig;
use std::sync::Arc;
use std::sync::LazyLock;

/// The runner state the fixture config borrows.
struct FixtureState {
    instruments: [NativeInstrumentSlot; 1],
    link_layer: NativeLinkLayer,
    fx_buses: Vec<NativeFxBus>,
    global_fx_slots: Vec<String>,
    global_fx_params: Vec<serde_json::Value>,
    sample_availability: [Vec<NativeSampleAvailability>; 1],
}

static FIXTURE_STATE: LazyLock<FixtureState> = LazyLock::new(|| FixtureState {
    instruments: [instrument(InstrumentType::Synth)],
    link_layer: link_layer(),
    fx_buses: vec![fx_bus(); FX_BUS_COUNT],
    global_fx_slots: vec!["none".into(); GLOBAL_FX_SLOT_COUNT],
    global_fx_params: vec![serde_json::json!({}); GLOBAL_FX_SLOT_COUNT],
    sample_availability: [vec![NativeSampleAvailability::Unknown; 8]],
});

/// The fixture's instrument slot, of type `kind`, with empty sound configs.
pub(crate) fn instrument(kind: InstrumentType) -> NativeInstrumentSlot {
    let mut slot = NativeInstrumentSlot::new(0);
    slot.kind = kind;
    slot.name = "synth".into();
    slot.note_off_cuts = true;
    for config in [
        Arc::make_mut(&mut slot.synth_config),
        Arc::make_mut(&mut slot.fm_config),
        Arc::make_mut(&mut slot.pluck_config),
        Arc::make_mut(&mut slot.drum_config),
        Arc::make_mut(&mut slot.sample_amp_env),
        Arc::make_mut(&mut slot.sample_filter),
        Arc::make_mut(&mut slot.sample_filter_env),
    ] {
        *config = serde_json::json!({});
    }
    slot
}

pub(crate) fn link_layer() -> NativeLinkLayer {
    let lane = |from, to| NativeValueLane {
        enabled: false,
        from,
        to,
        grid_offset: 0,
        curve: LaneCurve::Linear,
    };
    NativeLinkLayer {
        scan_mode: ScanMode::None,
        scan_axis: ScanAxis::Rows,
        scan_unit: "1/8".into(),
        scan_direction: ScanDirection::Forward,
        change_at: ChangeAt::Bar,
        scan_sections: 1,
        scan_mapping: ScanMapping::Continue,
        scan_lanes: ScanLanes::Poly,
        note_preview: true,
        live_slot: 0,
        activate: NativeLinkEvent {
            slot: 0,
            action: TriggerAction::NoteOn,
        },
        stable: NativeLinkEvent {
            slot: 0,
            action: TriggerAction::NoteOn,
        },
        deactivate: NativeLinkEvent {
            slot: 0,
            action: TriggerAction::NoteOn,
        },
        delay_stamps: Default::default(),
        delay_stamp_tiles: [0; 64],
        note_stamps: Default::default(),
        trigger_probability_mode: TriggerProbabilityMode::Full,
        trigger_probability_low_pct: 0,
        trigger_probability_high_pct: 100,
        always_note_off: true,
        seeded: false,
        lowest_note: 24,
        highest_note: 84,
        starting_note: 60,
        scale: "chromatic".into(),
        root: "C".into(),
        out_of_range: RangeMode::Wrap,
        x: NativeLinkAxis {
            pitch_steps: 1,
            velocity: lane(1, 127),
            filter_cutoff: lane(20, 127),
            filter_resonance: lane(10, 90),
            bend: lane(32, 96),
        },
        y: NativeLinkAxis {
            pitch_steps: 3,
            velocity: lane(1, 127),
            filter_cutoff: lane(20, 127),
            filter_resonance: lane(10, 90),
            bend: lane(32, 96),
        },
        intensity: NativeLinkIntensity::default(),
        arp: NativeLinkArp {
            mode: ArpMode::None,
            speed: ArpSpeed::default(),
            timing: ArpTiming::default(),
            gate_pct: 80,
            octave_spread: 0,
            pattern: Default::default(),
        },
    }
}

pub(crate) fn fx_bus() -> NativeFxBus {
    let mut bus = NativeFxBus {
        name: "Delay+Duck".into(),
        ..Default::default()
    };
    bus.slots[0].fx_type = "delay".into();
    bus.slots[0].params = serde_json::json!({
        "feedback": 0.35,
        "mixPct": 35,
        "spreadPct": 0,
        "timeMode": 0,
        "timeMs": 250,
        "timeNote": 5
    });
    bus.slots[1].fx_type = "duck".into();
    bus.slots[1].params = serde_json::json!({
        "amountPct": 60,
        "attackMs": 8,
        "releaseMs": 160,
        "source": "I2",
        "sourceTap": "pre",
        "threshold": 0.08
    });
    bus
}

fn select_behavior_item(id: &str) -> NativeMenuItem {
    NativeMenuItem {
        label: id.into(),
        breadcrumb: None,
        key: None,
        value: NativeMenuValue::Action(NativeMenuAction::SelectBehavior(id.into())),
        children: vec![],
        pick: NativeMenuPick::None,
    }
}

pub(crate) fn config() -> NativeMenuConfig<'static> {
    let state = &*FIXTURE_STATE;
    NativeMenuConfig {
        build_items: vec![
            NativeMenuItem {
                label: "Behavior: life".into(),
                breadcrumb: None,
                key: Some("behaviorId".into()),
                value: NativeMenuValue::Group,
                children: ["life", "brain", "none"].map(select_behavior_item).into(),
                pick: NativeMenuPick::Value,
            },
            NativeMenuItem {
                label: "Step Rate".into(),
                breadcrumb: None,
                key: Some("algorithmStep".into()),
                value: NativeMenuValue::Enum {
                    options: crate::timing_units::NOTE_UNIT_OPTIONS
                        .iter()
                        .copied()
                        .map(String::from)
                        .collect(),
                    selected: crate::timing_units::note_unit_selection_index(
                        crate::timing_units::DEFAULT_NOTE_UNIT,
                    ),
                },
                children: vec![],
                pick: NativeMenuPick::None,
            },
            NativeMenuItem {
                label: "Count".into(),
                breadcrumb: None,
                key: Some("layers.0.build.life.randomCellsPerTick".into()),
                value: NativeMenuValue::Number {
                    value: 12,
                    min: 0,
                    max: 20,
                    step: 1,
                    curve: Default::default(),
                },
                children: vec![],
                pick: NativeMenuPick::None,
            },
            NativeMenuItem {
                label: "Interval".into(),
                breadcrumb: None,
                key: Some("layers.0.build.life.randomTickInterval".into()),
                value: NativeMenuValue::Number {
                    value: 1,
                    min: 1,
                    max: 20,
                    step: 1,
                    curve: Default::default(),
                },
                children: vec![],
                pick: NativeMenuPick::None,
            },
            NativeMenuItem {
                label: "Spawn".into(),
                breadcrumb: None,
                key: Some("behavior.spawn".into()),
                value: NativeMenuValue::Action(NativeMenuAction::BehaviorAction(
                    "spawnRandom".into(),
                )),
                children: vec![],
                pick: NativeMenuPick::None,
            },
            NativeMenuItem {
                label: crate::native_menu::RESTART_LAYER_LABEL.into(),
                breadcrumb: None,
                key: Some("behavior.restart".into()),
                value: NativeMenuValue::Action(NativeMenuAction::RestartActiveLayer),
                children: vec![],
                pick: NativeMenuPick::None,
            },
        ],
        build_items_by_layer: vec![],
        random_seed: 1,
        behavior_target_items: behavior_target_items(),
        dsp_config: DspRuntimeConfig::default(),
        layer_labels: (0..LAYER_COUNT)
            .map(|index| format!("L{}: life", index + 1))
            .collect(),
        link_layers: vec![std::borrow::Cow::Borrowed(&state.link_layer); LAYER_COUNT],
        active_layer_index: 0,
        link_lfos: std::array::from_fn(|_| NativeLinkLfoConfig {
            enabled: false,
            target: None,
            period: "1/1".into(),
            depth_pct: 100,
        }),
        midi_cc_mappings: std::array::from_fn(|slot| NativeMidiCcConfig {
            cc: slot as u8 + 1,
            channel: 0,
            target: None,
        }),
        faders: NativeFadersConfig::default(),
        param_mods: vec![NativeParamModsConfig::default(); LAYER_COUNT],
        xy_x_binding: None,
        xy_y_binding: None,
        aux_auto_map_enabled: true,
        aux_priority: crate::native_runner::AuxPriority::Manual,
        aux_bindings: vec![NativeAuxBindingConfig::default(); AUX_ENCODER_COUNT],
        shift_aux_bindings: vec![NativeAuxBindingConfig::default(); AUX_ENCODER_COUNT],
        instrument_labels: vec!["I1: Synth".into()],
        instruments: &state.instruments,
        instrument_sample_availability: &state.sample_availability,
        instrument_drum_selected_voices: &[0],
        fx_buses: &state.fx_buses,
        global_fx_slots: &state.global_fx_slots,
        global_fx_params: &state.global_fx_params,
        sample_browser: None,
        sample_favourite_dirs: &[],
        sample_builtin_favourite_dirs: &[],
        master_volume: 100,
        voice_stealing_mode: realtime_engine::synth::VoiceStealingMode::AutoBalanced,
        auto_save_default: true,
        rolling_backups: true,
        aux_auto_hints: true,
        aux_manual_hints: true,
        ghost_tiles: false,
        numeric_display_mode: "bar".into(),
        main_font: "octessera".into(),
        small_font: "octessera".into(),
        home_visual: "scope".into(),
        perf_view_on_back: true,
        perf_view_at_boot: false,
        screen_sleep_seconds: 60,
        dim_timer_seconds: 60,
        grid_brightness: 20,
        display_brightness: 12,
        button_brightness: 35,
        midi_active: false,
        midi_clock_out_enabled: false,
        midi_respond_to_start_stop: true,
        midi_send_instruments: crate::native_runner::MidiSendInstruments::Midi,
        midi_notes_in: true,
        midi_notes_thru: false,
        midi_notes_in_transpose: false,
        audio_outputs: AudioOutputSet::default(),
        board: false,
        audio_optimization: crate::native_runner::AudioOptimization::Latency,
        audio_optimization_capacity_available: false,
        usb_data_role: crate::native_runner::UsbDataRole::Gadget,
        usb_data_role_available: false,
        midi_to_computer: false,
        hdmi_mode: crate::NativeHdmiMode::Terminal,
        hdmi_show_gridlines: false,
        hdmi_cycle_measures: 4,
        recording_max_minutes: 10,
        preset_names: vec![],
        preset_draft_name: "New Preset".into(),
        preset_rename_source: None,
        midi_outputs: vec![],
        audio_out: vec![],
        midi_inputs: vec![],
        bluetooth_enabled: false,
        wifi_enabled: true,
        bluetooth_audio: false,
        bluetooth_paired: vec![],
        bluetooth_found: vec![],
        bluetooth_searching: false,
        play_fx_type: "none".into(),
        play_fx_target: "master".into(),
        play_fx_params: serde_json::Map::new(),
        xy_release: "sample-hold".into(),
        xy_smoothing_ms: 80,
        bend_glide_ms: 80,
        launch_at: crate::native_runner::ChangeAt::Bar,
        xy_invert_x: false,
        xy_invert_y: false,
        bpm: 120,
        swing_a: 4,
        swing_b: 4,
        sync_source: SyncSource::Internal,
    }
}

pub(crate) fn behavior_target_items() -> Vec<Vec<NativeMenuItem>> {
    (0..LAYER_COUNT)
        .map(|layer_index| {
            vec![
                NativeMenuItem {
                    label: "Step Rate".into(),
                    breadcrumb: None,
                    key: Some(format!("layers.{layer_index}.algorithmStep")),
                    value: NativeMenuValue::Enum {
                        options: crate::timing_units::NOTE_UNIT_OPTIONS
                            .iter()
                            .copied()
                            .map(String::from)
                            .collect(),
                        selected: crate::timing_units::note_unit_selection_index(
                            crate::timing_units::DEFAULT_NOTE_UNIT,
                        ),
                    },
                    children: vec![],
                    pick: NativeMenuPick::None,
                },
                NativeMenuItem {
                    label: "Count".into(),
                    breadcrumb: None,
                    key: Some(format!(
                        "layers.{layer_index}.build.life.randomCellsPerTick"
                    )),
                    value: NativeMenuValue::Number {
                        value: 12,
                        min: 0,
                        max: 20,
                        step: 1,
                        curve: Default::default(),
                    },
                    children: vec![],
                    pick: NativeMenuPick::None,
                },
                NativeMenuItem {
                    label: "Interval".into(),
                    breadcrumb: None,
                    key: Some(format!(
                        "layers.{layer_index}.build.life.randomTickInterval"
                    )),
                    value: NativeMenuValue::Number {
                        value: 1,
                        min: 1,
                        max: 20,
                        step: 1,
                        curve: Default::default(),
                    },
                    children: vec![],
                    pick: NativeMenuPick::None,
                },
            ]
        })
        .collect()
}
