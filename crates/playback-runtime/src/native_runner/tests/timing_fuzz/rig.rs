//! The runner under test and the model beside it. Every layer plays its own Synth, each tile its own
//! note, so what sounds says which layer stepped, when, and where its line stood.

use super::super::tempo_modulation::set_menu_enum;
use super::act::{Act, By, Edit, Scan};
use super::layer::Layer;
use super::model::Model;
use super::song::{Song, CLOCKS_APART};
use super::watchdog::Watchdog;
use super::world::{Pages, World};
use super::*;
use crate::native_menu::{NativeMenuAction, PlatformAction};
use crate::native_runner::binding_specs::press_action_payload;
use crate::native_runner::launch::LAUNCH_AT_KEY;
use crate::native_runner::sound_listening::SoundListening;
use crate::protocol::ClockArrival;
use crate::timing_units::note_unit_from_pulses;
use platform_core::DeviceInput;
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
    pub(super) heard: Vec<RunnerMessage>,
    /// When the script's clock is, and how far apart an external clock's pulses come.
    clock: Instant,
}

const LOOP: usize = 64;
const ALL_TILE: (usize, usize) = (GRID_WIDTH - 1, GRID_HEIGHT - 1);

const fn scan(on: bool, unit: u64, dir: ScanDirection, sections: usize) -> Scan {
    Scan {
        on,
        columns: true,
        unit,
        dir,
        sections,
        repeat: false,
    }
}

