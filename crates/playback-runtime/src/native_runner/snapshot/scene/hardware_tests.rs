use super::super::super::{NativeConfirmDialog, NativeHelpPopup, NativeRuntimeErrorPresentation};
use super::*;
use crate::native_menu::NativeMenuAction;
use serde_json::{json, Value};

fn shipped_runner() -> NativeRunner {
    let payload: Value = crate::pi_default_config();
    let mut runner = NativeRunner::new(super::super::super::NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    runner
}

fn bytes(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_u64().unwrap() as u8)
        .collect()
}

fn active(value: &Value) -> Vec<bool> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_bool().unwrap())
        .collect()
}

fn verify_hardware(
    runner: &NativeRunner,
    metrics: OledPresentationMetrics,
    error: Option<OledRuntimeErrorMetadata>,
) -> NativeHardwarePresentation {
    let scene = runner.capture_presentation_scene(false).unwrap();
    let generation = scene.generation();
    fn assert_send<T: Send>() {}
    assert_send::<PresentationScene>();
    assert_send::<NativeHardwarePresentation>();
    let hardware = std::thread::spawn({
        let (metrics, error) = (metrics.clone(), error.clone());
        move || scene.into_hardware_presentation(metrics, error)
    })
    .join()
    .unwrap();
    let snapshot = runner.snapshot().unwrap();
    assert_eq!(hardware.generation, generation);
    let display = &hardware.oled.display;
    assert_eq!(snapshot["display"]["title"], display.title);
    assert_eq!(snapshot["display"]["lines"], json!(display.lines));
    assert_eq!(snapshot["display"]["rows"], json!(display.rows));
    assert_eq!(snapshot["display"]["off"], display.off);
    assert_eq!(snapshot["selectedRow"], json!(hardware.oled.selected_row));
    assert_eq!(hardware.oled.metrics, metrics);
    assert_eq!(hardware.oled.runtime_error, error);
    assert_eq!(hardware.leds.grid.rgb, bytes(&snapshot["leds"]["rgb"]));
    assert_eq!(
        hardware.leds.grid.active,
        active(&snapshot["leds"]["active"])
    );
    assert_eq!(
        hardware.leds.grid.width,
        snapshot["leds"]["width"].as_u64().unwrap() as usize
    );
    assert_eq!(
        hardware.leds.grid.height,
        snapshot["leds"]["height"].as_u64().unwrap() as usize
    );
    assert_eq!(
        hardware.leds.brightness,
        snapshot["settings"]["gridBrightness"]
    );
    assert_eq!(hardware.leds.dimmed, snapshot["settings"]["ledsDimmed"]);
    assert_eq!(hardware.leds.off, snapshot["display"]["off"]);
    assert_eq!(
        hardware.neo_key.brightness,
        snapshot["settings"]["buttonBrightness"]
    );
    for (key, color) in [
        ("back", hardware.neo_key.colors[0]),
        ("space", hardware.neo_key.colors[1]),
        ("shift", hardware.neo_key.colors[2]),
        ("fn", hardware.neo_key.colors[3]),
    ] {
        assert_eq!(color.to_vec(), bytes(&snapshot["neoKeyLeds"][key]));
    }
    assert_eq!(
        hardware.hdmi.mode.wire_name(),
        snapshot["hdmi"]["mode"].as_str().unwrap()
    );
    assert_eq!(
        hardware.hdmi.show_gridlines,
        snapshot["hdmi"]["showGridlines"]
    );
    assert_eq!(
        hardware.hdmi.cycle_measures,
        snapshot["hdmi"]["cycleMeasures"]
    );
    assert_eq!(
        hardware.hdmi.source_layer_index,
        snapshot["hdmi"]["sourceLayerIndex"]
    );
    assert_eq!(
        hardware.hdmi.source_behavior_id,
        snapshot["hdmi"]["sourceBehaviorId"]
    );
    assert_eq!(
        hardware.hdmi.grid.rgb,
        bytes(&snapshot["hdmi"]["grid"]["rgb"])
    );
    assert_eq!(
        hardware.hdmi.grid.active,
        active(&snapshot["hdmi"]["grid"]["active"])
    );
    hardware
}

