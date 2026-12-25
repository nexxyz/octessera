//! Clear Loop on an overdubbing Looper whose On row and Live Inst are one Hold Sampler, with a
//! keyboard key for the replayed pad going down before the step that ends its sample.

use super::super::*;
use super::changes::{clear_stamps, full_intensity, set_x_binding};
use super::menu_edits::{
    menu_bool, menu_pick, menu_pick_value, menu_shown, number_if_shown, pick_value_if_shown,
    place_layer,
};
use super::setup::{KEYS_LAYERS, LOOPER};
use super::{Run, TILES};
use platform_core::DeviceInput;

/// The pad the Looper's tile plays, and the keyboard key for it on a Sampler.
const PAD: u8 = 0;
const PAD_NOTE: u8 = 36 + PAD;

/// The Looper's Link rows the phase sets beyond its slots, restored after it.
const LOOPER_ROWS: [&str; 16] = [
    "mapping.activate.action",
    "mapping.stable.action",
    "mapping.deactivate.action",
    "delayStamps.0.delay",
    "delayStamps.1.delay",
    "delayStamps.2.delay",
    "delayStamps.3.delay",
    "delayStamps.0.retriggerCount",
    "delayStamps.1.retriggerCount",
    "delayStamps.2.retriggerCount",
    "delayStamps.3.retriggerCount",
    "triggerProbabilityNoteOffs",
    "scanMode",
    "triggerProbabilityMode",
    "arp.mode",
    "pitch.mode",
];

/// The Looper's Build Step Rate row, put on a Rate page column so the page can resync it; the
/// selected layer's shows without its layer.
fn looper_rate_key(runner: &NativeRunner) -> String {
    match runner.active_layer_index {
        LOOPER => "algorithmStep".into(),
        _ => format!("layers.{LOOPER}.algorithmStep"),
    }
}

fn looper_key(row: &str) -> String {
    format!("layers.{LOOPER}.link.{row}")
}