/// Each layer's behavior, its world, its scan and its Step Rate.
pub(super) type Band = [(&'static str, World, Scan, u64); LAYER_COUNT];

/// The band a random script starts with: scanned Sequencers of one and of four pages, a loop of 5 steps, a
/// Euclid, Raindrops every 7 steps, an unscanned Sequencer of three pages, an empty layer and a
/// Sequencer in two sections, out and back.
pub(super) fn band() -> Band {
    use ScanDirection::{Forward, PingPong};
    let pages = |size, advance| World::Pages(Pages::new(size, advance, (1, 1)));
    let off = scan(false, 6, Forward, 1);
    [
        ("sequencer", pages((1, 1), 0), scan(true, 12, Forward, 1), 6),
        ("sequencer", pages((2, 2), 3), scan(true, 8, Forward, 1), 12),
        ("looper", World::Loop { len: 5, at: 0 }, off, 12),
        ("euclid", World::Pattern { count: 0 }, off, 8),
        ("raindrops", World::Interval { len: 7, count: 0 }, off, 6),
        ("sequencer", pages((3, 1), 4), off, 12),
        ("none", World::Still, off, 12),
        (
            "sequencer",
            pages((1, 1), 0),
            scan(true, 6, PingPong, 2),
            12,
        ),
    ]
}

/// Whether a Sequencer's page `page` has `tile` lit: most tiles, others on each page.
fn lit(page: (usize, usize), tile: usize) -> bool {
    !(tile * 5 + tile / 8 + page.0 + 3 * page.1).is_multiple_of(4)
}

fn world_state(world: &World) -> (Value, Option<Value>) {
    match world {
        World::Pages(pages) => {
            let page = |x, y| (0..64).map(|tile| lit((x, y), tile)).collect::<Vec<_>>();
            let drawn = (1..=4).flat_map(|y| (1..=4).map(move |x| (x, y)));
            let drawn = drawn
                .map(|(x, y)| json!({ "x": x, "y": y, "tiles": page(x, y) }))
                .collect::<Vec<_>>();
            let config = json!({
                "pagesX": pages.size.0, "pagesY": pages.size.1, "advanceSteps": pages.advance,
            });
            let mut state = config.clone();
            state["width"] = json!(8);
            state["height"] = json!(8);
            state["tiles"] = json!(page(1, 1));
            state["pages"] = json!(drawn);
            (config, Some(state))
        }
        World::Loop { len, .. } => {
            let tap = |tile: usize, kind: &str| json!({ "tile": tile, "kind": kind });
            let steps = (0..LOOP)
                .map(|step| json!([tap((step + LOOP - 1) % LOOP, "release"), tap(step, "press")]))
                .collect::<Vec<_>>();
            let config = json!({ "mode": "play", "lengthSteps": len });
            let state = json!({ "mode": "play", "lengthSteps": len, "steps": steps });
            (config, Some(state))
        }
        World::Interval { len, .. } => (json!({ "autoDropInterval": len }), None),
        _ => (Value::Null, None),
    }
}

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
            scan_every_lit_step(link);
            for row in [&mut link.activate, &mut link.stable, &mut link.deactivate] {
                row.slot = index;
            }
            link.scale = "chromatic".into();
            (link.lowest_note, link.highest_note, link.starting_note) = (0, 127, 36);
            (link.x.pitch_steps, link.y.pitch_steps) = (1, 8);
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
        self.heard = self.play(act)?;
        let runner = &self.runner;
        self.model.act(act, || match act {
            Act::Pick(layer, _) => world_of(runner, layer),
            _ => World::Still,
        });
        Ok(())
    }

    /// Makes `act` on the runner alone.
    fn play(&mut self, act: Act) -> Result<Vec<RunnerMessage>, String> {
        let runner = &mut self.runner;
        if !matches!(act, Act::Pulses(_)) {
            runner.catch_up_menu();
        }
        let sent = |message: HostMessage, runner: &mut NativeRunner| runner.send(message);
        match act {
            Act::Pulses(pulses) => return self.play_pulses(pulses),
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
            Act::Launch(layer, action, by) => return self.launch(layer, action, by),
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
            Act::PlayKey => return Ok(press(runner, "button_s")),
            Act::Stop => return sent(HostMessage::TransportStop, runner),
            Act::SingleStep => {
                held(runner, "button_fn", |runner| {
                    turn_main(runner, 1);
                });
            }
            Act::LoadPatch => {
                let patch = runner.patch_payload()?;
                runner.apply_patch_payload_preserving_device(patch)?;
            }
            Act::MidiStart => return sent(HostMessage::MidiRealtimeStart, runner),
            Act::MidiContinue => return sent(HostMessage::MidiRealtimeContinue, runner),
            Act::MidiStop => return sent(HostMessage::MidiRealtimeStop, runner),
            Act::Resync => held(runner, "button_shift", |runner| {
                press(runner, "button_s");
            }),
        }
        Ok(Vec::new())
    }

    fn launch(
        &mut self,
        layer: usize,
        action: LaunchAction,
        by: By,
    ) -> Result<Vec<RunnerMessage>, String> {
        let bound = NativeMenuAction::PlatformEffect(PlatformAction::Launch(action, layer));
        let column = LaunchAction::ALL.iter().position(|one| *one == action);
        let column = column.unwrap();
        let (column, shift) = match column {
            0..=5 => (column, false),
            _ => (column - 3, true),
        };
        let messages = match by {
            By::Tile | By::All => {
                self.with_all(by == By::All, |rig| {
                    rig.tap_page(PlayMode::Launch, column, layer, shift);
                });
                Vec::new()
            }
            By::Aux => {
                self.runner.aux_bindings[0] = Some(NativeAuxBinding {
                    turn_key: None,
                    press_action: Some(bound),
                });
                let click = json!({ "type": "encoder_press", "id": "aux1" });
                device_input(&mut self.runner, click)
            }
            By::Fader => {
                let (x, y) = ALL_TILE;
                let action = press_action_payload(Some(&bound));
                let tile = json!({ "x": x, "y": y, "type": "action", "action": action });
                let faders = json!({ "actionCols": 1, "tiles": [tile] });
                self.runner.faders.apply_tiles_payload(&faders);
                self.tap_page(PlayMode::Faders, x, y, false);
                Vec::new()
            }
        };
        Ok(messages)
    }

    /// Does `taps` while the All tile is down.
    fn with_all(&mut self, all: bool, taps: impl FnOnce(&mut Self)) {
        let (x, y) = ALL_TILE;
        let hold = |runner: &mut NativeRunner, kind: &str| {
            runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
            device_input(runner, json!({ "type": kind, "x": x, "y": y }));
        };
        if all {
            hold(&mut self.runner, "grid_press");
        }
        taps(self);
        if all {
            hold(&mut self.runner, "grid_release");
            self.runner.active_play_mode = ActivePlayMode::None;
        }
    }

    fn play_pulses(&mut self, pulses: u32) -> Result<Vec<RunnerMessage>, String> {
        if !self.model.song.external {
            return Ok(internal_pulses(&mut self.runner, pulses));
        }
        let at = self.clock + CLOCKS_APART;
        self.clock += CLOCKS_APART * pulses;
        self.runner.test_set_display_time(self.clock);
        self.runner.send(HostMessage::MidiRealtimeClock {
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

    fn tap_page(&mut self, page: PlayMode, column: usize, layer: usize, shift: bool) {
        let runner = &mut self.runner;
        runner.active_play_mode = ActivePlayMode::Page(page);
        match shift {
            true => held(runner, "button_shift", |runner| {
                grid_tap(runner, column, layer)
            }),
            false => grid_tap(runner, column, layer),
        }
        runner.active_play_mode = ActivePlayMode::None;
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

fn press(runner: &mut NativeRunner, button: &str) -> Vec<RunnerMessage> {
    let messages = device_input(runner, json!({ "type": button, "pressed": true }));
    device_input(runner, json!({ "type": button, "pressed": false }));
    messages
}

/// The world layer `layer` of the runner plays, with the settings it started with.
fn world_of(runner: &NativeRunner, layer: usize) -> World {
    use platform_core::NativeBehaviorState as State;
    match runner.layers[layer].engine.state() {
        State::Sequencer(state) => World::Pages(Pages::new(
            (state.pages_x, state.pages_y),
            state.advance_steps as u64,
            (state.page_x, state.page_y),
        )),
        State::Looper(state) => World::Loop {
            len: state.length_steps as u64,
            at: 0,
        },
        State::Raindrops(state) => World::Interval {
            len: state.auto_drop_interval as u64,
            count: 0,
        },
        State::Pattern(_) => World::Pattern { count: 0 },
        State::Keys(_) => World::Keys,
        State::Volumes(_) | State::Waveform(_) => World::Heard { changes: 0 },
        _ => World::Still,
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
