use self::leds::base_led_snapshot;
use super::{display_index, NativeHdmiMode, NativeRunner, GRID_HEIGHT, GRID_WIDTH};

impl NativeRunner {
    pub fn capture_display_scene(&mut self) -> Result<super::PresentationScene, String> {
        let now = self.display.transients.now();
        self.display.transients.advance(now);
        self.announce_signal_step(now);
        self.advance_presentation_state();
        self.capture_presentation_scene(false)
    }

    /// What every presented frame brings up to date first: OLED sleep, the toast, the rows
    /// waiting for what sources set, the incoming tempo, the bound pickers' target names after a
    /// change of what those names read, and a cursor whose row went away.
    pub(super) fn advance_presentation_state(&mut self) {
        self.advance_oled_sleep_state();
        self.advance_toast_state();
        self.catch_up_menu();
        self.menu.incoming_bpm = self.incoming_bpm(self.display.transients.now());
        self.show_bound_pickers_if_targets_changed();
        self.menu.leave_hidden_row();
    }

    /// The display drew the scene of `generation`, showing the transfer `question` it carried
    /// unless the host covered it.
    pub fn acknowledge_display_scene(
        &mut self,
        generation: u64,
        question: Option<crate::protocol::RuntimeUserDataTransferPhase>,
    ) {
        self.display.drawn_transfer_question = question;
        if generation == self.display.transients.generation() {
            self.display.transients.acknowledge_snapshot_pending();
        }
    }

    pub fn display_scene_pending(&self) -> bool {
        self.display.transients.snapshot_pending()
    }

    pub fn pending_display_scene_generation(&mut self) -> Option<u64> {
        let now = self.display.transients.now();
        self.display.transients.advance(now);
        self.announce_signal_step(now);
        self.display
            .transients
            .snapshot_pending()
            .then(|| self.display.transients.generation())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn snapshot(&self) -> Result<super::Value, String> {
        Ok(self.capture_presentation_scene(true)?.into_snapshot())
    }

    pub(super) fn snapshot_message(&self) -> Result<crate::protocol::RunnerMessage, String> {
        Ok(self.capture_presentation_scene(true)?.into_message())
    }

    pub fn capture_next_presentation_scene(&mut self) -> Result<super::PresentationScene, String> {
        let scene = self.capture_scene_with_changed_audio()?;
        self.queue_audio_config_if_changed();
        Ok(scene)
    }

    /// A scene whose snapshot carries the audio settings only when they changed since the last
    /// snapshot that carried them.
    pub(super) fn capture_scene_with_changed_audio(
        &mut self,
    ) -> Result<super::PresentationScene, String> {
        let include_audio_config = self.audio_revisions.changed_since_snapshot();
        let scene = self.capture_presentation_scene(include_audio_config)?;
        self.audio_revisions.mark_snapshot();
        Ok(scene)
    }

    pub(super) fn queue_audio_config_if_changed(&mut self) {
        if let Some(revision) = self.audio_revisions.take_unqueued() {
            self.invalidate_lfo_audio_cache();
            self.enqueue_configuration_runtime_plan(
                super::ConfigurationRuntimePlan::FullRevisionedConfiguration { revision },
            );
            if let Err(error) = self.process_modulation_step(true) {
                self.show_modulation_unavailable(&error);
            }
        }
    }
}

impl NativeRunner {
    pub(super) fn hdmi_source_layer_index(&self, mode: NativeHdmiMode) -> usize {
        if mode == NativeHdmiMode::CycleBehaviors {
            let candidates: Vec<usize> = self
                .layers
                .iter()
                .map(|layer| &layer.behavior_id)
                .enumerate()
                .filter_map(|(index, behavior_id)| {
                    (behavior_id != "none"
                        && (index == self.active_layer_index
                            || self.hdmi_model_for_layer(index).is_some()))
                    .then_some(index)
                })
                .collect();
            if candidates.is_empty() {
                return 0;
            }
            let measure = self.transport.current_ppqn_pulse / crate::timing_units::BAR_PULSES;
            let slot = (measure / u64::from(self.display.hdmi.cycle_measures.max(1))) as usize
                % candidates.len();
            return candidates[slot];
        }
        self.display
            .hdmi
            .source_layer_index
            .min(self.layers.len().saturating_sub(1))
    }