/// The Looper's slots, Link rows, Step Rate, X bindings and mode, as a phase that changes them
/// found them.
pub(super) struct LooperSetup {
    slots: [(&'static str, usize); 4],
    rows: [Option<String>; LOOPER_ROWS.len()],
    rate: Option<String>,
    bindings: Vec<Option<NativeParamBinding>>,
    mode: Value,
}

/// A Looper action, as its bound click runs it.
pub(super) fn looper_action(action_type: &str) -> DeviceInput {
    DeviceInput::BehaviorAction(platform_core::BehaviorActionInput {
        action_type: action_type.into(),
    })
}

impl Run {
    /// The Looper records a press on the Sampler's first tile of the pad and plays it back; while
    /// the loop lights that tile, Clear Loop darkens it, its Off waiting for the step, and the
    /// keyboard key for the pad goes down before that step: once the step has passed, the
    /// replayed sample is no longer held. The Looper's Link, X bindings and mode go back to what
    /// they were after.
    pub(super) fn clear_loop_under_a_keyboard_key(&mut self, at: &str, step: usize) {
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            self.input(at, json!({ "type": "button_s", "pressed": true }));
        }
        let setup = self.loop_on_the_sampler(at);
        let tile = self.pad_tile();
        self.press(at, LOOPER, looper_action("setMode:overdub"));
        self.press(at, LOOPER, looper_action("clearLoop"));
        let looper_step = self.runner.step_pulses_for_layer(LOOPER);
        self.pulses_for(at, looper_step);
        self.lift_elsewhere(at, None, tile, step);
        self.lift_the_pad_elsewhere(at, step);
        let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
        self.press(at, LOOPER, DeviceInput::GridPress { x, y });
        self.looper_held = Some((x, y));
        self.pulses_for(at, 2 * looper_step);
        self.let_go_of_looper(at);
        let loop_pulses = 8 * looper_step;
        let mut waited = 0;
        while !self.replays(tile) {
            assert!(
                waited < 3 * loop_pulses,
                "{at}: the Looper never plays its tile {tile} back on the Sampler"
            );
            self.pulse(&format!("{at}{waited}"));
            waited += 1;
        }
        self.press(at, LOOPER, looper_action("clearLoop"));
        self.notes_in(at, LOOPER as u8, PAD_NOTE, 100);
        self.pulses_for(at, looper_step + 1);
        assert!(
            !self.replays(tile),
            "{at}: Clear Loop under the keyboard key for its pad leaves the Looper's replayed \
             sample of tile {tile} held"
        );
        self.notes_in(at, LOOPER as u8, PAD_NOTE, 0);
        self.pulses_for(at, looper_step);
        self.loop_back_home(at, setup);
    }

    /// The Looper's slots, Link rows, X bindings and mode go back to what `setup` kept of them.
    pub(super) fn loop_back_home(&mut self, at: &str, setup: LooperSetup) {
        let LooperSetup {
            slots,
            rows,
            rate,
            bindings,
            mode,
        } = setup;
        let runner = &mut self.runner;
        for (row, slot) in slots
            .into_iter()
            .filter(|(_, slot)| *slot < INSTRUMENT_COUNT)
        {
            menu_pick(runner, &looper_key(row), slot as u64 + 1);
        }
        for (row, shown) in LOOPER_ROWS.into_iter().zip(rows) {
            let (key, Some(shown)) = (looper_key(row), shown) else {
                continue;
            };
            match shown.as_str() {
                "true" | "false" => {
                    menu_bool(runner, &key, shown == "true");
                }
                number if row.ends_with("retriggerCount") => {
                    number_if_shown(runner, &key, number.parse().unwrap());
                }
                option => {
                    pick_value_if_shown(runner, &key, option);
                }
            }
        }
        if let Some(rate) = rate {
            menu_pick_value(runner, &looper_rate_key(runner), &rate);
        }
        for (slot, binding) in bindings.into_iter().enumerate() {
            set_x_binding(runner, LOOPER, slot, binding);
        }
        if let Some(mode) = mode.as_str() {
            self.press(at, LOOPER, looper_action(&format!("setMode:{mode}")));
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
    }

    /// The Looper's rows and Live Inst on the Hold Sampler of slot 3, each press on at once and
    /// its release a plain Off, mapped by scale, with nothing that moves, drops or delays them,
    /// and its Step Rate 1/8, a Rate page column. Returns what `loop_back_home` puts back.
    pub(super) fn loop_on_the_sampler(&mut self, at: &str) -> LooperSetup {
        let rate_key = looper_rate_key(&self.runner);
        let link = &self.runner.layers[LOOPER].link;
        let setup = LooperSetup {
            slots: [
                ("mapping.activate.slot", link.activate.slot),
                ("mapping.stable.slot", link.stable.slot),
                ("mapping.deactivate.slot", link.deactivate.slot),
                ("liveInst", link.live_slot),
            ],
            rows: LOOPER_ROWS.map(|row| menu_shown(&mut self.runner, &looper_key(row))),
            rate: menu_shown(&mut self.runner, &rate_key),
            bindings: self.runner.layers[LOOPER].param_mods.x.clone(),
            mode: self.runner.layers[LOOPER].behavior_config["mode"].clone(),
        };
        let runner = &mut self.runner;
        for slot in 0..2 {
            set_x_binding(runner, LOOPER, slot, None);
        }
        menu_pick_value(runner, &looper_rate_key(runner), "1/8");
        menu_pick_value(runner, "instruments.2.type", "sampler");
        menu_pick_value(runner, "instruments.2.noteBehavior", "hold");
        if runner.instrument_muted(2) {
            runner.toggle_instrument_mute(2);
        }
        place_layer(runner, LOOPER, 3);
        let prefix = format!("layers.{LOOPER}.link");
        menu_pick(runner, &format!("{prefix}.mapping.activate.action"), 1);
        menu_pick(runner, &format!("{prefix}.mapping.stable.action"), 0);
        menu_pick_value(
            runner,
            &format!("{prefix}.mapping.deactivate.action"),
            "note_off",
        );
        clear_stamps(runner, LOOPER);
        full_intensity(runner, LOOPER);
        menu_bool(
            runner,
            &format!("{prefix}.triggerProbabilityNoteOffs"),
            false,
        );
        for (field, value) in [
            ("scanMode", "none"),
            ("triggerProbabilityMode", "full"),
            ("arp.mode", "none"),
            ("pitch.mode", "scale"),
        ] {
            menu_pick_value(runner, &format!("{prefix}.{field}"), value);
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        setup
    }

    /// The tile the keyboard key for `PAD` records on: the Sampler's first tile stamped with it,
    /// stamping the last tile with it when none is.
    fn pad_tile(&mut self) -> usize {
        let pads = self.runner.pad_voices(2);
        if let Some(tile) = (0..TILES).find(|tile| pads[*tile] == Some(PAD)) {
            return tile;
        }
        let tile = TILES - 1;
        let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
        self.runner
            .handle_sample_assignment_grid_press(2, usize::from(PAD), x, y);
        tile
    }

    /// Lets go of every Keys layer's tile stamped with the pad on the Sampler: a press of
    /// one sample at one pitch on the Looper's step merges into one hit, the first in layer order
    /// winning, so a Keys layer holding it would take the replay's place on every pass.
    fn lift_the_pad_elsewhere(&mut self, at: &str, step: usize) {
        let pads = self.runner.pad_voices(2);
        for layer in 0..KEYS_LAYERS {
            for index in (0..TILES).filter(|index| pads[*index] == Some(PAD)) {
                if self.lit[layer][index] {
                    self.set_tile(at, layer, index, false, step);
                }
            }
        }
    }

    /// Whether the Sampler holds the sample the Looper plays back on `tile`.
    fn replays(&self, tile: usize) -> bool {
        self.runner
            .held_keys
            .keys_of(2)
            .into_iter()
            .any(|(_, sound, holds, origin, _, live)| {
                holds
                    && !live
                    && origin == (Some(LOOPER), u8::try_from(tile).ok())
                    && sound.pad_voice() == Some(PAD)
            })
    }

    fn pulses_for(&mut self, at: &str, pulses: u32) {
        for offset in 0..pulses {
            self.pulse(&format!("{at}{offset}"));
        }
    }
}