#[test]
fn shipped_default_modes_preserve_native_pixels_and_source() {
    let mut runner = shipped_runner();
    for (name, mode) in [
        ("terminal", NativeHdmiMode::Terminal),
        ("live-grid", NativeHdmiMode::LiveGrid),
        ("plain-grid", NativeHdmiMode::PlainGrid),
        ("active-behavior", NativeHdmiMode::ActiveBehavior),
        ("cycle-behaviors", NativeHdmiMode::CycleBehaviors),
    ] {
        runner.display.hdmi.mode = crate::NativeHdmiMode::from_wire_name(name).unwrap();
        let hardware = verify_hardware(&runner, OledPresentationMetrics::default(), None);
        assert_eq!(hardware.hdmi.mode, mode);
        assert_eq!(hardware.leds.brightness, 20);
        assert_eq!(hardware.neo_key.brightness, 35);
        assert!(!hardware.leds.off);
        let alive =
            (super::super::super::GRID_HEIGHT - 1 - 1) * super::super::super::GRID_WIDTH + 2;
        assert_eq!(
            &hardware.leds.grid.rgb[alive * 3..alive * 3 + 3],
            &[255, 255, 0]
        );
        assert!(hardware.leds.grid.active[alive]);
        if matches!(
            mode,
            NativeHdmiMode::PlainGrid
                | NativeHdmiMode::ActiveBehavior
                | NativeHdmiMode::CycleBehaviors
        ) {
            assert_eq!(
                &hardware.hdmi.grid.rgb[alive * 3..alive * 3 + 3],
                &[255, 255, 0]
            );
            assert!(hardware.hdmi.grid.active[alive]);
            assert_eq!(hardware.hdmi.source_layer_index, 0);
            assert_eq!(hardware.hdmi.source_behavior_id, "life");
        }
        if mode == NativeHdmiMode::Terminal {
            assert!(hardware.hdmi.grid.rgb.iter().all(|byte| *byte == 0));
        }
    }
    runner.display.hdmi.mode = crate::NativeHdmiMode::CycleBehaviors;
    runner.transport.current_ppqn_pulse = 4 * 96;
    let cycled = verify_hardware(&runner, OledPresentationMetrics::default(), None);
    assert_eq!(cycled.hdmi.source_layer_index, 1);
    assert_eq!(cycled.hdmi.source_behavior_id, "sequencer");
    let sequencer_tile =
        (super::super::super::GRID_HEIGHT - 1 - 1) * super::super::super::GRID_WIDTH + 2;
    assert!(cycled.hdmi.grid.active[sequencer_tile]);
    assert_eq!(
        &cycled.hdmi.grid.rgb[sequencer_tile * 3..sequencer_tile * 3 + 3],
        &[255, 212, 71]
    );
    assert_ne!(
        &cycled.hdmi.grid.rgb[sequencer_tile * 3..sequencer_tile * 3 + 3],
        &[255, 255, 0]
    );
    runner.display.hdmi.mode = crate::NativeHdmiMode::ActiveBehavior;
    runner.display.hdmi.source_layer_index = 7;
    let empty_source = verify_hardware(&runner, OledPresentationMetrics::default(), None);
    assert_eq!(empty_source.hdmi.mode, NativeHdmiMode::ActiveBehavior);
    assert_eq!(empty_source.hdmi.source_behavior_id, "none");
    assert!(empty_source.hdmi.grid.rgb.iter().all(|value| *value == 0));
}

#[test]
fn scene_hdmi_mode_accessor_reads_all_fixed_modes_without_snapshot_conversion() {
    let mut runner = shipped_runner();
    let before_revision = runner.audio_revisions.revision;
    let modes = [
        ("terminal", NativeHdmiMode::Terminal),
        ("live-grid", NativeHdmiMode::LiveGrid),
        ("plain-grid", NativeHdmiMode::PlainGrid),
        ("active-behavior", NativeHdmiMode::ActiveBehavior),
        ("cycle-behaviors", NativeHdmiMode::CycleBehaviors),
    ];
    for (name, expected) in modes {
        runner.display.hdmi.mode = crate::NativeHdmiMode::from_wire_name(name).unwrap();
        let scene = runner.capture_presentation_scene(false).unwrap();
        let generation = scene.generation();
        assert_eq!(scene.hdmi_mode(), expected);
        assert_eq!(scene.generation(), generation);
        assert_eq!(runner.audio_revisions.revision, before_revision);
    }
}

#[test]
fn hardware_oled_off_and_error_leave_grid_and_hdmi_live() {
    let mut runner = shipped_runner();
    runner.display.hdmi.mode = crate::NativeHdmiMode::PlainGrid;
    let awake = verify_hardware(&runner, OledPresentationMetrics::default(), None);
    let metadata = OledRuntimeErrorMetadata {
        domain: Some(crate::RuntimeErrorDomain::Runtime),
        code: Some(crate::RuntimeErrorCode::OperationFailed),
        operation: Some(crate::RuntimeOperation::RuntimeDispatch),
        message: Some("Keep playing".into()),
        preset_name: None,
    };
    runner.display.help_popup = Some(NativeHelpPopup {
        title: "Help".into(),
        lines: vec!["Open menu".into()],
        caps: Vec::new(),
        scroll: 0,
    });
    runner.display.confirm_dialog = Some(NativeConfirmDialog {
        title: "Confirm".into(),
        lines: vec!["Proceed?".into()],
        options: vec!["Cancel".into(), "Confirm".into()],
        cursor: 1,
        action: NativeMenuAction::NavigateBack,
        cancel_toast: None,
        confirm_before_execute: false,
    });
    runner.display.runtime_error_presentation = Some(NativeRuntimeErrorPresentation {
        title: "Fault".into(),
        lines: vec!["Keep playing".into()],
    });
    let priority = verify_hardware(
        &runner,
        OledPresentationMetrics::default(),
        Some(metadata.clone()),
    );
    assert_eq!(priority.oled.display.title, "Fault");
    assert_eq!(priority.oled.runtime_error, Some(metadata.clone()));
    runner.display.runtime_error_presentation = None;
    runner.display.confirm_dialog = None;
    runner.display.help_popup = None;
    runner.display.oled_mode = NativeOledMode::Off;
    let off = verify_hardware(
        &runner,
        OledPresentationMetrics::from_status(Some(0.9), true),
        Some(metadata.clone()),
    );
    assert!(off.oled.display.off);
    assert!(off.leds.off);
    assert_eq!(off.oled.runtime_error, Some(metadata));
    assert_eq!(off.leds.grid.rgb, awake.leds.grid.rgb);
    assert_eq!(off.hdmi.grid.rgb, awake.hdmi.grid.rgb);
}
