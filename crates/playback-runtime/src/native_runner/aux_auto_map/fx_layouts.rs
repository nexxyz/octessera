use super::super::aux_auto_map::{
    aux_auto_map, AuxAutoMap, AuxBindingSource, ResolvedAuxPress, ResolvedAuxSlot, ResolvedAuxTurn,
};
use super::super::play_fx::config::play_fx_hidden_timing_row;
use super::super::timing_rows::{timing_group, TimingSection};
use super::super::*;
use crate::native_menu::PlatformAction;

impl NativeRunner {
    pub(super) fn fx_slot_auto_map(&self, key: &str) -> Option<AuxAutoMap> {
        let (slot_type, base) = self.fx_slot_auto_map_context(key)?;
        let params = fx_default_params(slot_type);
        let has = |name: &str| params.get(name).is_some();
        let key_for = |name: &str| format!("{base}.{name}");
        Some(match slot_type {
            "reverb" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("decay").then(|| self.turn_slot(key_for("decay"), "Dec")),
                has("damp").then(|| self.turn_slot(key_for("damp"), "Damp")),
            ]),
            "delay" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("feedback").then(|| self.turn_slot(key_for("feedback"), "FB")),
                has("timeMs").then(|| {
                    self.turn_slot(key_for(self.fx_timing_row_shown(&base, "timeMs")), "Time")
                }),
                has("spreadPct").then(|| self.turn_slot(key_for("spreadPct"), "Spread")),
            ]),
            "tremolo" | "auto_pan" => aux_auto_map([
                has("rateHz").then(|| self.turn_slot(key_for("rateHz"), "Rate")),
                has("depthPct").then(|| self.turn_slot(key_for("depthPct"), "Depth")),
            ]),
            "vibrato" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("rateHz").then(|| self.turn_slot(key_for("rateHz"), "Rate")),
                has("depthMs").then(|| self.turn_slot(key_for("depthMs"), "Depth")),
                has("baseMs").then(|| self.turn_slot(key_for("baseMs"), "Base")),
                has("feedback").then(|| self.turn_slot(key_for("feedback"), "FB")),
            ]),
            "chorus" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("depthMs").then(|| self.turn_slot(key_for("depthMs"), "Depth")),
                has("rateHz").then(|| self.turn_slot(key_for("rateHz"), "Rate")),
                has("feedback").then(|| self.turn_slot(key_for("feedback"), "FB")),
                has("baseMs").then(|| self.turn_slot(key_for("baseMs"), "Base")),
            ]),
            "flanger" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("feedback").then(|| self.turn_slot(key_for("feedback"), "FB")),
                has("rateHz").then(|| self.turn_slot(key_for("rateHz"), "Rate")),
                has("depthMs").then(|| self.turn_slot(key_for("depthMs"), "Depth")),
                has("baseMs").then(|| self.turn_slot(key_for("baseMs"), "Base")),
            ]),
            "wah" | "filter_lfo" => aux_auto_map([
                has("rateHz").then(|| self.turn_slot(key_for("rateHz"), "Rate")),
                has("depthPct").then(|| self.turn_slot(key_for("depthPct"), "Depth")),
                has("centerHz").then(|| self.turn_slot(key_for("centerHz"), "Center")),
                has("q").then(|| self.turn_slot(key_for("q"), "Q")),
            ]),
            "duck" => aux_auto_map([
                has("amountPct").then(|| self.turn_slot(key_for("amountPct"), "Amt")),
                has("releaseMs").then(|| self.turn_slot(key_for("releaseMs"), "Rel")),
                has("threshold").then(|| self.turn_slot(key_for("threshold"), "Thresh")),
                has("attackMs").then(|| self.turn_slot(key_for("attackMs"), "Atk")),
            ]),
            "bitcrusher" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("bits").then(|| self.turn_slot(key_for("bits"), "Bits")),
                has("rateDiv").then(|| self.turn_slot(key_for("rateDiv"), "Down")),
            ]),
            "saturator" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("drive").then(|| self.turn_slot(key_for("drive"), "Drive")),
            ]),
            "distortion" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("drive").then(|| self.turn_slot(key_for("drive"), "Drive")),
                has("clip").then(|| self.turn_slot(key_for("clip"), "Clip")),
            ]),
            "glitch" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("chancePct").then(|| self.turn_slot(key_for("chancePct"), "Chance")),
                has("sliceMs").then(|| self.turn_slot(key_for("sliceMs"), "Slice")),
            ]),
            "compressor" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("thresholdDb").then(|| self.turn_slot(key_for("thresholdDb"), "Thresh")),
                has("ratio").then(|| self.turn_slot(key_for("ratio"), "Ratio")),
                has("makeupDb").then(|| self.turn_slot(key_for("makeupDb"), "Makeup")),
                has("attackMs").then(|| self.turn_slot(key_for("attackMs"), "Atk")),
                has("releaseMs").then(|| self.turn_slot(key_for("releaseMs"), "Rel")),
            ]),
            "eq" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("lowGainDb").then(|| self.turn_slot(key_for("lowGainDb"), "Low")),
                has("midGainDb").then(|| self.turn_slot(key_for("midGainDb"), "Mid")),
                has("highGainDb").then(|| self.turn_slot(key_for("highGainDb"), "High")),
                has("midFreqHz").then(|| self.turn_slot(key_for("midFreqHz"), "MidHz")),
                has("midQ").then(|| self.turn_slot(key_for("midQ"), "MidQ")),
            ]),
            "vinyl" => aux_auto_map([
                has("mixPct").then(|| self.turn_slot(key_for("mixPct"), "Mix")),
                has("cracklePct").then(|| self.turn_slot(key_for("cracklePct"), "Crackle")),
                has("warpDepthPct").then(|| self.turn_slot(key_for("warpDepthPct"), "Warp")),
                has("saturationPct").then(|| self.turn_slot(key_for("saturationPct"), "Sat")),
            ]),
            _ => AuxAutoMap::default(),
        })
    }

    /// The row a slot's timing Mode shows in place of the fixed row `fixed`, for the slot whose
    /// params live at `base`: the note row in Note mode, `fixed` otherwise.
    fn fx_timing_row_shown(&self, base: &str, fixed: &'static str) -> &'static str {
        let shown_key = format!("{base}.{fixed}");
        let Some(group) = base
            .rsplit_once('.')
            .and_then(|(_, kind)| timing_group(TimingSection::Fx, kind, fixed))
        else {
            return fixed;
        };
        match self.hidden_timing_item(&shown_key) {
            Some(_) => group
                .fixed
                .iter()
                .position(|row| *row == fixed)
                .and_then(|index| group.note.get(index))
                .copied()
                .unwrap_or(fixed),
            None => fixed,
        }
    }

    fn fx_slot_auto_map_context(&self, key: &str) -> Option<(&str, String)> {
        let layers = key.split('.').collect::<Vec<_>>();
        if layers.first() != Some(&"mixer") {
            return None;
        }
        if layers.get(1) == Some(&"buses") && layers.len() >= 6 {
            return self.fx_bus_slot_auto_map_context(&layers);
        }
        if layers.get(1) == Some(&"master") && layers.get(2) == Some(&"slots") && layers.len() >= 5
        {
            return self.global_fx_slot_auto_map_context(&layers);
        }
        None
    }

    fn fx_bus_slot_auto_map_context(&self, layers: &[&str]) -> Option<(&str, String)> {
        let bus_index = layers.get(2)?.parse::<usize>().ok()?;
        let slot_name = *layers.get(3)?;
        let slot = NativeFxBus::slot_index(slot_name.strip_prefix("slot")?)?;
        let (slot_type, _) = self.fx_buses.get(bus_index)?.slot(slot)?;
        Some((
            slot_type,
            format!("mixer.buses.{bus_index}.{slot_name}.{slot_type}"),
        ))
    }

    fn global_fx_slot_auto_map_context(&self, layers: &[&str]) -> Option<(&str, String)> {
        let slot_index = layers.get(3)?.parse::<usize>().ok()?;
        let slot_type = self.global_fx_slots.get(slot_index)?.as_str();
        Some((
            slot_type,
            format!("mixer.master.slots.{slot_index}.{slot_type}"),
        ))
    }

    /// Play FX: Aux 1 click always maps the selected effect onto the grid.
    pub(super) fn play_fx_auto_map(&self) -> AuxAutoMap {
        let fx_type = self.play_fx_selected.fx_type.as_str();
        let turn = |name: &str, label: &str| {
            Some(self.turn_slot(format!("play.fx.{fx_type}.{name}"), label))
        };
        let stored = |key: &str| self.play_fx_selected.params.get(key).copied();
        let shown = |fixed: &'static str, note: &'static str| {
            if play_fx_hidden_timing_row(fx_type, &stored, fixed) {
                note
            } else {
                fixed
            }
        };
        let mut slots = match fx_type {
            "stutter" => aux_auto_map([
                turn(shown("rateHz", "rateNote"), "Rate"),
                turn("depthPct", "Depth"),
            ]),
            "freeze" => aux_auto_map([turn("mixPct", "Mix"), turn("releaseMs", "Rel")]),
            "filter_sweep" => aux_auto_map([
                turn("cutoffPct", "Cutoff"),
                turn("resonancePct", "Res"),
                turn("sweepInMs", "In"),
                turn("sweepOutMs", "Out"),
            ]),
            "pitch_shift" => aux_auto_map([
                turn("mixPct", "Mix"),
                turn("semitones", "Semi"),
                turn("cents", "Cents"),
                turn("slideInMs", "In"),
                turn("slideOutMs", "Out"),
            ]),
            "tape_stop" => aux_auto_map([turn("stopMs", "Stop"), turn("startMs", "Start")]),
            "reverse" => aux_auto_map([turn("mixPct", "Mix"), turn("lengthMs", "Length")]),
            "trance_gate" => aux_auto_map([
                turn(shown("rateHz", "rateNote"), "Rate"),
                turn("depthPct", "Depth"),
                turn("smoothPct", "Smooth"),
            ]),
            "dub_throw" => aux_auto_map([
                turn("mixPct", "Mix"),
                turn(shown("delayMs", "delayNote"), "Time"),
                turn("feedbackPct", "FB"),
            ]),
            "wash" => aux_auto_map([
                turn("mixPct", "Mix"),
                turn("sizePct", "Size"),
                turn("releaseMs", "Rel"),
            ]),
            "hp_riser" => aux_auto_map([
                turn("cutoffPct", "Cutoff"),
                turn("resonancePct", "Res"),
                turn("sweepInMs", "In"),
                turn("sweepOutMs", "Out"),
            ]),
            "crush" => aux_auto_map([
                turn("mixPct", "Mix"),
                turn("bits", "Bits"),
                turn("rateDiv", "Down"),
            ]),
            _ => AuxAutoMap::default(),
        };
        let first = slots[0].take();
        slots[0] = Some(ResolvedAuxSlot {
            turn_source: if first.as_ref().is_some_and(|slot| slot.turn.is_some()) {
                AuxBindingSource::Auto
            } else {
                AuxBindingSource::None
            },
            turn: first.and_then(|slot| slot.turn),
            press: Some(ResolvedAuxPress {
                action: NativeMenuAction::PlatformEffect(PlatformAction::PlayFxMap),
                label: "Assign FX".into(),
            }),
            press_source: AuxBindingSource::Auto,
        });
        slots
    }

    pub(super) fn env_auto_map(&self, prefix: &str) -> AuxAutoMap {
        aux_auto_map([
            Some(self.turn_slot(format!("{prefix}.attackMs"), "Atk")),
            Some(self.turn_slot(format!("{prefix}.decayMs"), "Dec")),
            Some(self.turn_slot(format!("{prefix}.releaseMs"), "Rel")),
            Some(self.turn_slot(format!("{prefix}.sustainPct"), "Sus")),
        ])
    }

    pub(super) fn osc_auto_map(&self, prefix: &str) -> AuxAutoMap {
        aux_auto_map([
            Some(self.turn_slot(format!("{prefix}.waveform"), "Wave")),
            Some(self.turn_slot(format!("{prefix}.levelPct"), "Level")),
            Some(self.turn_slot(format!("{prefix}.detuneCents"), "Detune")),
            Some(self.turn_slot(format!("{prefix}.pulseWidthPct"), "PW")),
            Some(self.turn_slot(format!("{prefix}.octave"), "Octave")),
        ])
    }

    pub(super) fn turn_slot(&self, key: String, label: &str) -> ResolvedAuxSlot {
        ResolvedAuxSlot {
            turn: Some(ResolvedAuxTurn {
                key,
                label: label.into(),
            }),
            press: None,
            turn_source: AuxBindingSource::Auto,
            press_source: AuxBindingSource::None,
        }
    }

    pub(super) fn turn_press_slot(
        &self,
        key: String,
        turn_label: &str,
        action: NativeMenuAction,
        press_label: &str,
    ) -> ResolvedAuxSlot {
        ResolvedAuxSlot {
            turn: Some(ResolvedAuxTurn {
                key,
                label: turn_label.into(),
            }),
            press: Some(ResolvedAuxPress {
                action,
                label: press_label.into(),
            }),
            turn_source: AuxBindingSource::Auto,
            press_source: AuxBindingSource::Auto,
        }
    }

    pub(super) fn press_slot(&self, action: NativeMenuAction, label: &str) -> ResolvedAuxSlot {
        ResolvedAuxSlot {
            turn: None,
            press: Some(ResolvedAuxPress {
                action,
                label: label.into(),
            }),
            turn_source: AuxBindingSource::None,
            press_source: AuxBindingSource::Auto,
        }
    }
}
