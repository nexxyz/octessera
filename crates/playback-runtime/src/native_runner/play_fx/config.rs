use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::super::timing_rows::{note_pulses, timing_group, TimingSection};
use super::super::type_memory::TypeMemory;
use super::super::{json, PlayConfigDto, Value};

/// One Play FX parameter: its saved key, menu label, default, range and encoder step.
pub(crate) struct PlayFxParam {
    pub(crate) key: &'static str,
    pub(crate) label: &'static str,
    pub(crate) default: i32,
    pub(crate) min: i32,
    pub(crate) max: i32,
    pub(crate) step: i32,
    /// The number stands for a mode or a note length, so nothing lies between two of its values.
    pub(crate) names_one: bool,
}

const fn param(
    key: &'static str,
    label: &'static str,
    default: i32,
    min: i32,
    max: i32,
    step: i32,
) -> PlayFxParam {
    PlayFxParam {
        key,
        label,
        default,
        min,
        max,
        step,
        names_one: false,
    }
}

const fn naming_param(
    key: &'static str,
    label: &'static str,
    default: i32,
    min: i32,
    max: i32,
    step: i32,
) -> PlayFxParam {
    PlayFxParam {
        names_one: true,
        ..param(key, label, default, min, max, step)
    }
}

/// Each Play FX type's parameters in menu row order. `Note` rows hold an index into
/// `LFO_PERIOD_OPTIONS`: 0 is 1/32T, 3 is 1/16, 5 is 1/8, 7 is 1/4, 9 is 1/2, 11 is 1/1 and 15
/// is 4/1. A `Mode` row holds 0 for a fixed rate or time and 1 for a note value; see
/// `timing_rows`.
const PLAY_FX_PARAMS: [(&str, &[PlayFxParam]); 11] = [
    (
        "stutter",
        &[
            naming_param("rateMode", "Rate Mode", 0, 0, 1, 1),
            param("rateHz", "Rate", 8, 1, 32, 1),
            naming_param("rateNote", "Rate Note", 3, 0, 7, 1),
            param("depthPct", "Depth", 100, 0, 100, 1),
        ],
    ),
    (
        "freeze",
        &[
            param("mixPct", "Mix", 100, 0, 100, 1),
            param("releaseMs", "Release", 500, 10, 5000, 10),
        ],
    ),
    (
        "filter_sweep",
        &[
            param("cutoffPct", "Cutoff", 84, 0, 100, 1),
            param("resonancePct", "Res", 0, 0, 100, 1),
            naming_param("timeMode", "Time Mode", 0, 0, 1, 1),
            param("sweepInMs", "Sweep In", 120, 10, 3000, 10),
            naming_param("sweepInNote", "In Note", 7, 0, 11, 1),
            param("sweepOutMs", "Sweep Out", 180, 10, 3000, 10),
            naming_param("sweepOutNote", "Out Note", 5, 0, 11, 1),
        ],
    ),
    (
        "pitch_shift",
        &[
            param("mixPct", "Mix", 100, 0, 100, 1),
            param("semitones", "Semitones", 0, -24, 24, 1),
            param("cents", "Cents", 0, -100, 100, 1),
            param("slideInMs", "Slide In", 120, 10, 3000, 10),
            param("slideOutMs", "Slide Out", 180, 10, 3000, 10),
        ],
    ),
    (
        "tape_stop",
        &[
            naming_param("timeMode", "Time Mode", 0, 0, 1, 1),
            param("stopMs", "Stop", 700, 50, 2000, 10),
            naming_param("stopNote", "Stop Note", 7, 3, 11, 1),
            param("startMs", "Start", 300, 10, 2000, 10),
            naming_param("startNote", "Start Note", 5, 3, 11, 1),
        ],
    ),
    (
        "reverse",
        &[
            param("mixPct", "Mix", 100, 0, 100, 1),
            naming_param("lengthMode", "Length Mode", 0, 0, 1, 1),
            param("lengthMs", "Length", 250, 50, 1000, 10),
            naming_param("lengthNote", "Length Note", 5, 0, 7, 1),
        ],
    ),
    (
        "trance_gate",
        &[
            naming_param("rateMode", "Rate Mode", 1, 0, 1, 1),
            param("rateHz", "Rate", 8, 1, 32, 1),
            naming_param("rateNote", "Rate Note", 3, 0, 7, 1),
            param("depthPct", "Depth", 100, 0, 100, 1),
            param("smoothPct", "Smooth", 20, 0, 100, 1),
        ],
    ),
    (
        "dub_throw",
        &[
            param("mixPct", "Mix", 40, 0, 100, 1),
            naming_param("delayMode", "Time Mode", 1, 0, 1, 1),
            param("delayMs", "Time", 500, 50, 2000, 10),
            naming_param("delayNote", "Time Note", 7, 2, 9, 1),
            param("feedbackPct", "Feedback", 55, 0, 90, 1),
        ],
    ),
    (
        "wash",
        &[
            param("mixPct", "Mix", 60, 0, 100, 1),
            param("sizePct", "Size", 80, 0, 100, 1),
            param("releaseMs", "Release", 2500, 100, 8000, 10),
        ],
    ),
    (
        "hp_riser",
        &[
            param("cutoffPct", "Cutoff", 60, 0, 100, 1),
            param("resonancePct", "Res", 30, 0, 100, 1),
            naming_param("timeMode", "Time Mode", 0, 0, 1, 1),
            param("sweepInMs", "Sweep In", 2000, 10, 8000, 10),
            naming_param("sweepInNote", "In Note", 11, 0, 15, 1),
            param("sweepOutMs", "Sweep Out", 150, 10, 3000, 10),
            naming_param("sweepOutNote", "Out Note", 5, 0, 11, 1),
        ],
    ),
    (
        "crush",
        &[
            param("mixPct", "Mix", 100, 0, 100, 1),
            param("bits", "Bits", 6, 1, 16, 1),
            param("rateDiv", "Downsample", 6, 1, 32, 1),
        ],
    ),
];

