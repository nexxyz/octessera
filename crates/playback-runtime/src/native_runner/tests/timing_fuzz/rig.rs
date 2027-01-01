//! The runner under test and the model beside it, and how each act is made on the runner.

use super::super::tempo_modulation::set_menu_enum;
use super::act::{Act, By, Edit};
use super::band::{lit, world_of, world_state, Band};
use super::layer::Layer;
use super::model::Model;
use super::song::{Song, CLOCKS_APART};
use super::sound::{play_on_its_own_keys, Lanes};
use super::watchdog::Watchdog;
use super::world::World;
use super::*;
use crate::native_menu::{NativeMenuAction, PlatformAction};
use crate::native_runner::binding_specs::press_action_payload;
use crate::native_runner::launch::LAUNCH_AT_KEY;
use crate::native_runner::sound_listening::SoundListening;
use crate::protocol::ClockArrival;
use crate::timing_units::note_unit_from_pulses;
use platform_core::DeviceInput;
use std::collections::BTreeSet;
use std::time::Instant;

/// How the menu's settings are edited: from the menu, or by a binding, as an Aux, a fader, a CC and
/// XY do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Route {
    Menu,
    Binding,
}

pub(super) struct Rig {
    pub(super) runner: NativeRunner,
    pub(super) model: Model,
    pub(super) route: Route,
    /// All the runner sent during the last act.
    pub(super) heard: Vec<RunnerMessage>,
    /// What each layer's scan line read last, where it is known.
    pub(super) lanes: [Lanes; LAYER_COUNT],
    /// The keys down: the instrument and the note.
    pub(super) down: BTreeSet<(u8, u8)>,
    /// When the script's clock is, and how far apart an external clock's pulses come.
    clock: Instant,
}

const ALL_TILE: (usize, usize) = (GRID_WIDTH - 1, GRID_HEIGHT - 1);

impl Rig {
    pub(super) fn new(external: bool) -> Self {
        Self::with_band(external, band())
    }

    pub(super) fn with_band(external: bool, band: Band) -> Self {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.test_set_midi_enabled(true);
        runner.midi.respond_to_start_stop = true;
        if external {
            runner.transport.sync_source = SyncSource::External;
        }
        let mut layers = Vec::new();
        for (index, (id, world, playing, rate)) in band.into_iter().enumerate() {
            runner.select_layer_behavior(index, id).unwrap();
            let behavior = platform_core::get_native_behavior(id).unwrap();
            let (config, state) = world_state(&world);
            if !config.is_null() {
                runner
                    .replace_layer_engine_with_config(index, behavior, config.clone(), state)
                    .unwrap();
                runner.set_layer_behavior_config(index, config);
            }
            let link = &mut runner.layers[index].link;
            Edit::On(playing.on).put_in_link(link);
            Edit::Columns(true).put_in_link(link);
            Edit::Unit(playing.unit).put_in_link(link);
            Edit::Dir(playing.dir).put_in_link(link);
            Edit::Sections(playing.sections).put_in_link(link);
            play_on_its_own_keys(index, link);
            link.trigger_probability_mode = TriggerProbabilityMode::Full;
            runner.transport.layer_algorithm_step_pulses[index] = rate as u32;
            layers.push(Layer::new(id, world, playing, rate));
        }
        for instrument in &mut runner.instruments {
            instrument.kind = InstrumentType::Synth;
            instrument.note_behavior = NoteBehavior::Hold;
        }
        runner.refresh_all_layer_links();
        runner.rebuild_menu();
        runner.skip_startup_splash();
        // The press that wakes a sleeping screen does nothing else.
        runner.display.ui.screen_sleep_seconds = 0;
        runner.send(HostMessage::TransportStop).unwrap();
        runner.test_hold_autosave();
        Self {
            runner,
            model: Model {
                song: Song::new(external),
                layers,
                launch_at: LaunchAt::Bar,
                selected: 0,
                steps: Vec::new(),
                call_pulses: 0,
            },
            route: Route::Menu,
            heard: Vec::new(),
            lanes: [[None; GRID_WIDTH]; LAYER_COUNT],
            down: BTreeSet::new(),
            clock: Instant::now(),
        }
    }

