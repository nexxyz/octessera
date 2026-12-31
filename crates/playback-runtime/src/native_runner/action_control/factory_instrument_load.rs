use super::super::{
    derive_instrument_name, drum_config::drum_default_config, fm_default_config,
    pluck_default_config, synth_default_config, InstrumentType, NativeInstrumentSlot, NativeRunner,
    NativeSampleAvailability, Value,
};
use crate::instrument_presets::instrument_preset_config;
use crate::native_menu::{FactoryLoadKind, NativeMenuAction, PlatformAction, SAMPLER_KITS};
use std::sync::Arc;

/// What a factory load puts into a slot: a family's preset config or a Sampler kit's paths.
enum FactoryLoad {
    Preset(&'static str, Value),
    SampleKit(&'static [&'static str; 8]),
}

fn factory_load(kind: FactoryLoadKind, id: &str) -> Result<FactoryLoad, String> {
    let family = match kind {
        FactoryLoadKind::SynthPreset => "synth",
        FactoryLoadKind::FmPreset => "fm",
        FactoryLoadKind::PluckPreset => "pluck",
        FactoryLoadKind::DrumKit => "drum",
        FactoryLoadKind::SampleKit => {
            return SAMPLER_KITS
                .iter()
                .find(|(kit, ..)| *kit == id)
                .map(|(_, _, paths)| FactoryLoad::SampleKit(paths))
                .ok_or_else(|| format!("unknown Sampler kit {id}"));
        }
    };
    Ok(FactoryLoad::Preset(family, factory_preset(family, id)?))
}

/// A factory preset's config for `family`: its overrides on that family's default.
fn factory_preset(family: &str, id: &str) -> Result<Value, String> {
    let defaults = match family {
        "synth" => synth_default_config(),
        "fm" => fm_default_config(),
        "pluck" => pluck_default_config(),
        _ => drum_default_config(),
    };
    instrument_preset_config(family, id, defaults)
        .ok_or_else(|| format!("unknown {family} preset {id}"))
}

/// A preset's config with the slot's own Gain: a load replaces the sound, never the level.
fn keeping_gain(mut config: Value, current: &Value) -> Arc<Value> {
    config["amp"]["gainPct"] = current["amp"]["gainPct"].clone();
    config.into()
}

/// Whether loading a factory `kind` sets `row`, a setting of its type block: all of a Synth, FM or
/// Plucked, the sounds, filter and envelopes of a kit, and never the slot's own Gain.
fn load_sets(kind: InstrumentType, row: &str) -> bool {
    match kind {
        InstrumentType::Sampler | InstrumentType::Drum => {
            const SET: [&str; 5] = ["slots.", "voices.", "ampEnv.", "filter.", "filterEnv."];
            SET.iter().any(|rows| row.starts_with(rows)) || row == "amp.velocitySensitivityPct"
        }
        _ => row != "amp.gainPct",
    }
}

impl NativeRunner {
    pub(super) fn load_factory_instrument(
        &mut self,
        load_kind: FactoryLoadKind,
        slot: usize,
        id: &str,
    ) -> Result<(), String> {
        if self.instruments.get(slot).is_none() {
            return Err(format!("invalid factory instrument slot {slot}"));
        }
        let load = factory_load(load_kind, id)?;
        let type_name = match &load {
            FactoryLoad::Preset(family, _) => *family,
            FactoryLoad::SampleKit(_) => "sampler",
        };
        let kind = InstrumentType::from_wire_name(type_name)
            .ok_or_else(|| format!("unknown factory instrument type `{type_name}`"))?;
        let inactive = self.instrument_switch_inactive(slot, kind);
        let changes_type = self.instruments[slot].kind != kind;
        if changes_type {
            self.release_instrument_keys(slot);
        }
        let instrument = &mut self.instruments[slot];
        instrument.kind = kind;
        if instrument.auto_name {
            instrument.name = derive_instrument_name(slot, kind);
        }
        match load {
            FactoryLoad::Preset("synth", mut config) => {
                config["amp"]["gainPct"] = instrument.synth_gain_pct.into();
                instrument.synth_config = config.into();
            }
            FactoryLoad::Preset("fm", config) => {
                instrument.fm_config = keeping_gain(config, &instrument.fm_config)
            }
            FactoryLoad::Preset("pluck", config) => {
                instrument.pluck_config = keeping_gain(config, &instrument.pluck_config)
            }
            FactoryLoad::Preset(_, mut kit) => {
                let drum = Arc::make_mut(&mut instrument.drum_config);
                for key in ["voices", "ampEnv", "filter", "filterEnv"] {
                    drum[key] = kit[key].take();
                }
                drum["amp"]["velocitySensitivityPct"] = kit["amp"]["velocitySensitivityPct"].take();
            }
            FactoryLoad::SampleKit(paths) => {
                let fresh = NativeInstrumentSlot::new(slot);
                instrument.sample_paths = paths.iter().map(|path| Some((*path).into())).collect();
                instrument.sample_playback = Default::default();
                instrument.sample_amp_env = fresh.sample_amp_env;
                instrument.sample_filter = fresh.sample_filter;
                instrument.sample_filter_env = fresh.sample_filter_env;
                instrument.sample_amp_velocity_sensitivity_pct =
                    fresh.sample_amp_velocity_sensitivity_pct;
                self.sample_availability[slot].fill(NativeSampleAvailability::Unknown);
            }
        }
        let type_rows = kind.type_block().map(|block| format!("{block}."));
        self.let_go_of_rows(&format!("instruments.{slot}."), |row| {
            let type_row = type_rows.as_ref().and_then(|rows| row.strip_prefix(rows));
            type_row.map_or(changes_type && row == "type", |row| load_sets(kind, row))
        });
        self.queue_instrument_slot_config(slot);
        self.forget_lane_bend(slot);
        self.mark_fast_autosave_dirty();
        self.show_instrument_identity_rows(slot);
        let action = NativeMenuAction::PlatformEffect(PlatformAction::FactoryInstrumentLoad {
            kind: load_kind,
            slot,
            id: id.into(),
        });
        let name = self.menu.action_label(&action).unwrap_or_else(|| id.into());
        self.show_type_switch_toast(
            Some(format!(
                "Loaded I{} {} {name}",
                slot + 1,
                load_kind.type_label()
            )),
            inactive,
        );
        Ok(())
    }
}