/// Whether `param` of `fx_type` is a timing row its `Mode` row hides, reading params through
/// `params`.
pub(crate) fn play_fx_hidden_timing_row(
    fx_type: &str,
    params: &impl Fn(&str) -> Option<i64>,
    param: &str,
) -> bool {
    timing_group(TimingSection::PlayFx, fx_type, param)
        .and_then(|group| Some(group.hides(params(group.mode)?, param)))
        .unwrap_or(false)
}

/// Whether `param` is a fixed timing row its Mode silences: a mapped or modulated value there
/// leaves the setup alone until the Mode goes back, as on a bus slot.
pub(crate) fn play_fx_fixed_row_silenced(
    fx_type: &str,
    params: &impl Fn(&str) -> Option<i64>,
    param: &str,
) -> bool {
    timing_group(TimingSection::PlayFx, fx_type, param)
        .is_some_and(|group| group.silences(param, params(group.mode)))
}

/// The selectable Play FX types in menu order.
pub(crate) fn play_fx_types() -> impl Iterator<Item = &'static str> {
    std::iter::once("none").chain(PLAY_FX_PARAMS.iter().map(|(name, _)| *name))
}

/// The parameters of a Play FX type; `none` and unknown types have none.
pub(crate) fn play_fx_param_specs(fx_type: &str) -> &'static [PlayFxParam] {
    PLAY_FX_PARAMS
        .iter()
        .find(|(name, _)| *name == fx_type)
        .map_or(&[], |(_, params)| params)
}

/// A Play FX type's parameters at their defaults, as a block a patch saves.
pub(crate) fn play_fx_default_params(fx_type: &str) -> Value {
    Value::Object(
        play_fx_param_specs(fx_type)
            .iter()
            .map(|spec| (spec.key.to_string(), Value::from(spec.default)))
            .collect(),
    )
}

/// The type and parameter a Play FX editor key names: `play.fx.<type>.<param>`, when the type
/// has that parameter.
pub(crate) fn play_fx_param_key(key: &str) -> Option<(&str, &str)> {
    let param = play_fx_param_at(key)?;
    let (fx_type, _) = key.strip_prefix("play.fx.")?.split_once('.')?;
    Some((fx_type, param.key))
}

/// The Play FX parameter an editor key names; see `play_fx_param_key`.
pub(crate) fn play_fx_param_at(key: &str) -> Option<&'static PlayFxParam> {
    let (fx_type, param) = key.strip_prefix("play.fx.")?.split_once('.')?;
    play_fx_param_specs(fx_type)
        .iter()
        .find(|spec| spec.key == param)
}

/// A Play FX setup: the selected one, a tile stamp, or the one being stamped. A stamp saves as
/// `{ "fxType", "targetKey", "params" }`; the selected one keeps its params under its type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::native_runner) struct PlayFxConfig {
    pub(in crate::native_runner) fx_type: String,
    pub(in crate::native_runner) target_key: String,
    pub(in crate::native_runner) params: BTreeMap<String, i64>,
}

impl Default for PlayFxConfig {
    fn default() -> Self {
        Self {
            fx_type: "none".into(),
            target_key: "master".into(),
            params: BTreeMap::new(),
        }
    }
}

impl PlayFxConfig {
    /// A saved setup with an unknown type or target replaced and exactly its type's
    /// parameters, each inside its range.
    pub(in crate::native_runner) fn from_dto(config: &PlayConfigDto) -> Self {
        Self::sanitized(
            config.fx_type.as_deref().unwrap_or("none"),
            config.target_key.as_deref().unwrap_or("master"),
            |key| {
                config
                    .params
                    .as_ref()
                    .and_then(|params| params.get(key))
                    .and_then(Value::as_i64)
            },
        )
    }

