use realtime_engine::synth::{fx_listens_to_source, MixerRoute};
use serde_json::Value;

use super::super::fx_timing_params::audio_params_for_fx;
use super::super::led_color::LedColor;
use super::super::{NativeRunner, BUS_COUNT, GLOBAL_FX_SLOT_COUNT, GRID_WIDTH, INSTRUMENT_COUNT};
use crate::protocol::RuntimeAudioCommand;

const BYPASS_ROW: usize = 5;
const FX_SOURCE_ROW: usize = 7;
const BUS_SLOT_COUNT: usize = 3;

/// Live-only FX overrides from the Route page; the saved config never changes.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::native_runner) struct LiveFxOverrides {
    bus_bypassed: [bool; BUS_COUNT],
    global_bypassed: [bool; GLOBAL_FX_SLOT_COUNT],
}

impl LiveFxOverrides {
    pub(in crate::native_runner) fn is_empty(&self) -> bool {
        !self.bus_bypassed.contains(&true) && !self.global_bypassed.contains(&true)
    }
}

impl NativeRunner {
    pub(in crate::native_runner) fn handle_play_route_press(&mut self, x: usize, y: usize) {
        let x = x.min(GRID_WIDTH - 1);
        match y {
            0..=BUS_COUNT => self.set_route_from_grid(x, MixerRoute::ALL[y]),
            BYPASS_ROW if x < BUS_COUNT => self.toggle_bus_fx_bypass(x),
            BYPASS_ROW if x < BUS_COUNT + GLOBAL_FX_SLOT_COUNT => {
                self.toggle_global_fx_bypass(x - BUS_COUNT);
            }
            FX_SOURCE_ROW if self.instrument_has_audio(x) => self.set_fx_source(x),
            _ => {}
        }
    }