    /// Makes `act` on the runner and in the model and compares them; an act no menu row or tile
    /// offers now does nothing.
    pub(super) fn act(&mut self, act: Act, watchdog: &Watchdog) -> Result<(), String> {
        if !self.model.offers(act) {
            return Ok(());
        }
        watchdog.call(act, || self.act_and_check(act))
    }

    fn act_and_check(&mut self, act: Act) -> Result<(), String> {
        self.make(act)?;
        self.check()
    }

    fn make(&mut self, act: Act) -> Result<(), String> {
        self.heard.clear();
        self.play(act)?;
        // What a menu turn ends goes out with its answer, which only `send` sees.
        self.runner
            .append_pending_transpose_note_offs(&mut self.heard);
        let runner = &self.runner;
        self.model.act(act, || match act {
            Act::Pick(layer, _) => world_of(runner, layer),
            _ => World::Still,
        });
        Ok(())
    }

    /// Makes `act` on the runner alone.
    fn play(&mut self, act: Act) -> Result<(), String> {
        if !matches!(act, Act::Pulses(_)) {
            self.runner.catch_up_menu();
        }
        let runner = &mut self.runner;
        match act {
            Act::Pulses(pulses) => self.play_pulses(pulses)?,
            Act::Rate(layer, rate) => {
                let key = if layer == runner.active_layer_index && self.route == Route::Menu {
                    "algorithmStep".to_string()
                } else {
                    format!("layers.{layer}.algorithmStep")
                };
                self.set(&key, json!(note_unit_from_pulses(rate as u32)));
            }
            Act::Scan(layer, edit) => {
                let (row, value) = edit.row();
                self.set(&format!("layers.{layer}.link.{row}"), value);
            }
            Act::LaunchAt(at) if self.route == Route::Menu => {
                self.set(LAUNCH_AT_KEY, json!(at.wire_name()));
            }
            Act::LaunchAt(at) => {
                let row = LaunchAt::ALL.iter().position(|one| *one == at);
                self.tap_page(PlayMode::Launch, GRID_WIDTH - 1, row.unwrap(), false);
            }
            Act::Launch(layer, action, by) => self.launch(layer, action, by),
            Act::DirTile(layer, back, all) => self.with_all(all, |rig| {
                rig.tap_page(PlayMode::Launch, 6, layer, back);
            }),
            Act::RateTile(layer, length, shift) => {
                let column = super::act::TILE_LENGTHS
                    .iter()
                    .position(|one| *one == length);
                self.tap_page(PlayMode::Rate, column.unwrap(), layer, shift);
            }
            Act::Pick(layer, behavior) => {
                runner.select_layer_behavior(layer, behavior)?;
                if runner.layers[layer].engine.behavior().hears().is_some() {
                    runner.sound_listening = SoundListening::scripted();
                }
                if behavior == "sequencer" {
                    self.draw(layer)?;
                }
            }
            Act::Restart(layer) => runner.restart_layer(layer)?,
            Act::Setting(layer, key, value) => {
                let behavior = runner.layers[layer].behavior_id.clone();
                self.set(
                    &format!("layers.{layer}.build.{behavior}.{key}"),
                    json!(value),
                );
            }
            Act::Prepare(layer, on) => {
                self.set(
                    &format!("layers.{layer}.build.sequencer.prepare"),
                    json!(on),
                );
            }
            Act::Select(layer) => runner.select_active_layer(layer)?,
            Act::Bpm(bpm) => self.set("transport.bpm", json!(bpm)),
            Act::Swing(a, b) => {
                self.set("transport.swingA", json!(a));
                self.set("transport.swingB", json!(b));
            }
            Act::Sync(external) => {
                let source = if external { "external" } else { "internal" };
                self.set("midiSyncMode", json!(source));
            }
            Act::PlayKey => self.hold("button_s", |_| {}),
            Act::Stop => self.send(HostMessage::TransportStop)?,
            Act::SingleStep => self.hold("button_fn", |rig| {
                rig.input(json!({ "type": "encoder_turn", "delta": 1, "id": "main" }));
            }),
            Act::LoadPatch => {
                let patch = runner.patch_payload()?;
                runner.apply_patch_payload_preserving_device(patch)?;
            }
            Act::MidiStart => self.send(HostMessage::MidiRealtimeStart)?,
            Act::MidiContinue => self.send(HostMessage::MidiRealtimeContinue)?,
            Act::MidiStop => self.send(HostMessage::MidiRealtimeStop)?,
            Act::Resync => self.hold("button_shift", |rig| rig.hold("button_s", |_| {})),
        }
        Ok(())
    }