    pub(super) fn hdmi_model_for_layer(
        &self,
        index: usize,
    ) -> Option<platform_core::BehaviorRenderModel> {
        let layer = self.layers.get(index)?;
        if layer.behavior_id == "none" {
            return None;
        }
        Some(layer.engine.model())
    }
}

pub(super) fn hdmi_frame_from_model(
    model: &platform_core::BehaviorRenderModel,
) -> (Vec<u8>, Vec<bool>) {
    let mut rgb = Vec::with_capacity(GRID_WIDTH * GRID_HEIGHT * 3);
    for led in base_led_snapshot(model) {
        led.append_rgb(&mut rgb);
    }
    (rgb, display_active_tiles(&model.tiles))
}

pub(super) fn display_active_tiles(tiles: &[bool]) -> Vec<bool> {
    let mut active = vec![false; GRID_WIDTH * GRID_HEIGHT];
    for (logical_index, alive) in tiles.iter().take(active.len()).enumerate() {
        let x = logical_index % GRID_WIDTH;
        let y = logical_index / GRID_WIDTH;
        active[display_index(x, y)] = *alive;
    }
    active
}

#[cfg(test)]
mod tests {
    use super::super::{music_first::tests::playing_default, HostMessage, SyncSource};
    use std::time::{Duration, Instant};

    #[test]
    fn pending_generation_precedes_scene_capture_and_advances_due_transients() {
        let mut runner = playing_default();
        let start = Instant::now();
        runner.test_set_display_time(start);
        let initial = runner.capture_display_scene().unwrap();
        runner.acknowledge_display_scene(initial.generation(), None);
        assert_eq!(runner.pending_display_scene_generation(), None);

        let audio_revision = runner.audio_revisions.last_snapshot;
        runner
            .send_music_first(HostMessage::TransportPulseStep {
                pulses: 0,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(true),
            })
            .unwrap();
        let requested = runner.pending_display_scene_generation().unwrap();
        assert_eq!(runner.pending_display_scene_generation(), Some(requested));
        assert_eq!(runner.audio_revisions.last_snapshot, audio_revision);
        let scene = runner.capture_display_scene().unwrap();
        assert_eq!(scene.generation(), requested);
        runner.acknowledge_display_scene(requested, None);
        assert_eq!(runner.pending_display_scene_generation(), None);

        runner
            .send_music_first(HostMessage::DeviceInput {
                input: serde_json::json!({"type": "encoder_turn", "id": "main", "delta": 1}),
                request_snapshot: Some(false),
            })
            .unwrap();
        let menu_generation = runner.pending_display_scene_generation().unwrap();
        assert!(menu_generation > requested);
        let menu_scene = runner.capture_display_scene().unwrap();
        assert_eq!(menu_scene.generation(), menu_generation);
        runner.acknowledge_display_scene(menu_generation, None);

        runner
            .send_music_first(HostMessage::TransportPulseStep {
                pulses: 24,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(false),
            })
            .unwrap();
        let beat_generation = runner.pending_display_scene_generation().unwrap();
        assert!(beat_generation > menu_generation);
        let beat_scene = runner.capture_display_scene().unwrap();
        assert_eq!(beat_scene.generation(), beat_generation);
        runner.acknowledge_display_scene(beat_generation, None);

        runner.test_set_display_time(start + Duration::from_millis(200));
        let expiry_generation = runner.pending_display_scene_generation().unwrap();
        assert!(expiry_generation > beat_generation);
        assert_eq!(
            runner.pending_display_scene_generation(),
            Some(expiry_generation)
        );
        let expired_scene = runner.capture_display_scene().unwrap();
        assert_eq!(expired_scene.generation(), expiry_generation);
        let expired_snapshot = expired_scene.into_snapshot();
        assert_eq!(expired_snapshot["eventDotLevel"], 3);
        assert_eq!(expired_snapshot["transportFlash"], "none");
        runner.acknowledge_display_scene(expiry_generation, None);
        assert_eq!(runner.pending_display_scene_generation(), None);
    }

    #[test]
    fn a_behavior_rendering_more_tiles_than_the_grid_shows_only_the_grid() {
        let tiles = super::GRID_WIDTH * super::GRID_HEIGHT;
        let model = platform_core::BehaviorRenderModel {
            tiles: vec![true; tiles + 6],
            palette: Default::default(),
            trigger_types: None,
            tile_colors: None,
            tile_intensities: None,
        };
        let (rgb, active) = super::hdmi_frame_from_model(&model);
        assert_eq!(rgb.len(), tiles * 3);
        assert_eq!(active, vec![true; tiles]);
    }
}

pub(super) mod audio_settings;
pub(super) mod display;
mod leds;
mod messages;
pub(super) mod scene;
#[cfg(test)]
mod scene_tests;