    pub(in crate::native_runner) fn apply_play_route_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        let fx_sources: Vec<Option<usize>> = self
            .bus_fx_sources()
            .into_iter()
            .map(|(_, source)| source)
            .collect();
        let shared_source = fx_sources
            .first()
            .copied()
            .flatten()
            .filter(|first| fx_sources.iter().all(|source| *source == Some(*first)));
        for x in 0..INSTRUMENT_COUNT.min(GRID_WIDTH) {
            let audio = self.instrument_has_audio(x);
            let route = self.instruments.get(x).map(|slot| slot.route);
            for (y, candidate) in MixerRoute::ALL.into_iter().enumerate() {
                let color = match (audio, route == Some(candidate)) {
                    (false, _) => LedColor::BLACK,
                    (true, true) => route_color(y),
                    (true, false) => route_color(y).dim(5),
                };
                self.set_display_led(leds, x, y, color);
            }
            let color = if shared_source == Some(x) {
                LedColor::RED
            } else if fx_sources.contains(&Some(x)) {
                LedColor::RED.dim(3)
            } else if audio {
                LedColor::RED.dim(8)
            } else {
                LedColor::BLACK
            };
            self.set_display_led(leds, x, FX_SOURCE_ROW, color);
            self.set_display_led(leds, x, FX_SOURCE_ROW - 1, LedColor::BLACK);
        }
        let overrides = &self.play_live.fx_overrides;
        for bus in 0..BUS_COUNT {
            let color = route_color(bus + 1);
            let lit = !overrides.bus_bypassed[bus];
            self.set_display_led(
                leds,
                bus,
                BYPASS_ROW,
                if lit { color } else { color.dim(6) },
            );
        }
        for slot in 0..GLOBAL_FX_SLOT_COUNT {
            let lit = !overrides.global_bypassed[slot];
            let color = if lit {
                LedColor::WHITE
            } else {
                LedColor::WHITE.dim(6)
            };
            self.set_display_led(leds, BUS_COUNT + slot, BYPASS_ROW, color);
        }
        for x in BUS_COUNT + GLOBAL_FX_SLOT_COUNT..GRID_WIDTH {
            self.set_display_led(leds, x, BYPASS_ROW, LedColor::BLACK);
        }
    }

    /// The one place the Route page's live overrides rewrite what the engine receives.
    pub(in crate::native_runner) fn live_fx_audio_command(
        &self,
        mut command: RuntimeAudioCommand,
    ) -> RuntimeAudioCommand {
        let overrides = &self.play_live.fx_overrides;
        if overrides.is_empty() {
            return command;
        }
        match &mut command {
            RuntimeAudioCommand::SetFxBusSlot {
                bus_index,
                fx_type,
                params,
                ..
            } if overrides.bus_bypassed.get(*bus_index) == Some(&true) => {
                *fx_type = "none".into();
                params.clear();
            }
            RuntimeAudioCommand::SetGlobalFxSlot {
                slot_index,
                fx_type,
                params,
                ..
            } if overrides.global_bypassed.get(*slot_index) == Some(&true) => {
                *fx_type = "none".into();
                params.clear();
            }
            RuntimeAudioCommand::SetAudioConfig { config, .. } => {
                self.override_mixer_payload(config);
            }
            _ => {}
        }
        command
    }

    /// Sends every bus and global FX slot again, through the override gate.
    pub(in crate::native_runner) fn resend_fx_slots(&mut self) {
        self.resend_fx_slots_matching(|_| true, |_| true);
    }

    /// Sends the bus slots of the buses and the global slots that match again, so a toggle
    /// restarts only the chains it changes.
    fn resend_fx_slots_matching(
        &mut self,
        bus_matches: impl Fn(usize) -> bool,
        global_slot_matches: impl Fn(usize) -> bool,
    ) {
        let mut commands = Vec::new();
        for (bus_index, bus) in self.fx_buses.iter().enumerate() {
            if !bus_matches(bus_index) {
                continue;
            }
            for slot_index in 0..BUS_SLOT_COUNT {
                let (fx_type, params) = bus.slot(slot_index).expect("three bus FX slots");
                commands.push(RuntimeAudioCommand::SetFxBusSlot {
                    bus_index,
                    slot_index,
                    generation: 0,
                    fx_type: fx_type.into(),
                    params: audio_params_for_fx(fx_type, params),
                });
            }
        }
        for (slot_index, fx_type) in self.global_fx_slots.iter().enumerate() {
            if !global_slot_matches(slot_index) {
                continue;
            }
            let params = self
                .global_fx_params
                .get(slot_index)
                .unwrap_or(&Value::Null);
            commands.push(RuntimeAudioCommand::SetGlobalFxSlot {
                slot_index,
                generation: 0,
                fx_type: fx_type.clone(),
                params: audio_params_for_fx(fx_type, params),
            });
        }
        for command in commands {
            self.queue_audio_command(command);
        }
        self.invalidate_lfo_audio_cache();
        if let Err(error) = self.process_modulation_step(true) {
            self.show_modulation_unavailable(&error);
        }
    }

    fn set_route_from_grid(&mut self, index: usize, route: MixerRoute) {
        let Some(route_name) = route.wire_name() else {
            return;
        };
        if !self.instrument_has_audio(index) {
            return;
        }
        if self.set_instrument_route(index, route) {
            self.menu
                .set_enum_value_for_key(&format!("instruments.{index}.mixer.route"), route_name);
            self.show_instruments_rows(&[index]);
        }
        let target = route
            .bus_index()
            .map_or_else(|| route_name.to_string(), |bus| format!("B{}", bus + 1));
        self.show_toast(format!("I{} {target}", index + 1));
    }

    fn toggle_bus_fx_bypass(&mut self, bus: usize) {
        let bypassed = &mut self.play_live.fx_overrides.bus_bypassed[bus];
        *bypassed = !*bypassed;
        let state = if *bypassed { "bypassed" } else { "on" };
        self.resend_fx_slots_matching(|index| index == bus, |_| false);
        self.show_toast(format!("B{} FX {state}", bus + 1));
    }

    fn toggle_global_fx_bypass(&mut self, slot: usize) {
        let bypassed = &mut self.play_live.fx_overrides.global_bypassed[slot];
        *bypassed = !*bypassed;
        let state = if *bypassed { "bypassed" } else { "on" };
        self.resend_fx_slots_matching(|_| false, |index| index == slot);
        self.show_toast(format!("G{} FX {state}", slot + 1));
    }

    /// Writes the instrument into the saved Source of every bus FX that listens to one, through the
    /// menu edit path.
    fn set_fx_source(&mut self, instrument: usize) {
        let sources = self.bus_fx_sources();
        if sources.is_empty() {
            self.show_toast("No FX with a Source");
            return;
        }
        let target = Some(instrument);
        if sources.iter().all(|(_, source)| *source == target) {
            return;
        }
        let source = format!("I{}", instrument + 1);
        for (key, _) in &sources {
            self.menu.set_enum_value_for_key(key, &source);
            if !self.dispatch_play_menu_key(key) {
                return;
            }
        }
        self.show_toast(fx_source_toast(&source, &sources));
    }

    /// The Source menu key of every bus FX that listens to one, with its instrument index when the
    /// source is one.
    fn bus_fx_sources(&self) -> Vec<(String, Option<usize>)> {
        let mut sources = Vec::new();
        for (bus_index, bus) in self.fx_buses.iter().enumerate() {
            for slot_index in 0..BUS_SLOT_COUNT {
                let (fx_type, params) = bus.slot(slot_index).expect("three bus FX slots");
                if !fx_listens_to_source(fx_type) {
                    continue;
                }
                let source = params.get("source").and_then(Value::as_str).unwrap_or("I1");
                sources.push((
                    format!(
                        "mixer.buses.{bus_index}.slot{}.{fx_type}.source",
                        slot_index + 1
                    ),
                    instrument_source_index(source),
                ));
            }
        }
        sources
    }

    /// Internal instruments have Mixer rows and a route; `none` and MIDI slots have neither.
    pub(in crate::native_runner) fn instrument_has_audio(&self, index: usize) -> bool {
        self.instruments
            .get(index)
            .is_some_and(|slot| slot.kind.sounds_internally())
    }

    fn override_mixer_payload(&self, config: &mut Value) {
        let overrides = &self.play_live.fx_overrides;
        let Some(mixer) = config.get_mut("mixer") else {
            return;
        };
        if let Some(buses) = mixer.get_mut("buses").and_then(Value::as_array_mut) {
            for (index, bus) in buses.iter_mut().enumerate() {
                for slot_index in 1..=BUS_SLOT_COUNT {
                    let Some(slot) = bus.get_mut(format!("slot{slot_index}")) else {
                        continue;
                    };
                    if overrides.bus_bypassed.get(index) == Some(&true) {
                        *slot = serde_json::json!({ "type": "none" });
                    }
                }
            }
        }
        if let Some(slots) = mixer
            .get_mut("master")
            .and_then(|master| master.get_mut("slots"))
            .and_then(Value::as_array_mut)
        {
            for (index, slot) in slots.iter_mut().enumerate() {
                if overrides.global_bypassed.get(index) == Some(&true) {
                    *slot = serde_json::json!({ "type": "none" });
                }
            }
        }
    }
}

fn route_color(row: usize) -> LedColor {
    match row {
        1 => LedColor::MAGENTA,
        2 => LedColor::BLUE,
        3 => LedColor::GREEN,
        4 => LedColor::YELLOW,
        _ => LedColor::WHITE,
    }
}

fn instrument_source_index(source: &str) -> Option<usize> {
    source
        .strip_prefix('I')?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)
}

/// Names what a source press moved: ducks as ducks, any other mix of FX that listen as FX.
fn fx_source_toast(source: &str, moved: &[(String, Option<usize>)]) -> String {
    let count = moved.len();
    if moved.iter().any(|(key, _)| !key.ends_with(".duck.source")) {
        return format!("FX source: {source} ({count} FX)");
    }
    let noun = if count == 1 { "duck" } else { "ducks" };
    format!("Duck source: {source} ({count} {noun})")
}