    fn send(&mut self, message: HostMessage) -> Result<(), String> {
        self.heard.extend(self.runner.send(message)?);
        Ok(())
    }

    fn input(&mut self, input: Value) {
        self.heard.extend(device_input(&mut self.runner, input));
    }

    /// Does `action` while `button` is down.
    fn hold(&mut self, button: &str, action: impl FnOnce(&mut Self)) {
        self.input(json!({ "type": button, "pressed": true }));
        action(self);
        self.input(json!({ "type": button, "pressed": false }));
    }

    fn launch(&mut self, layer: usize, action: LaunchAction, by: By) {
        let bound = NativeMenuAction::PlatformEffect(PlatformAction::Launch(action, layer));
        let column = LaunchAction::ALL.iter().position(|one| *one == action);
        let column = column.unwrap();
        let (column, shift) = match column {
            0..=5 => (column, false),
            _ => (column - 3, true),
        };
        match by {
            By::Tile | By::All => self.with_all(by == By::All, |rig| {
                rig.tap_page(PlayMode::Launch, column, layer, shift);
            }),
            By::Aux => {
                self.runner.aux_bindings[0] = Some(NativeAuxBinding {
                    turn_key: None,
                    press_action: Some(bound),
                });
                self.input(json!({ "type": "encoder_press", "id": "aux1" }));
            }
            By::Fader => {
                let (x, y) = ALL_TILE;
                let action = press_action_payload(Some(&bound));
                let tile = json!({ "x": x, "y": y, "type": "action", "action": action });
                let faders = json!({ "actionCols": 1, "tiles": [tile] });
                self.runner.faders.apply_tiles_payload(&faders);
                self.tap_page(PlayMode::Faders, x, y, false);
            }
        }
    }

    /// Does `taps` while the All tile is down.
    fn with_all(&mut self, all: bool, taps: impl FnOnce(&mut Self)) {
        let hold = |rig: &mut Self, kind: &str| {
            let (x, y) = ALL_TILE;
            rig.runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
            rig.input(json!({ "type": kind, "x": x, "y": y }));
        };
        if all {
            hold(self, "grid_press");
        }
        taps(self);
        if all {
            hold(self, "grid_release");
            self.runner.active_play_mode = ActivePlayMode::None;
        }
    }

    fn play_pulses(&mut self, pulses: u32) -> Result<(), String> {
        if !self.model.song.external {
            return self.send(HostMessage::TransportPulseStep {
                pulses,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(false),
            });
        }
        let at = self.clock + CLOCKS_APART;
        self.clock += CLOCKS_APART * pulses;
        self.runner.test_set_display_time(self.clock);
        self.send(HostMessage::MidiRealtimeClock {
            pulses,
            arrival: Some(ClockArrival {
                at,
                apart: CLOCKS_APART,
            }),
        })
    }