    pub(in crate::native_runner) fn sanitized(
        fx_type: &str,
        target_key: &str,
        param: impl Fn(&str) -> Option<i64>,
    ) -> Self {
        let fx_type = PLAY_FX_PARAMS
            .iter()
            .map(|(name, _)| *name)
            .find(|name| *name == fx_type)
            .unwrap_or("none");
        let target_key = Some(target_key)
            .filter(|key| is_play_fx_target(key))
            .unwrap_or("master");
        let params = play_fx_param_specs(fx_type)
            .iter()
            .map(|spec| {
                let value = param(spec.key).unwrap_or_else(|| i64::from(spec.default));
                (
                    spec.key.to_string(),
                    value.clamp(i64::from(spec.min), i64::from(spec.max)),
                )
            })
            .collect();
        Self {
            fx_type: fx_type.into(),
            target_key: target_key.into(),
            params,
        }
    }

    /// The selected setup a patch saves: its params under its type, beside every other type
    /// `memory` holds.
    pub(in crate::native_runner) fn selected_payload(&self, memory: &TypeMemory) -> Value {
        let mut payload = json!({ "fxType": self.fx_type, "targetKey": self.target_key });
        if self.fx_type != "none" {
            payload[self.fx_type.as_str()] = self.params_value();
        }
        for (fx_type, params) in memory.members() {
            payload[fx_type.as_str()] = params.clone();
        }
        payload
    }

    /// The saved selected setup and the remembered params of every other type it carries.
    pub(in crate::native_runner) fn selected_from_dto(
        config: &PlayConfigDto,
    ) -> (Self, TypeMemory) {
        let fx_type = config.fx_type.as_deref().unwrap_or("none");
        let params = |fx_type: &str| config.types.get(fx_type).cloned().unwrap_or_default();
        let selected = Self::with_params(
            fx_type,
            config.target_key.as_deref().unwrap_or("master"),
            &params(fx_type),
        );
        let memory = TypeMemory::from_members(
            config
                .types
                .iter()
                .filter(|(other, _)| {
                    *other != &selected.fx_type && !play_fx_param_specs(other).is_empty()
                })
                .map(|(other, params)| {
                    let kept = Self::with_params(other, "master", params);
                    (other.clone(), kept.params_value())
                }),
        );
        (selected, memory)
    }

    /// The setup of `fx_type` with the params `params` holds, each inside its range.
    pub(in crate::native_runner) fn with_params(
        fx_type: &str,
        target_key: &str,
        params: &Value,
    ) -> Self {
        Self::sanitized(fx_type, target_key, |key| {
            params.get(key).and_then(Value::as_i64)
        })
    }

    /// After the Mode row `mode` switched from note values (`was` 1) back to Hz or ms, each fixed
    /// row it shows again takes the rate or time its note played at `bpm`, the clock's tempo, as
    /// on a bus slot; returns the rows it wrote.
    pub(in crate::native_runner) fn keep_note_times(
        &mut self,
        mode: &str,
        was: Option<i64>,
        bpm: f64,
    ) -> Vec<&'static str> {
        let Some(group) = timing_group(TimingSection::PlayFx, &self.fx_type, mode)
            .filter(|group| group.mode == mode)
            .filter(|_| was == Some(1) && self.params.get(mode) == Some(&0))
        else {
            return Vec::new();
        };
        let params = &self.params;
        let played = group
            .fixed_from_notes(|note| params.get(note).copied(), bpm)
            .collect::<Vec<_>>();
        let mut written = Vec::new();
        for (fixed, played) in played {
            let spec = play_fx_param_specs(&self.fx_type)
                .iter()
                .find(|spec| spec.key == fixed);
            if let Some(spec) = spec {
                let value = (played.round() as i64).clamp(i64::from(spec.min), i64::from(spec.max));
                self.params.insert(fixed.into(), value);
                written.push(fixed);
            }
        }
        written
    }

    pub(in crate::native_runner) fn params_value(&self) -> Value {
        Value::Object(
            self.params
                .iter()
                .map(|(key, value)| (key.clone(), Value::from(*value)))
                .collect(),
        )
    }

    /// The audio-command parameters: every param that sounds, with no `Mode` row and not the
    /// timing row it hides, and `Note` rows as clock pulses, which the engine times at its tempo
    /// clock's tempo.
    pub(in crate::native_runner) fn audio_params(&self) -> BTreeMap<String, Value> {
        let param = |key: &str| self.params.get(key).copied();
        let mut params = BTreeMap::new();
        for (key, value) in &self.params {
            let group = timing_group(TimingSection::PlayFx, &self.fx_type, key);
            if group.is_some_and(|group| group.mode == key)
                || play_fx_hidden_timing_row(&self.fx_type, &param, key)
            {
                continue;
            }
            match group.and_then(|group| group.pulses_key(key)) {
                Some(pulses) => params.insert(pulses.into(), json!(note_pulses(*value))),
                None => params.insert(key.clone(), Value::from(*value)),
            };
        }
        params
    }
}

pub(crate) fn play_fx_targets() -> Vec<String> {
    let mut targets = vec!["master".to_string()];
    targets.extend((1..=platform_core::BUS_COUNT).map(|index| format!("fx_bus_{index}")));
    targets
        .extend((1..=platform_core::INSTRUMENT_COUNT).map(|index| format!("instrument_{index}")));
    targets
}

pub(in crate::native_runner) fn is_play_fx_target(key: &str) -> bool {
    play_fx_targets().iter().any(|target| target == key)
}
