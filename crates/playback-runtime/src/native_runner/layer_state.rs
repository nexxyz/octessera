use super::*;

impl NativeRunner {
    pub(super) fn mapping_config_for_layer(
        &self,
        layer_index: usize,
    ) -> platform_core::MappingConfig {
        let layer = &self.layers[layer_index];
        let sense = &layer.link;
        let mut mapping = platform_core::default_mapping_config();
        mapping.base_midi_note = i32::from(sense.lowest_note.min(sense.highest_note));
        mapping.starting_midi_note = i32::from(sense.starting_note);
        mapping.max_midi_note = i32::from(sense.lowest_note.max(sense.highest_note));
        mapping.column_step_degrees = sense.x.pitch_steps;
        mapping.row_step_degrees = sense.y.pitch_steps;
        mapping.range_mode = sense.out_of_range;
        mapping.intensity = sense.intensity.scale();
        mapping.scale = platform_core::expand_note_set(&sense.scale, &sense.root)
            .expect("validated note set and root");
        mapping.activate = trigger_target(sense.activate.slot, sense.activate.action);
        mapping.stable = trigger_target(sense.stable.slot, sense.stable.action);
        mapping.deactivate = trigger_target(sense.deactivate.slot, sense.deactivate.action);
        mapping.live_channel = sense.live_target().map(|slot| slot as u8);
        let engine_stamps = layer.engine.mapping_config().note_stamps.as_ref();
        mapping.note_stamps = sense.note_stamps.stamped_notes(engine_stamps);
        mapping
    }

    pub(super) fn interpretation_profile_for_layer(
        &self,
        layer_index: usize,
    ) -> InterpretationProfile {
        let sense = &self.layers[layer_index].link;
        let mut profile = self.base_interpretation_profile.clone();
        profile.event.enabled = sense.note_preview;
        profile.state.enabled = sense.scan_mode == ScanMode::Scanning;
        profile.state.tick = if sense.scan_mode == ScanMode::Scanning {
            scan_line_strategy(
                sense.scan_axis,
                sense.scan_direction,
                sense.scan_sections,
                sense.scan_mapping,
            )
        } else {
            TickStrategy::WholeGridTransitions
        };
        profile.x = AxisStrategy::ScaleStep {
            step: sense.x.pitch_steps,
        };
        profile.y = AxisStrategy::ScaleStep {
            step: sense.y.pitch_steps,
        };
        profile
    }

    /// Hands layer `index`'s engine the setup its Link makes: every change of a Link its engine
    /// reads ends here, and nothing asks again at a step, a press or a key.
    pub(super) fn refresh_layer_link(&mut self, index: usize) {
        #[cfg(test)]
        {
            self.layer_link_refreshes += 1;
        }
        let profile = self.interpretation_profile_for_layer(index);
        let mapping = self.mapping_config_for_layer(index);
        let engine = &mut self.layers[index].engine;
        engine.set_interpretation_profile(profile);
        engine.set_mapping_config(mapping);
    }

    pub(super) fn refresh_all_layer_links(&mut self) {
        for index in 0..self.layers.len() {
            self.refresh_layer_link(index);
        }
    }

    pub(super) fn active_layer(&self) -> &NativeLayer {
        &self.layers[self.active_layer_index]
    }

    pub(super) fn active_engine(&self) -> &NativeLayerEngine {
        &self.active_layer().engine
    }

    /// The root menu's breadcrumb: the active layer, as `L3: raindrops`.
    pub(super) fn active_layer_title(&self) -> String {
        format!(
            "L{}: {}",
            self.active_layer_index + 1,
            self.active_layer().name
        )
    }

    pub(super) fn active_behavior(&self) -> NativeBehavior {
        self.active_engine().behavior()
    }

    pub(super) fn switch_active_engine(&mut self, index: usize) -> Result<(), String> {
        let next_index = index.min(GRID_HEIGHT.saturating_sub(1));
        if next_index == self.active_layer_index {
            return Ok(());
        }

        let behavior_id = self.layers[next_index].behavior_id.clone();
        platform_core::get_native_behavior(&behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let random_seed = self.layer_random_seed(next_index);
        self.layers[next_index].engine.set_random_seed(random_seed);

        self.active_layer_index = next_index;
        self.display.hdmi.source_layer_index = next_index;
        Ok(())
    }

    pub(super) fn serialized_state_for_layer(&self, index: usize) -> Result<Value, String> {
        #[cfg(test)]
        self.behavior_state_serialization_calls.set(
            self.behavior_state_serialization_calls
                .get()
                .saturating_add(1),
        );
        match self.layers.get(index) {
            Some(layer) => layer.engine.serialized_state(),
            None => Ok(Value::Null),
        }
    }
}