    /// Sets the setting `key` by the rig's route.
    fn set(&mut self, key: &str, value: Value) {
        let runner = &mut self.runner;
        if self.route == Route::Binding && key.starts_with("layers.") {
            let mut settings = Default::default();
            runner.apply_param_binding_value(key, value.clone(), &mut settings);
            runner.show_value(key, &value);
            if key == format!("layers.{}.algorithmStep", runner.active_layer_index) {
                runner.show_value("algorithmStep", &value);
            }
            for (layer, settings) in settings {
                runner
                    .apply_layer_behavior_config_deltas_from_modulation(layer, &settings)
                    .unwrap();
            }
            runner.refresh_all_layer_links();
            return;
        }
        assert!(runner.menu.item_for_key(key).is_some(), "no row {key}");
        match value {
            Value::String(value) => set_menu_enum(runner, key, &value),
            Value::Bool(value) => {
                assert!(runner.menu.focus_item_key(key), "{key}");
                runner.menu.state.editing = true;
                runner.menu.set_bool_value_for_key(key, value);
                runner.apply_or_schedule_menu_key(key).unwrap();
                runner.menu.state.editing = false;
            }
            value => {
                let before = runner.menu.number_for_key(key);
                assert!(runner.menu.focus_item_key(key), "{key}");
                runner.menu.state.editing = true;
                let set = &mut runner.menu;
                set.set_number_value_for_key(key, value.as_i64().unwrap() as i32);
                if runner.menu.number_for_key(key) != before {
                    runner.apply_or_schedule_menu_key(key).unwrap();
                }
                runner.menu.state.editing = false;
            }
        }
    }

    fn tap_page(&mut self, page: PlayMode, x: usize, y: usize, shift: bool) {
        self.runner.active_play_mode = ActivePlayMode::Page(page);
        let tap = |rig: &mut Self| {
            rig.input(json!({ "type": "grid_press", "x": x, "y": y }));
            rig.input(json!({ "type": "grid_release", "x": x, "y": y }));
        };
        match shift {
            true => self.hold("button_shift", tap),
            false => tap(self),
        }
        self.runner.active_play_mode = ActivePlayMode::None;
    }

    /// Lights the tiles of the page in view of a fresh Sequencer.
    fn draw(&mut self, layer: usize) -> Result<(), String> {
        for tile in (0..64).filter(|tile| lit((1, 1), *tile)) {
            let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
            for input in [
                DeviceInput::GridPress { x, y },
                DeviceInput::GridRelease { x, y },
            ] {
                self.runner.layer_engine_input_result(layer, input, None)?;
            }
        }
        Ok(())
    }
}

impl Edit {
    /// The Link menu row of the edit and the value it takes.
    pub(super) fn row(self) -> (&'static str, Value) {
        match self {
            Self::On(on) => ("scanMode", json!(if on { "scanning" } else { "none" })),
            Self::Columns(columns) => ("scanAxis", json!(if columns { "columns" } else { "rows" })),
            Self::Unit(unit) => ("scanUnit", json!(note_unit_from_pulses(unit as u32))),
            Self::Dir(dir) => ("scanDirection", json!(dir.wire_name())),
            Self::Sections(sections) => ("scanSections", json!(sections.to_string())),
            Self::Repeat(repeat) => (
                "scanMapping",
                json!(if repeat { "repeat" } else { "continue" }),
            ),
        }
    }

    fn put_in_link(self, link: &mut NativeLinkLayer) {
        match self {
            Self::On(on) => {
                link.scan_mode = if on {
                    ScanMode::Scanning
                } else {
                    ScanMode::None
                }
            }
            Self::Columns(_) => link.scan_axis = ScanAxis::Columns,
            Self::Unit(unit) => link.scan_unit = note_unit_from_pulses(unit as u32).into(),
            Self::Dir(dir) => link.scan_direction = dir,
            Self::Sections(sections) => link.scan_sections = sections as u8,
            Self::Repeat(_) => {}
        }
    }
}
