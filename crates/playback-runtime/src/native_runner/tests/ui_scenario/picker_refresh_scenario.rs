//! The shared parameter picker after I2 becomes a MIDI Drum: every picker shows the new type's
//! targets and none of the old Synth's (an LFO, which takes only numeric targets, none), a pick
//! binds the new key, and a patch load while a picker is open refreshes it.
use super::device_driver::DeviceDriver;
use super::visible_menu_driver::VisibleMenuDriver;
use crate::protocol::RuntimeStoreResult;

const FADER_TARGET: &[&str] = &["Play", "Faders", "Fader 1", "Target"];
const CC_TARGET: &[&str] = &["Link", "Mappings", "MIDI CC In", "CC1", "Target"];
const LFO_TARGET: &[&str] = &["Link", "Mappings", "LFOs", "LFO1", "Target"];
const AUX_TARGET: &[&str] = &["Link", "Mappings", "Aux Mappings", "Aux 1", "Turn"];
const SYNTH_ROWS: [&str; 3] = ["Note Mode", "Synth", "Mixer"];

/// Backs out of any page; once at root a Back toggles the performance view, which shows the
/// tempo in its header, so a last Back closes it.
fn open_from_root(device: &mut DeviceDriver, path: &[&str]) {
    for _ in 0..10 {
        device.press_button("back");
    }
    if device.snapshot()["display"]["titleRight"].as_str() != Some("") {
        device.press_button("back");
    }
    let mut menu = VisibleMenuDriver::new(device);
    for label in path {
        menu.open_group(label);
    }
}

fn picker_shape(device: &mut DeviceDriver, picker: &[&str]) -> Vec<String> {
    open_from_root(device, &[picker, &["Shape"]].concat());
    device.menu_labels()
}

/// Checks `picker` keeps I2 in its slot between I1 and the FX groups, then opens it and checks it
/// lists only the MIDI Drum's `Type` and its own group (Enabled, Channel, Gate).
fn open_midi_drum_targets(device: &mut DeviceDriver, picker: &[&str]) {
    let shape = picker_shape(device, picker);
    assert_eq!(shape[..2], ["I1: Synth", "I2: MIDI Drum"], "{picker:?}");
    assert_eq!(
        shape[shape.len() - 2..],
        ["FX Buses", "Global FX"],
        "{picker:?}"
    );
    open_from_root(device, &[picker, &["Shape", "I2"]].concat());
    let rows = device.menu_labels();
    assert_eq!(
        rows,
        vec!["Type", "MIDI Drum"],
        "{picker:?} offers {rows:?}"
    );
}

pub(super) fn run() {
    let mut device = DeviceDriver::new();
    let synth_patch = device.patch_payload();
    open_from_root(&mut device, &["Shape", "I2"]);
    VisibleMenuDriver::new(&mut device).edit_enum_to("Type", "MIDI Drum");

    open_midi_drum_targets(&mut device, CC_TARGET);
    open_midi_drum_targets(&mut device, FADER_TARGET);
    VisibleMenuDriver::new(&mut device).activate_action("Type");
    assert_eq!(
        device.config_payload()["runtimeConfig"]["faders"]["sliders"][0]["target"]["key"],
        "instruments.1.type"
    );
    let lfo = picker_shape(&mut device, LFO_TARGET);
    assert!(
        lfo.contains(&"I1: Synth".to_string()) && !lfo.iter().any(|row| row.starts_with("I2")),
        "a MIDI Drum has no numeric live target for an LFO: {lfo:?}"
    );

    open_from_root(&mut device, &[FADER_TARGET, &["Shape", "I2"]].concat());
    device.send_store_result(RuntimeStoreResult::LoadPresetResult {
        name: "Synth again".into(),
        payload: Some(synth_patch),
    });
    assert_eq!(
        device.snapshot()["display"]["title"],
        "../F1/Target/S/I2: Synth"
    );
    let rows = device.menu_labels();
    assert!(
        SYNTH_ROWS.iter().all(|row| rows.contains(&row.to_string())),
        "the open picker refreshes to the loaded Synth: {rows:?}"
    );
}

/// The factory patch leaves L7 and L8 at `none`, with no Build targets. Once the Build menu
/// gives them and L1 new behaviors, every picker with Build targets offers the new behaviors'
/// parameters, and L1 no longer offers its old life's, without a Load System.
pub(super) fn run_behavior_change() {
    let mut device = DeviceDriver::new();
    let mut menu = VisibleMenuDriver::new(&mut device);
    menu.open_group("System");
    menu.open_group("Maintenance");
    menu.open_group_exact("Reset");
    menu.activate_action("Factory Patch");
    menu.confirm("Confirm Load");
    menu.settle_deferred_work();
    for (layer, behavior) in [("L7", "groove"), ("L8", "clave"), ("L1", "clave")] {
        open_from_root(&mut device, &["Build", layer, "Beh.", "[Rhythm]"]);
        VisibleMenuDriver::new(&mut device).activate_action(behavior);
    }
    for picker in [CC_TARGET, AUX_TARGET, FADER_TARGET] {
        open_from_root(&mut device, &[picker, &["Build"]].concat());
        let layers = device.menu_labels();
        assert!(
            ["L1: clave", "L7: groove", "L8: clave"]
                .iter()
                .all(|layer| layers.contains(&layer.to_string())),
            "{picker:?} misses a changed layer: {layers:?}"
        );
        open_from_root(&mut device, &[picker, &["Build", "L8"]].concat());
        let clave = device.menu_labels();
        open_from_root(&mut device, &[picker, &["Build", "L1"]].concat());
        assert_eq!(
            device.menu_labels(),
            clave,
            "{picker:?} L1 keeps its old targets"
        );
    }
}
