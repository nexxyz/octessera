use super::*;

/// The velocity every On, Hold and Off row and every live press plays at, before stamps, X/Y
/// Velocity and the instrument's Vel Scale and Vel Curve.
pub(super) const BASE_TRIGGER_VELOCITY: u8 = platform_core::DEFAULT_TILE_INTENSITY;

pub(super) fn trigger_target(slot: usize, action: TriggerAction) -> TriggerTarget {
    let action = if slot >= INSTRUMENT_COUNT {
        TriggerAction::None
    } else {
        action
    };
    TriggerTarget {
        action,
        channel: slot.min(15) as u8,
        velocity: BASE_TRIGGER_VELOCITY,
    }
}

pub(super) fn slot_payload(slot: usize) -> Value {
    if slot >= INSTRUMENT_COUNT {
        Value::String("none".into())
    } else {
        Value::from(slot as u64)
    }
}

impl NativeRunner {
    /// Turns instrument `index` into `kind`, from the menu or a binding alike: a Sample, Drum or
    /// MIDI Drum assign mode on it ends, an auto-named slot takes its new type's name, and its
    /// keys are released. False when the slot is missing or already that type.
    pub(super) fn change_instrument_type(&mut self, index: usize, kind: InstrumentType) -> bool {
        let inactive = self.instrument_switch_inactive(index, kind);
        let Some(instrument) = self
            .instruments
            .get_mut(index)
            .filter(|instrument| instrument.kind != kind)
        else {
            return false;
        };
        instrument.kind = kind;
        if instrument.auto_name {
            instrument.name = derive_instrument_name(index, instrument.kind);
        }
        if matches!(
            self.grid_assign,
            Some(super::grid_assign::GridAssign::Sample { slot, .. }
                | super::grid_assign::GridAssign::Drum { slot, .. }
                | super::grid_assign::GridAssign::MidiDrum { slot }) if slot == index
        ) {
            self.grid_assign = None;
        }
        self.release_instrument_keys(index);
        self.queue_slot_bends();
        self.show_type_switch_toast(None, inactive);
        true
    }
}

impl NativeRunner {
    /// Instrument `index`'s type block back to the defaults a fresh slot holds, loaded as a patch
    /// would load them; the label of its type, `None` for an empty slot.
    pub(super) fn reset_instrument_type_to_defaults(&mut self, index: usize) -> Option<String> {
        let kind = self.instruments.get(index)?.kind;
        let block = kind.type_block()?;
        let mut fresh = instrument_audio_payload(&NativeInstrumentSlot::new(index))[block].take();
        keep_type_content(
            &mut fresh,
            &instrument_audio_payload(&self.instruments[index])[block],
        );
        let shape = platform_core::VelocityShape::default();
        let defaults = serde_json::from_value::<InstrumentDto>(json!({
            block: fresh,
            "velocityScalePct": shape.scale_pct,
            "velocityCurve": super::velocity_shape::curve_id(shape.curve),
        }))
        .ok()?;
        self.release_instrument_keys(index);
        super::apply_payload::instrument_values::apply_instrument_payload(
            &defaults,
            &mut self.instruments[index],
        );
        self.queue_slot_bends();
        let type_rows = format!("{block}.");
        self.let_go_of_rows(&format!("instruments.{index}."), |row| {
            row.strip_prefix(&type_rows).map_or(
                matches!(row, "velocityScalePct" | "velocityCurve"),
                |field| !KEPT_BY_DEFAULTS.contains(&field),
            )
        });
        self.queue_instrument_slot_config(index);
        self.mark_fast_autosave_dirty();
        self.show_instrument_identity_rows(index);
        Some(derive_instrument_name(index, kind))
    }
}

/// Defaults resets settings, not content or routing: the assigned pads, the selected Sampler
/// slot or Drum voice and a MIDI type's Enabled and Channel stay as they are.
const KEPT_BY_DEFAULTS: [&str; 5] = ["assignments", "selectedSlot", "voice", "enabled", "channel"];

/// The fields Defaults keeps, and a Sampler's chosen samples, take the values `current` holds.
fn keep_type_content(defaults: &mut Value, current: &Value) {
    for field in KEPT_BY_DEFAULTS {
        if let Some(value) = current.get(field) {
            defaults[field] = value.clone();
        }
    }
    let paths = current["slots"].as_array().into_iter().flatten();
    for (slot, current) in defaults["slots"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .zip(paths)
    {
        slot["path"] = current["path"].clone();
    }
}
