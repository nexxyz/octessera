use super::*;

/// What `layer`'s On (`Activate`) or Off (`Deactivate`) of tile `x`, `y` sends between steps: the
/// event its row maps, routed through its Link outside a step, its Delay and Retrig included.
pub(in crate::native_runner) fn layer_event(
    runner: &mut NativeRunner,
    layer: usize,
    (x, y): (usize, usize),
    kind: platform_core::TileTriggerKind,
) -> Vec<RunnerMessage> {
    let profile = runner.interpretation_profile_for_layer(layer);
    let intent = platform_core::TileTriggerIntent {
        x,
        y,
        degree: platform_core::compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &profile),
        kind,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };
    let mapping = runner.mapping_config_for_layer(layer);
    let mapped = platform_core::map_intents_to_musical_events(&[intent], &mapping);
    let event_intents = mapped
        .event_intents
        .into_iter()
        .map(Some)
        .collect::<Vec<_>>();
    runner
        .routed_outside_step_messages(layer, mapped.events, &event_intents)
        .unwrap()
}

impl NativeRunner {
    /// Routes events through layer `layer_index`'s Link outside a step, which production never
    /// does: after the drain waiting for the layer, their Delay and Retrig taking the rest of its
    /// step, and what lands at once through its Arp now, landed on its instruments. Composes only
    /// production routing pieces.
    pub(in crate::native_runner) fn route_outside_step(
        &mut self,
        layer_index: usize,
        input: algorithm::LinkRoutingInput<'_>,
    ) -> Result<RoutedMusicalEvents, String> {
        let span = self.layer_rest_of_step(layer_index);
        let mut landed = self.take_layer_drain(layer_index);
        let routed = self.route_events_before_arp(layer_index, input, span)?;
        landed.extend(self.play_through_arp(layer_index, routed, self.arp_now()));
        self.land_keys(&mut landed.keys);
        Ok(landed)
    }

    /// The messages of `events` routed through layer `layer_index`'s Link by
    /// `route_outside_step`, without a press's modulation, pending note-offs or snapshot.
    pub(in crate::native_runner) fn routed_outside_step_messages(
        &mut self,
        layer_index: usize,
        events: Vec<platform_core::MusicalEvent>,
        event_intents: &[Option<platform_core::TileTriggerIntent>],
    ) -> Result<Vec<RunnerMessage>, String> {
        let transpose_offset = self.play_transpose_offset_for_layer(layer_index);
        let routed = self.route_outside_step(
            layer_index,
            algorithm::LinkRoutingInput {
                events,
                event_intents,
                transpose_offset,
            },
        )?;
        self.messages_with_routed_events(routed)
    }
}
