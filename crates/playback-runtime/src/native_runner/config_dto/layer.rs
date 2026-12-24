use super::ParamModsDto;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) build: Option<BuildDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) link: Option<LinkDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) param_mods: Option<ParamModsDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) auto_name: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) name: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) behavior_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default, deserialize_with = "super::deserialize_nullable")]
    pub(in crate::native_runner) saved_state: Option<Option<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) seeded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) step_rate: Option<String>,
    /// The settings of each behavior the layer played, under its id; a key that names no
    /// behavior is no Build field and drops.
    #[serde(flatten, deserialize_with = "behavior_blocks")]
    pub(in crate::native_runner) behaviors: std::collections::BTreeMap<String, Value>,
}

impl BuildDto {
    /// The saved settings of `behavior_id`; an empty block reads its settings from the saved
    /// world, as a layer with no settings of its own does.
    pub(in crate::native_runner) fn behavior_config(&self, behavior_id: &str) -> Option<Value> {
        self.behaviors.get(behavior_id).map(|config| match config {
            Value::Object(fields) if fields.is_empty() => Value::Null,
            config => config.clone(),
        })
    }
}

fn behavior_blocks<'de, D>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<String, Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut blocks = std::collections::BTreeMap::<String, Value>::deserialize(deserializer)?;
    blocks.retain(|key, _| crate::native_runner::behavior_settings::is_behavior_block(key));
    Ok(blocks)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) scan_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) scan_axis: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) scan_unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) scan_direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) scan_sections: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) scan_lanes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) note_preview: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) live_inst: Option<SlotDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) seeded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) trigger_probability_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) trigger_probability_low_pct: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) trigger_probability_high_pct: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) trigger_probability_note_offs: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) trigger_probability_map: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) delay_stamps: Option<Vec<DelayStampDto>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) delay_stamp_tiles: Option<Vec<u8>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) mapping: Option<MappingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) pitch: Option<PitchDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) x: Option<AxisDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) y: Option<AxisDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) intensity: Option<IntensityDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) arp: Option<ArpDto>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MappingDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) activate: Option<MappingEventDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) stable: Option<MappingEventDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) deactivate: Option<MappingEventDto>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MappingEventDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) slot: Option<SlotDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) action: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DelayStampDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) delay: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) retrigger_count: Option<u8>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SlotDto {
    Index(usize),
    None(String),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) lowest_note: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) highest_note: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) starting_note: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) scale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) root: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) out_of_range: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) tile_stamp: Option<NoteStampDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) velocity_levels: Option<super::instrument::VelocityLevelsDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) note_stamps: Option<Vec<Option<NoteStampDto>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) x_steps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) y_steps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) x_restart_each_section: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) y_restart_each_section: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteStampDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) note: Option<u8>,
    pub(in crate::native_runner) level: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) velocity: Option<ValueLaneDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) filter_cutoff: Option<ValueLaneDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) filter_resonance: Option<ValueLaneDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) bend: Option<ValueLaneDto>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntensityDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) amount_pct: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) offset: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) velocity: Option<ValueLaneDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) filter_cutoff: Option<ValueLaneDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) filter_resonance: Option<ValueLaneDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) bend: Option<ValueLaneDto>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueLaneDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) from: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) to: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) grid_offset: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) curve: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArpDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) speed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) timing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) gate_pct: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) octave_spread: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) custom_steps: Option<Vec<Option<PatternStepDto>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) degrees: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::native_runner) length: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct PatternStepDto {
    pub(in crate::native_runner) degree: i64,
    pub(in crate::native_runner) variant: String,
}
